//! `openpty`: a master and a slave file descriptor. The child gets the
//! slave as its terminal, in a session of its own; we keep the master.

use crate::{Command, Size};
use std::{
    ffi::CStr,
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::Stdio,
    ptr,
    sync::{Arc, OnceLock},
};

pub struct Reader(File);

impl Reader {
    pub fn available(&self) -> usize {
        let mut n: libc::c_int = 0;
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), libc::FIONREAD as _, &mut n) };
        if r == 0 {
            n.max(0) as usize
        } else {
            0
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.0.read(buf) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // Linux reports "the other side is gone" as an I/O error.
                Err(e) if e.raw_os_error() == Some(libc::EIO) => return Ok(0),
                other => return other,
            }
        }
    }
}

pub struct Writer(File);

impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct Inner {
    master: OwnedFd,
    pid: u32,
    /// The exit status, once someone has waited for it.
    status: OnceLock<Option<i32>>,
}

#[derive(Clone)]
pub struct Child(Arc<Inner>);

impl Child {
    pub fn resize(&self, size: Size) -> io::Result<()> {
        let ws = winsize(size);
        let r = unsafe { libc::ioctl(self.0.master.as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn wait(&self) -> Option<i32> {
        *self.0.status.get_or_init(|| {
            let mut status: libc::c_int = 0;
            loop {
                let r = unsafe { libc::waitpid(self.0.pid as libc::pid_t, &mut status, 0) };
                if r >= 0 {
                    break;
                }
                if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    return None;
                }
            }
            libc::WIFEXITED(status).then(|| libc::WEXITSTATUS(status))
        })
    }

    pub fn kill(&self) {
        // What a closing terminal sends. The shell is the session leader;
        // when it goes, the kernel hangs up whatever it was running.
        if self.0.status.get().is_none() {
            unsafe { libc::kill(self.0.pid as libc::pid_t, libc::SIGHUP) };
        }
    }

    pub fn pid(&self) -> u32 {
        self.0.pid
    }

    pub fn foreground_process_group(&self) -> Option<i32> {
        let pgrp = unsafe { libc::tcgetpgrp(self.0.master.as_raw_fd()) };
        (pgrp > 0).then_some(pgrp)
    }
}

impl Child {
    /// The process to ask about: whatever is in the foreground, or the
    /// shell itself once the terminal has no foreground group.
    fn subject(&self) -> libc::pid_t {
        self.foreground_process_group()
            .unwrap_or(self.0.pid as libc::pid_t)
    }

    pub fn foreground_process_name(&self) -> Option<String> {
        process_name(self.foreground_process_group()?)
    }

    pub fn working_directory(&self) -> Option<std::path::PathBuf> {
        working_directory(self.subject())
    }
}

#[cfg(target_os = "macos")]
fn process_name(pid: libc::pid_t) -> Option<String> {
    let mut buf = [0u8; 256];
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

#[cfg(target_os = "macos")]
fn working_directory(pid: libc::pid_t) -> Option<std::path::PathBuf> {
    unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
        let r = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&mut info as *mut libc::proc_vnodepathinfo).cast(),
            size,
        );
        if r != size {
            return None;
        }
        // The path is a fixed, NUL-terminated buffer declared as an array
        // of arrays.
        let bytes: Vec<u8> = info
            .pvi_cdir
            .vip_path
            .iter()
            .flat_map(|row| row.iter())
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        (!bytes.is_empty())
            .then(|| std::path::PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
    }
}

#[cfg(not(target_os = "macos"))]
fn process_name(pid: libc::pid_t) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|s| s.trim().to_string())
}

#[cfg(not(target_os = "macos"))]
fn working_directory(pid: libc::pid_t) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

fn winsize(size: Size) -> libc::winsize {
    libc::winsize {
        ws_row: size.rows.max(1),
        ws_col: size.cols.max(1),
        ws_xpixel: size.cols.saturating_mul(size.cell_width),
        ws_ypixel: size.rows.saturating_mul(size.cell_height),
    }
}

