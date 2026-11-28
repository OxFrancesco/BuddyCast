// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `Exec` key: quoting per the Desktop Entry spec, and field-code expansion into one or more
//! argument vectors.

use std::fmt;

/// What `%c`, `%i` and `%k` expand to.
#[derive(Debug, Clone, Default)]
pub struct ExecContext<'a> {
    pub name: &'a str,
    pub icon: Option<&'a str>,
    /// The `.desktop` file's location.
    pub location: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecError {
    UnterminatedQuote,
    Empty,
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExecError::UnterminatedQuote => f.write_str("the app's command line has an unclosed quote"),
            ExecError::Empty => f.write_str("the app has no command to run"),
        }
    }
}

impl std::error::Error for ExecError {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    text: String,
    quoted: bool,
}

/// Splits an already string-unescaped `Exec` value into arguments. Inside double quotes,
/// `\"`, `` \` ``, `\$` and `\\` stand for the character; outside, a backslash escapes the next.
fn tokenize(exec: &str) -> Result<Vec<Token>, ExecError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quoted = false;
    let mut in_quotes = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' => in_quotes = false,
                '\\' => match chars.next() {
                    Some(e @ ('"' | '`' | '$' | '\\')) => current.push(e),
                    Some(other) => {
                        current.push('\\');
                        current.push(other);
                    }
                    None => return Err(ExecError::UnterminatedQuote),
                },
                _ => current.push(c),
            }
            continue;
        }
        match c {
            ' ' | '\t' | '\n' => {
                if in_token {
                    tokens.push(Token { text: std::mem::take(&mut current), quoted });
                    in_token = false;
                    quoted = false;
                }
            }
            '"' => {
                in_quotes = true;
                in_token = true;
                quoted = true;
            }
            '\\' => {
                in_token = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            _ => {
                in_token = true;
                current.push(c);
            }
        }
    }
    if in_quotes {
        return Err(ExecError::UnterminatedQuote);
    }
    if in_token {
        tokens.push(Token { text: current, quoted });
    }
    Ok(tokens)
}

/// Whether the command takes several targets at once (`%F`, `%U`), one per launch (`%f`, `%u`),
/// or none.
fn arity(tokens: &[Token]) -> (bool, bool) {
    let mut list = false;
    let mut single = false;
    for token in tokens {
        let mut chars = token.text.chars();
        while let Some(c) = chars.next() {
            if c == '%' {
                match chars.next() {
                    Some('F' | 'U') => list = true,
                    Some('f' | 'u') => single = true,
                    _ => {}
                }
            }
        }
    }
    (list, single)
}

/// The argument vectors to run. `targets` are file paths or URLs; `%f`/`%F` take local paths
/// (a `file://` URL is decoded, other URLs are dropped), `%u`/`%U` take either as given. A
/// single-target code with several targets runs the command once per target, as the spec asks.
pub fn expand(exec: &str, targets: &[String], context: &ExecContext) -> Result<Vec<Vec<String>>, ExecError> {
    let tokens = tokenize(exec)?;
    if tokens.is_empty() {
        return Err(ExecError::Empty);
    }
    let (list, single) = arity(&tokens);
    let runs: Vec<Option<&String>> = if !list && single && targets.len() > 1 {
        targets.iter().map(Some).collect()
    } else {
        vec![targets.first()]
    };
    let lines: Vec<Vec<String>> = runs
        .into_iter()
        .filter_map(|target| expand_line(&tokens, target, targets, context))
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() { Err(ExecError::Empty) } else { Ok(lines) }
}

