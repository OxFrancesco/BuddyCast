// SPDX-License-Identifier: AGPL-3.0-or-later
//! The control socket. One BuddyCast process runs per session; `buddycast toggle` and friends
//! connect to it, so a compositor key binding can summon the palette without a global hotkey API.
//! Replaces Tinycast's Carbon hotkey registration, which has no Wayland counterpart.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Toggle,
    Show,
    Hide,
    Quit,
}

impl Command {
    pub fn parse(word: &str) -> Option<Command> {
        match word {
            "toggle" => Some(Command::Toggle),
            "show" => Some(Command::Show),
            "hide" => Some(Command::Hide),
            "quit" => Some(Command::Quit),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Command::Toggle => "toggle",
            Command::Show => "show",
            Command::Hide => "hide",
            Command::Quit => "quit",
        }
    }
}

pub fn socket_path() -> PathBuf { bc_core::paths::runtime().join("control.sock") }

/// Sends `command` to the running instance. `Err` means none is listening.
pub fn send(command: Command) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(socket_path())?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{}", command.word())?;
    Ok(())
}

/// Binds the socket, replacing a stale one left by a crashed instance. `Err` with
/// `AddrInUse` means another instance is alive.
pub fn listen(on_command: impl Fn(Command) + Send + 'static) -> std::io::Result<()> {
    let path = socket_path();
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "BuddyCast is already running"));
        }
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    std::thread::Builder::new().name("buddycast-ipc".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(stream).read_line(&mut line).is_ok()
                && let Some(command) = Command::parse(line.trim())
            {
                on_command(command);
            }
        }
    })?;
    Ok(())
}
