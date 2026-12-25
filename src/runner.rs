use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
    pub needs_sudo: bool,
    pub interactive: bool,
    pub cwd: Option<PathBuf>,
}

impl CommandSpec {
    pub fn new(label: impl Into<String>, program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            label: label.into(),
            program: program.into(),
            args,
            needs_sudo: false,
            interactive: false,
            cwd: None,
        }
    }

    #[allow(dead_code)]
    pub fn with_sudo(mut self, needs_sudo: bool) -> Self {
        self.needs_sudo = needs_sudo;
        self
    }

    pub fn with_interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    #[allow(dead_code)]
    pub fn with_cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Human-readable preview shown in confirmation modals, dry-run mode, and logs.
    pub fn display(&self) -> String {
        let mut parts = Vec::with_capacity(self.args.len() + 2);
        if self.needs_sudo {
            parts.push("sudo".to_string());
        }
        parts.push(self.program.clone());
        parts.extend(self.args.iter().map(|arg| display_arg(arg)));
        parts.join(" ")
    }

    pub fn to_command(&self) -> Command {
        let mut cmd = if self.needs_sudo {
            let mut c = Command::new("sudo");
            c.arg(&self.program);
            c
        } else {
            Command::new(&self.program)
        };
        cmd.args(&self.args);
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        cmd
    }
}

#[derive(Debug)]
pub enum RunnerEvent {
    Started { label: String, command: String },
    Line { line: String, is_stderr: bool },
    Finished { label: String, result: Result<i32, String> },
}

fn display_arg(arg: &str) -> String {
    if arg.is_empty()
        || arg
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '$' | '`' | '\\'))
    {
        shell_quote(arg)
    } else {
        arg.to_string()
    }
}

/// POSIX single-quote escaping so arguments can be safely passed to `script -c`.
pub fn shell_quote(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('\'');
    for ch in arg.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Runs a non-interactive command on a background thread and streams stdout/stderr lines.
pub fn spawn_captured(spec: CommandSpec, tx: Sender<RunnerEvent>) {
    thread::spawn(move || {
        let display = spec.display();
        let label = spec.label.clone();
        let _ = tx.send(RunnerEvent::Started {
            label: label.clone(),
            command: display,
        });

        let mut cmd = spec.to_command();
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = tx.send(RunnerEvent::Finished {
                    label,
                    result: Err(err.to_string()),
                });
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let tx_out = tx.clone();
        let out_handle = thread::spawn(move || {
            if let Some(stream) = stdout {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let _ = tx_out.send(RunnerEvent::Line {
                        line,
                        is_stderr: false,
                    });
                }
            }
        });

        let tx_err = tx.clone();
        let err_handle = thread::spawn(move || {
            if let Some(stream) = stderr {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let _ = tx_err.send(RunnerEvent::Line {
                        line,
                        is_stderr: true,
                    });
                }
            }
        });

        let status = child.wait();
        let _ = out_handle.join();
        let _ = err_handle.join();

        let result = match status {
            Ok(s) => Ok(s.code().unwrap_or(-1)),
            Err(err) => Err(err.to_string()),
        };
        let _ = tx.send(RunnerEvent::Finished { label, result });
    });
}

/// Runs an interactive command after the caller has exited raw mode/alternate screen.
///
/// If `log_path` is provided and util-linux `script` is available, terminal output is also
/// recorded to `log_path` (including interactive `sudo` sessions) so the Logs tab can show it
/// after returning to the TUI.
pub fn run_interactive(spec: &CommandSpec, log_path: Option<&Path>) -> io::Result<ExitStatus> {
    println!("\n=== {} ===", spec.label);
    println!("$ {}\n", spec.display());
    io::stdout().flush()?;

    let status = if let Some(path) = log_path
        && has_script_binary()
    {
        let mut cmd_parts = Vec::with_capacity(spec.args.len() + 2);
        if spec.needs_sudo {
            cmd_parts.push("sudo".to_string());
        }
        cmd_parts.push(spec.program.clone());
        cmd_parts.extend(spec.args.iter().cloned());
        let command_line = cmd_parts
            .iter()
            .map(|p| shell_quote(p))
            .collect::<Vec<_>>()
            .join(" ");

        let mut cmd = Command::new("script");
        cmd.args(["-q", "-e", "-f", "-c", &command_line]);
        cmd.arg(path);
        if let Some(cwd) = &spec.cwd {
            cmd.current_dir(cwd);
        }
        cmd.status()?
    } else {
        spec.to_command().status()?
    };

    println!("\n--- exited with status: {status} ---");
    print!("Press Enter to return to homelab-setup...");
    io::stdout().flush()?;
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
    Ok(status)
}

fn has_script_binary() -> bool {
    Command::new("script")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Strips ANSI escape sequences so recorded `script` transcripts render cleanly in the TUI.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => break,
            }
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_display_prefixes_sudo_and_quotes_spaces() {
        let spec = CommandSpec::new(
            "Upgrade",
            "dnf",
            vec!["upgrade".into(), "-y".into(), "my pkg".into()],
        )
        .with_sudo(true);
        assert_eq!(spec.display(), "sudo dnf upgrade -y 'my pkg'");
    }

    #[test]
    fn shell_quote_escapes_single_quotes() {
        assert_eq!(shell_quote("it's ok"), "'it'\\''s ok'");
    }

    #[test]
    fn strip_ansi_removes_sgr_and_cr() {
        assert_eq!(strip_ansi("\x1b[32mhello\x1b[0m\r\n"), "hello\n");
    }
}