/// One command line with `target` as the `%f`/`%u` value. `None` when `%f` was given a URL it
/// cannot take, so that run is skipped rather than started without its file.
fn expand_line(tokens: &[Token], target: Option<&String>, all: &[String], context: &ExecContext) -> Option<Vec<String>> {
    let local = |t: &String| local_path(t);
    let mut line = Vec::new();
    for token in tokens {
        match token.text.as_str() {
            "%F" => {
                line.extend(all.iter().filter_map(local));
                continue;
            }
            "%U" => {
                line.extend(all.iter().cloned());
                continue;
            }
            "%i" => {
                if let Some(icon) = context.icon {
                    line.push("--icon".into());
                    line.push(icon.into());
                }
                continue;
            }
            _ => {}
        }
        let mut out = String::new();
        let mut expanded_code = false;
        let mut chars = token.text.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let Some(code) = chars.next() else { break };
            if code != '%' {
                expanded_code = true;
            }
            match code {
                '%' => out.push('%'),
                'f' => match target {
                    Some(t) => out.push_str(&local(t)?),
                    None => {}
                },
                'u' => out.push_str(target.map_or("", String::as_str)),
                // A list code inside a longer argument can only carry one target.
                'F' => out.push_str(&all.first().and_then(local).unwrap_or_default()),
                'U' => out.push_str(all.first().map_or("", String::as_str)),
                'i' => out.push_str(context.icon.unwrap_or("")),
                'c' => out.push_str(context.name),
                'k' => out.push_str(context.location),
                // Deprecated (%d %D %n %N %v %m) and unknown codes expand to nothing.
                _ => {}
            }
        }
        // A bare `%f` with no file leaves no empty argument behind; a quoted "" stays.
        if !out.is_empty() || (token.quoted && !expanded_code) {
            line.push(out);
        }
    }
    Some(line)
}

/// A path as `%f` takes it: as given, or decoded from a `file://` URL. Other URLs have none.
fn local_path(target: &String) -> Option<String> {
    if let Some(rest) = target.strip_prefix("file://") {
        // `file:///p` or `file://localhost/p`.
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        return path.starts_with('/').then(|| percent_decode(path));
    }
    (!target.contains("://")).then(|| target.clone())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(byte) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> ExecContext<'static> {
        ExecContext { name: "Text Editor", icon: Some("org.gnome.TextEditor"), location: "/usr/share/applications/te.desktop" }
    }

    fn run(exec: &str, targets: &[&str]) -> Vec<Vec<String>> {
        let targets: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
        expand(exec, &targets, &context()).unwrap()
    }

    #[test]
    fn field_codes() {
        assert_eq!(run("editor %F", &["/a b", "file:///c%20d"]), [vec!["editor", "/a b", "/c d"]], "%F takes every file, decoded");
        assert_eq!(run("editor %F", &["https://x.org"]), [vec!["editor"]], "%F drops a remote URL");
        assert_eq!(run("browser %U", &["https://x.org", "/tmp/f"]), [vec!["browser", "https://x.org", "/tmp/f"]]);
        assert_eq!(
            run("viewer %f", &["/a", "/b"]),
            [vec!["viewer", "/a"], vec!["viewer", "/b"]],
            "a single-file code runs once per file"
        );
        assert_eq!(run("viewer %f", &[]), [vec!["viewer"]], "a missing file leaves no empty argument");
        assert_eq!(run("viewer --file=%f", &["/a"]), [vec!["viewer", "--file=/a"]], "a code inside an argument");
        assert_eq!(
            run("app %i %c %k", &[]),
            [vec!["app", "--icon", "org.gnome.TextEditor", "Text Editor", "/usr/share/applications/te.desktop"]]
        );
        assert_eq!(run("app 100%% %d %m", &[]), [vec!["app", "100%"]], "%% is a percent, deprecated codes vanish");
    }

    #[test]
    fn quoting() {
        assert_eq!(
            run(r#"sh -c "echo \"hi\" \$HOME \\ \`x\`""#, &[]),
            [vec!["sh", "-c", r#"echo "hi" $HOME \ `x`"#]],
            "the four quoted escapes"
        );
        assert_eq!(run(r#""/opt/My App/run" "" x"#, &[]), [vec!["/opt/My App/run", "", "x"]], "a quoted path and an empty argument");
        assert_eq!(run(r"a\ b", &[]), [vec!["a b"]], "an escaped space outside quotes");
        assert_eq!(expand(r#"a "b"#, &[], &context()), Err(ExecError::UnterminatedQuote));
        assert_eq!(expand("   ", &[], &context()), Err(ExecError::Empty));
    }

    #[test]
    fn string_escapes_come_first() {
        use super::super::desktop_entry::unescape;
        // In the file, `\\"` is a string-escaped backslash before the quote, so the Exec quoting sees `\"`.
        let raw = r#"sh -c "echo \\"hi\\"""#;
        assert_eq!(expand(&unescape(raw), &[], &context()).unwrap(), [vec!["sh", "-c", r#"echo "hi""#]]);
    }
}