/// The current user's account: (name, home, shell).
fn account() -> Option<(String, String, String)> {
    let mut buf = [0 as libc::c_char; 2048];
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut result: *mut libc::passwd = ptr::null_mut();
    let r = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut entry,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if r != 0 || result.is_null() {
        return None;
    }
    let text = |p: *const libc::c_char| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    Some((
        text(entry.pw_name),
        text(entry.pw_dir),
        text(entry.pw_shell),
    ))
}

/// The program to run when none was asked for: the user's shell, as a login
/// shell.
fn login_shell(user: &str, home: &str, shell: &str) -> (String, Vec<String>, Option<String>) {
    let name = shell.rsplit('/').next().unwrap_or(shell);
    if cfg!(target_os = "macos") {
        // macOS terminals start shells through login(1), which sets up the
        // session the way Terminal.app does. -f: already authenticated,
        // -l: stay in this directory, -p: keep the environment, -q: no
        // "Last login" line for users who asked for quiet.
        let quiet = std::path::Path::new(home).join(".hushlogin").exists();
        let flags = if quiet { "-qflp" } else { "-flp" };
        let exec = format!("exec -a -{name} {shell}");
        (
            "/usr/bin/login".into(),
            vec![
                flags.into(),
                user.into(),
                "/bin/zsh".into(),
                "-fc".into(),
                exec,
            ],
            None,
        )
    } else {
        // A leading dash in argv[0] is how a shell knows it is a login
        // shell.
        (shell.into(), Vec::new(), Some(format!("-{name}")))
    }
}

pub fn spawn(command: &Command, size: Size) -> io::Result<(Reader, Writer, Child)> {
    let (mut master, mut slave) = (-1, -1);
    let ws = winsize(size);
    let r = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            ptr::null_mut(),
            ptr::null_mut(),
            &ws as *const libc::winsize as *mut libc::winsize,
        )
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };

    unsafe {
        // Only the slave's copies on stdin/stdout/stderr belong in the
        // child. An extra inherited slave keeps the terminal open even
        // after the program closes its standard streams.
        for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
            if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        // Tell the line discipline input is UTF-8, so erasing a character
        // erases all of its bytes.
        let mut termios: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(master.as_raw_fd(), &mut termios) == 0 {
            termios.c_iflag |= libc::IUTF8;
            libc::tcsetattr(master.as_raw_fd(), libc::TCSANOW, &termios);
        }
    }

    let account = account();
    let (program, args, arg0) = match &command.program {
        Some(program) => (program.clone(), command.args.clone(), None),
        None => {
            let fallback = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
            match &account {
                Some((user, home, shell)) if !shell.is_empty() => login_shell(user, home, shell),
                _ => (fallback, Vec::new(), None),
            }
        }
    };

    let mut std_command = std::process::Command::new(&program);
    std_command.args(&args);
    if let Some(arg0) = arg0 {
        std_command.arg0(arg0);
    }
    if let Some((user, home, shell)) = &account {
        std_command.env("USER", user).env("LOGNAME", user);
        if std::env::var_os("HOME").is_none() {
            std_command.env("HOME", home);
        }
        if !shell.is_empty() {
            std_command.env("SHELL", shell);
        }
    }
    std_command.envs(command.env.iter().map(|(k, v)| (k, v)));
    if let Some(cwd) = &command.cwd {
        std_command.current_dir(cwd);
    }
    std_command
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave));

    unsafe {
        std_command.pre_exec(|| {
            // A session of its own, with the slave (already on fd 0) as its
            // controlling terminal.
            if libc::setsid() < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            // Whatever this process ignores or blocks, the child starts
            // clean.
            for signal in [
                libc::SIGCHLD,
                libc::SIGHUP,
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGTERM,
                libc::SIGALRM,
                libc::SIGPIPE,
            ] {
                libc::signal(signal, libc::SIG_DFL);
            }
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, ptr::null_mut());
            Ok(())
        });
    }

    // Dropping std's handle neither kills nor reaps; `Child::wait` reaps.
    let pid = std_command.spawn()?.id();
    // `std_command` still holds the slave; let go so the reader sees the end
    // when the child does.
    drop(std_command);

    let reader = File::from(master.try_clone()?);
    let writer = File::from(master.try_clone()?);
    Ok((
        Reader(reader),
        Writer(writer),
        Child(Arc::new(Inner {
            master,
            pid,
            status: OnceLock::new(),
        })),
    ))
}
