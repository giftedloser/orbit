//! Start a program on a pseudoterminal.
//!
//! One small API over the two things operating systems offer: ConPTY on
//! Windows, `openpty` on Unix. I/O is plain blocking `Read` and `Write`, meant
//! to be driven from a thread each; there is no event loop to register with
//! and no async runtime.
//!
//! ```no_run
//! use std::io::Read;
//!
//! let command = orbit_pty::Command {
//!     program: Some("git".into()),
//!     args: vec!["status".into()],
//!     ..Default::default()
//! };
//! let size = orbit_pty::Size { rows: 24, cols: 80, ..Default::default() };
//! let mut pty = orbit_pty::spawn(&command, size)?;
//!
//! // Windows only closes the output once the child is known to be gone,
//! // so someone has to wait for it.
//! let child = pty.child.clone();
//! std::thread::spawn(move || child.wait());
//!
//! let mut output = Vec::new();
//! pty.reader.read_to_end(&mut output)?;
//! # Ok::<(), std::io::Error>(())
//! ```

use std::{io, path::PathBuf};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as sys;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;

/// The terminal's size, in cells and (for programs that ask) in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

/// What to run.
#[derive(Clone, Debug, Default)]
pub struct Command {
    /// The program. `None` runs the user's login shell (Unix) or
    /// `powershell.exe` (Windows).
    pub program: Option<String>,
    pub args: Vec<String>,
    /// Where to start. `None` inherits this process's directory.
    pub cwd: Option<PathBuf>,
    /// Variables to set on top of this process's environment.
    pub env: Vec<(String, String)>,
}

/// A program running on a pseudoterminal.
pub struct Pty {
    /// What the program prints.
    pub reader: Reader,
    /// What the program reads as typed.
    pub writer: Writer,
    pub child: Child,
}

/// The read side. Reads block until there is output, and return `Ok(0)` once
/// the program has exited and everything it printed has been read.
pub struct Reader(sys::Reader);

impl Reader {
    /// Bytes that can be read right now without blocking.
    pub fn available(&self) -> usize {
        self.0.available()
    }
}

impl io::Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

/// The write side. Writes block while the program isn't reading.
pub struct Writer(sys::Writer);

impl io::Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// A handle on the running program. Cheap to clone and safe to share.
#[derive(Clone)]
pub struct Child(sys::Child);

impl Child {
    /// Tell the program the terminal changed size.
    pub fn resize(&self, size: Size) -> io::Result<()> {
        self.0.resize(size)
    }

    /// Block until the program exits. Returns its exit code, or `None` if a
    /// signal ended it. Call this from one thread: on Windows it is also
    /// what lets the reader see the end of output.
    pub fn wait(&self) -> Option<i32> {
        self.0.wait()
    }

    /// End the program, as closing the terminal window would.
    pub fn kill(&self) {
        self.0.kill()
    }

    pub fn pid(&self) -> u32 {
        self.0.pid()
    }

    /// The process group in the foreground of the terminal: whatever is
    /// running right now, whether the shell or something it started.
    #[cfg(unix)]
    pub fn foreground_process_group(&self) -> Option<i32> {
        self.0.foreground_process_group()
    }

    /// The name of the program in the foreground (`vim`, `cargo`, or the
    /// shell itself when it is idle).
    #[cfg(unix)]
    pub fn foreground_process_name(&self) -> Option<String> {
        self.0.foreground_process_name()
    }

    /// The working directory of the program in the foreground, or of the
    /// shell when nothing else is.
    #[cfg(unix)]
    pub fn working_directory(&self) -> Option<PathBuf> {
        self.0.working_directory()
    }
}

