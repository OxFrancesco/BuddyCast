// SPDX-License-Identifier: AGPL-3.0-or-later
//! Starting an app: detached in its own session so it outlives BuddyCast and never becomes our
//! zombie, with the compositor's activation token handed on.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs `argv` in a new session. The child forks once more and exits, so the app is reparented
/// to the session's subreaper and the only process BuddyCast waits on is gone at once.
pub fn spawn_detached(argv: &[String], working_dir: Option<&Path>, activation_token: Option<&str>) -> io::Result<()> {
    let (program, args) = argv.split_first().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty command"))?;
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = working_dir.filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    match activation_token {
        Some(token) => {
            command.env("XDG_ACTIVATION_TOKEN", token).env("DESKTOP_STARTUP_ID", token);
        }
        // Our own token was spent on BuddyCast's window; an app must not reuse it.
        None => {
            command.env_remove("XDG_ACTIVATION_TOKEN").env_remove("DESKTOP_STARTUP_ID");
        }
    }
    // SAFETY: only async-signal-safe calls (fork, setsid, _exit) run between fork and exec.
    unsafe {
        command.pre_exec(|| match libc::fork() {
            -1 => Err(io::Error::last_os_error()),
            0 => {
                libc::setsid();
                Ok(())
            }
            _ => libc::_exit(0),
        });
    }
    // An exec failure in the grandchild still reaches us through std's error pipe.
    let mut intermediate = command.spawn()?;
    intermediate.wait()?;
    Ok(())
}

/// Wraps `argv` for `Terminal=true`: `$TERMINAL` when set (with `-e`, unless it is
/// xdg-terminal-exec, which takes the command as is), else xdg-terminal-exec from `PATH`.
pub fn in_terminal(argv: Vec<String>, terminal_env: Option<&str>, path: &[PathBuf]) -> Option<Vec<String>> {
    let mut wrapped = Vec::new();
    match terminal_env.map(str::trim).filter(|t| !t.is_empty()) {
        Some(terminal) => {
            let parts: Vec<String> = terminal.split_whitespace().map(str::to_string).collect();
            let is_xdg = parts.first().is_some_and(|p| p.ends_with("xdg-terminal-exec"));
            wrapped.extend(parts);
            if !is_xdg {
                wrapped.push("-e".into());
            }
        }
        None => {
            let found = find_in_path("xdg-terminal-exec", path)?;
            wrapped.push(found.to_string_lossy().into_owned());
        }
    }
    wrapped.extend(argv);
    Some(wrapped)
}

/// `program` as `TryExec` resolves it: a path is checked directly, a name is looked up in `PATH`.
pub fn find_in_path(program: &str, path: &[PathBuf]) -> Option<PathBuf> {
    if program.contains('/') {
        let candidate = PathBuf::from(program);
        return is_executable(&candidate).then_some(candidate);
    }
    path.iter().map(|dir| dir.join(program)).find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_wrapping() {
        let argv = vec!["htop".to_string()];
        assert_eq!(in_terminal(argv.clone(), Some("foot"), &[]), Some(vec!["foot".into(), "-e".into(), "htop".into()]));
        assert_eq!(
            in_terminal(argv.clone(), Some("xdg-terminal-exec"), &[]),
            Some(vec!["xdg-terminal-exec".into(), "htop".into()]),
            "xdg-terminal-exec takes the command without -e"
        );
        assert_eq!(in_terminal(argv, None, &[]), None, "no terminal at all is reported, not guessed");
    }

    /// The app must outlive the launch in its own session, and the launcher must reap the
    /// only child it created, so no zombie is left.
    #[test]
    fn detached_launch_leaves_no_zombie_and_passes_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let script = format!(
            "echo \"$XDG_ACTIVATION_TOKEN $DESKTOP_STARTUP_ID $(ps -o sid= -p $$ | tr -d ' ') $$\" > {}",
            out.display()
        );
        spawn_detached(&["sh".into(), "-c".into(), script], Some(dir.path()), Some("tok-1")).unwrap();
        let mut text = String::new();
        for _ in 0..100 {
            text = std::fs::read_to_string(&out).unwrap_or_default();
            if text.ends_with('\n') {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let fields: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(&fields[..2], ["tok-1", "tok-1"], "both token variables reach the app");
        assert_eq!(fields[2], fields[3], "the app leads its own session");
        let mut children = 0;
        let me = std::process::id().to_string();
        for proc_dir in std::fs::read_dir("/proc").unwrap().flatten() {
            let stat = std::fs::read_to_string(proc_dir.path().join("stat")).unwrap_or_default();
            let after = stat.rsplit_once(')').map(|(_, rest)| rest).unwrap_or("");
            let fields: Vec<&str> = after.split_whitespace().collect();
            if fields.get(1) == Some(&me.as_str()) && fields.first() == Some(&"Z") {
                children += 1;
            }
        }
        assert_eq!(children, 0, "no zombie child is left behind");
        assert!(spawn_detached(&["/nonexistent/app".into()], None, None).is_err(), "a missing binary is an error");
    }
}