/// Start `command` on a new pseudoterminal of the given size.
pub fn spawn(command: &Command, size: Size) -> io::Result<Pty> {
    // The native Windows APIs accept NUL-terminated strings and otherwise
    // silently run a truncated command or environment block. Reject these
    // inputs consistently with std::process::Command on Unix.
    if command.program.as_ref().is_some_and(|p| p.contains('\0'))
        || command.args.iter().any(|arg| arg.contains('\0'))
        || command
            .cwd
            .as_ref()
            .is_some_and(|p| p.as_os_str().as_encoded_bytes().contains(&0))
        || command.env.iter().any(|(name, value)| {
            name.is_empty() || name.contains(['\0', '=']) || value.contains('\0')
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "PTY command contains a NUL byte or an invalid environment variable name",
        ));
    }
    let (reader, writer, child) = sys::spawn(command, size)?;
    Ok(Pty {
        reader: Reader(reader),
        writer: Writer(writer),
        child: Child(child),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    const SIZE: Size = Size {
        rows: 24,
        cols: 80,
        cell_width: 8,
        cell_height: 16,
    };

    /// A command the platform's shell runs.
    fn shell(script: &str) -> Command {
        if cfg!(windows) {
            Command {
                program: Some("cmd.exe".into()),
                args: vec!["/d".into(), "/c".into(), script.into()],
                ..Default::default()
            }
        } else {
            Command {
                program: Some("/bin/sh".into()),
                args: vec!["-c".into(), script.into()],
                ..Default::default()
            }
        }
    }

    /// Run to the end: everything printed, and the exit code.
    fn run(command: &Command) -> (String, Option<i32>) {
        let mut pty = spawn(command, SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());
        let mut out = Vec::new();
        // Linux reports a closed terminal as an error; the reader turns
        // that into the end of output.
        pty.reader.read_to_end(&mut out).expect("read");
        (
            String::from_utf8_lossy(&out).into_owned(),
            waiter.join().unwrap(),
        )
    }

    #[test]
    fn output_and_exit_code_come_back() {
        let (out, code) = run(&shell("echo hello-pty&& exit 7"));
        assert!(out.contains("hello-pty"), "{out:?}");
        assert_eq!(code, Some(7));
    }

    #[test]
    fn the_environment_is_passed_on_and_added_to() {
        let mut command = shell(if cfg!(windows) {
            "echo %ORBIT_PTY_TEST%-%PATH%"
        } else {
            "echo $ORBIT_PTY_TEST-$PATH"
        });
        command.env.push(("ORBIT_PTY_TEST".into(), "added".into()));
        let (out, _) = run(&command);
        assert!(out.contains("added-"), "{out:?}");
        // The inherited PATH is there too, not just what was added.
        assert!(
            !out.contains("added-\r") && !out.contains("added-%PATH%"),
            "{out:?}"
        );
    }

    #[test]
    fn it_starts_in_the_given_directory() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let mut command = shell(if cfg!(windows) { "cd" } else { "pwd" });
        command.cwd = Some(dir.clone());
        let (out, _) = run(&command);
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert!(out.contains(&name), "{out:?} should mention {name}");
    }

    #[test]
    fn arguments_with_spaces_and_quotes_survive() {
        let command = if cfg!(windows) {
            // A script file, so the argument goes through the ordinary
            // command-line parser rather than being pasted into a command.
            let script = std::env::temp_dir().join("orbit-pty-argument-test.ps1");
            std::fs::write(&script, "param($a) Write-Output ('[' + $a + ']')").unwrap();
            Command {
                program: Some("powershell.exe".into()),
                args: vec![
                    "-NoProfile".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-File".into(),
                    script.to_string_lossy().into_owned(),
                    "two words \"quoted\" back\\slash\\".into(),
                ],
                ..Default::default()
            }
        } else {
            Command {
                program: Some("/bin/sh".into()),
                args: vec![
                    "-c".into(),
                    "printf '[%s]\\n' \"$1\"".into(),
                    "sh".into(),
                    "two words \"quoted\" back\\slash\\".into(),
                ],
                ..Default::default()
            }
        };
        let (out, _) = run(&command);
        assert!(
            out.contains("[two words \"quoted\" back\\slash\\]"),
            "{out:?}"
        );
    }

    #[test]
    fn input_reaches_the_program_and_it_is_a_terminal() {
        // A shell that reads a line and echoes it back, then exits.
        let command = shell(if cfg!(windows) {
            "set /p line= && call echo got-%line%"
        } else {
            "read line; echo got-$line"
        });
        let mut pty = spawn(&command, SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());
        pty.writer.write_all(b"typed\r").unwrap();
        pty.writer.flush().unwrap();
        let mut out = Vec::new();
        pty.reader.read_to_end(&mut out).unwrap();
        let out = String::from_utf8_lossy(&out);
        assert!(out.contains("got-typed"), "{out:?}");
        assert_eq!(waiter.join().unwrap(), Some(0));
    }

    #[test]
    fn the_program_sees_the_size_and_a_resize() {
        let command = if cfg!(windows) {
            Command {
                program: Some("powershell.exe".into()),
                args: vec![
                    "-NoProfile".into(),
                    "-Command".into(),
                    "$w=$Host.UI.RawUI.WindowSize; \"size=$($w.Width)x$($w.Height)\"; \
                     $null=[Console]::ReadLine(); \
                     $w=$Host.UI.RawUI.WindowSize; \"size=$($w.Width)x$($w.Height)\""
                        .into(),
                ],
                ..Default::default()
            }
        } else {
            shell("stty size; read line; stty size")
        };
        let mut pty = spawn(&command, SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());

        // Read until the first size shows up, then resize and let it go on.
        let mut seen = String::new();
        let mut buf = [0u8; 4096];
        let first = if cfg!(windows) { "size=80x24" } else { "24 80" };
        while !seen.contains(first) {
            let n = pty.reader.read(&mut buf).unwrap();
            assert!(n > 0, "ended before the size: {seen:?}");
            seen.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        pty.child
            .resize(Size {
                rows: 30,
                cols: 100,
                ..SIZE
            })
            .unwrap();
        pty.writer.write_all(b"\r").unwrap();
        let mut rest = Vec::new();
        pty.reader.read_to_end(&mut rest).unwrap();
        seen.push_str(&String::from_utf8_lossy(&rest));
        let second = if cfg!(windows) {
            "size=100x30"
        } else {
            "30 100"
        };
        assert!(seen.contains(second), "{seen:?}");
        waiter.join().unwrap();
    }

    #[test]
    fn killing_ends_a_program_that_would_run_forever() {
        let command = shell(if cfg!(windows) {
            "ping -n 600 127.0.0.1"
        } else {
            "sleep 600"
        });
        let mut pty = spawn(&command, SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = pty.reader.read_to_end(&mut out);
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        pty.child.kill();
        waiter.join().unwrap();
        reader.join().unwrap();
    }

    /// With no program given, the user's own shell starts, as a login shell,
    /// with a terminal to talk to.
    #[cfg(unix)]
    #[test]
    fn no_program_means_the_login_shell() {
        let mut pty = spawn(&Command::default(), SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());
        assert!(pty.child.foreground_process_group().is_some());
        // `$0` starts with a dash in a login shell; `tty` fails without a
        // terminal.
        pty.writer
            .write_all(b"echo \"shell=$0\"; tty >/dev/null && echo has-tty; exit 4\n")
            .unwrap();
        let mut out = Vec::new();
        pty.reader.read_to_end(&mut out).unwrap();
        let out = String::from_utf8_lossy(&out);
        assert!(out.contains("shell=-") || out.contains("login"), "{out:?}");
        assert!(out.contains("has-tty"), "{out:?}");
        assert_eq!(waiter.join().unwrap(), Some(4));
    }

    /// What is running in the terminal, and where, can be asked at any time.
    #[cfg(unix)]
    #[test]
    fn the_foreground_program_and_its_directory_are_known() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let mut command = shell("sleep 30");
        command.cwd = Some(dir.clone());
        let mut pty = spawn(&command, SIZE).expect("spawn");
        let child = pty.child.clone();
        let waiter = std::thread::spawn(move || child.wait());
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = pty.reader.read_to_end(&mut out);
        });
        // `sh -c 'sleep 30'` may run sleep itself or as its child; either
        // way one of the two is in the foreground within a moment.
        let mut name = None;
        for _ in 0..50 {
            name = pty.child.foreground_process_name();
            if matches!(name.as_deref(), Some("sleep" | "sh" | "dash" | "bash")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            matches!(name.as_deref(), Some("sleep" | "sh" | "dash" | "bash")),
            "{name:?}"
        );
        assert_eq!(pty.child.working_directory(), Some(dir));
        pty.child.kill();
        waiter.join().unwrap();
        reader.join().unwrap();
    }

    #[test]
    fn a_program_that_does_not_exist_is_an_error() {
        let command = Command {
            program: Some("orbit-pty-no-such-program".into()),
            ..Default::default()
        };
        assert!(spawn(&command, SIZE).is_err());
    }

    #[test]
    fn malformed_commands_are_rejected_before_starting_a_program() {
        let mut cases = Vec::new();
        let mut command = shell("echo should-not-run");
        command.args.push("before\0after".into());
        cases.push(command);
        let mut command = shell("echo should-not-run");
        command.program.as_mut().unwrap().push('\0');
        cases.push(command);
        let mut command = shell("echo should-not-run");
        let mut cwd = std::env::temp_dir().into_os_string();
        cwd.push("\0ignored");
        command.cwd = Some(cwd.into());
        cases.push(command);
        for (name, value) in [
            ("", "value"),
            ("bad=name", "value"),
            ("bad\0name", "value"),
            ("VALID", "bad\0value"),
        ] {
            let mut command = shell("echo should-not-run");
            command.env.push((name.into(), value.into()));
            cases.push(command);
        }
        for command in cases {
            match spawn(&command, SIZE) {
                Err(e) => assert_eq!(e.kind(), io::ErrorKind::InvalidInput),
                Ok(mut pty) => {
                    pty.child.kill();
                    let child = pty.child.clone();
                    let waiter = std::thread::spawn(move || child.wait());
                    let _ = pty.reader.read_to_end(&mut Vec::new());
                    waiter.join().unwrap();
                    panic!("malformed command was started");
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_standard_streams_inherit_the_slave_terminal() {
        let (out, code) = run(&shell("ls -l /proc/$$/fd"));
        assert_eq!(code, Some(0));
        let terminal_fds = out
            .lines()
            .filter(|line| line.contains("/dev/pts/"))
            .count();
        assert_eq!(
            terminal_fds, 3,
            "extra terminal descriptors inherited: {out}"
        );
    }
}
