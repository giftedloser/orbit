//! ConPTY: the pseudoconsole Windows has had since 10 1809.
//!
//! Two pipes and a pseudoconsole handle. The child is attached to the
//! pseudoconsole through its startup attributes; what it prints arrives on
//! one pipe as VT sequences, and what we write to the other reaches it as
//! key presses.

use crate::{Command, Size};
use std::{
    collections::BTreeMap,
    ffi::{c_void, OsStr, OsString},
    fs::File,
    io::{self, Read, Write},
    mem,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle},
    },
    ptr,
    sync::{Arc, Mutex},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_BROKEN_PIPE, HANDLE, WAIT_OBJECT_0},
    System::{
        Console::{ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON},
        Pipes::{CreatePipe, PeekNamedPipe},
        Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
            InitializeProcThreadAttributeList, TerminateProcess, UpdateProcThreadAttribute,
            WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
            INFINITE, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            STARTF_USESTDHANDLES, STARTUPINFOEXW,
        },
    },
};

pub struct Reader(File);

impl Reader {
    pub fn available(&self) -> usize {
        let mut available = 0u32;
        let ok = unsafe {
            PeekNamedPipe(
                self.0.as_raw_handle() as HANDLE,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                &mut available,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            0
        } else {
            available as usize
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buf) {
            // The pseudoconsole closed its end: that is the end of output.
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            other => other,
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
    /// The pseudoconsole, until it is closed.
    console: Mutex<Option<HPCON>>,
    process: HANDLE,
    pid: u32,
}

// The handles are plain kernel objects, usable from any thread.
unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}

impl Inner {
    /// Close the pseudoconsole (once). The child is told its console went
    /// away, and the reader sees the end of output when the rest has been
    /// read.
    fn close_console(&self) {
        let console = self.console.lock().ok().and_then(|mut c| c.take());
        if let Some(console) = console {
            unsafe { ClosePseudoConsole(console) };
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.close_console();
        unsafe { CloseHandle(self.process) };
    }
}

#[derive(Clone)]
pub struct Child(Arc<Inner>);

impl Child {
    pub fn resize(&self, size: Size) -> io::Result<()> {
        let console = self.0.console.lock().map_err(|_| io::ErrorKind::Other)?;
        let Some(console) = *console else {
            return Ok(());
        };
        check(unsafe { ResizePseudoConsole(console, coord(size)) })
    }

    pub fn wait(&self) -> Option<i32> {
        let mut code = 0u32;
        unsafe {
            WaitForSingleObject(self.0.process, INFINITE);
            GetExitCodeProcess(self.0.process, &mut code);
        }
        // Nothing else will write to the console now; closing it is what
        // ends the reader's stream.
        self.0.close_console();
        Some(code as i32)
    }

    pub fn kill(&self) {
        let inner = self.0.clone();
        // Closing can wait on the console host; never do that on the
        // caller's thread, which is usually the UI's.
        std::thread::spawn(move || {
            inner.close_console();
            // Programs get a moment to react to their console closing.
            unsafe {
                if WaitForSingleObject(inner.process, 3000) != WAIT_OBJECT_0 {
                    TerminateProcess(inner.process, 1);
                }
            }
        });
    }

    pub fn pid(&self) -> u32 {
        self.0.pid
    }
}

fn coord(size: Size) -> COORD {
    COORD {
        X: size.cols.clamp(1, i16::MAX as u16) as i16,
        Y: size.rows.clamp(1, i16::MAX as u16) as i16,
    }
}

fn check(hresult: i32) -> io::Result<()> {
    if hresult >= 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(hresult))
    }
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

/// A kernel handle that is closed when dropped.
struct Owned(HANDLE);

impl Owned {
    fn into_file(self) -> File {
        let handle = self.0;
        mem::forget(self);
        unsafe { File::from_raw_handle(handle as _) }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn pipe() -> io::Result<(Owned, Owned)> {
    let (mut read, mut write) = (ptr::null_mut(), ptr::null_mut());
    if unsafe { CreatePipe(&mut read, &mut write, ptr::null(), 0) } == 0 {
        return Err(last_error());
    }
    Ok((Owned(read), Owned(write)))
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// One argument, quoted the way the C runtime's parser expects: backslashes
/// are literal except before a quote, where they must be doubled.
fn quote_arg(arg: &str, out: &mut String) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                backslashes = 0;
                out.push('"');
                continue;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
            }
        }
        if c != '\\' {
            out.push(c);
        }
    }
    // Backslashes before the closing quote would escape it.
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
}

fn command_line(program: &str, args: &[String]) -> Vec<u16> {
    let mut line = String::new();
    quote_arg(program, &mut line);
    for arg in args {
        line.push(' ');
        quote_arg(arg, &mut line);
    }
    wide(OsStr::new(&line))
}

/// This process's environment with `extra` on top, as the double-null
/// terminated block `CreateProcessW` takes. Names are case-insensitive on
/// Windows, and the block is expected sorted.
fn environment_block(extra: &[(String, String)]) -> Vec<u16> {
    let mut vars: BTreeMap<String, (OsString, OsString)> = std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().to_uppercase(), (k, v)))
        .collect();
    for (k, v) in extra {
        vars.insert(k.to_uppercase(), (k.into(), v.into()));
    }
    let mut block = Vec::new();
    for (name, value) in vars.values() {
        block.extend(name.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

pub fn spawn(command: &Command, size: Size) -> io::Result<(Reader, Writer, Child)> {
    let (input_read, input_write) = pipe()?;
    let (output_read, output_write) = pipe()?;

    let mut console: HPCON = 0;
    check(unsafe {
        CreatePseudoConsole(coord(size), input_read.0, output_write.0, 0, &mut console)
    })?;
    // The pseudoconsole holds its own copies of its ends of the pipes.
    drop((input_read, output_write));
    // From here on, dropping this closes the console again.
    let mut inner = Inner {
        console: Mutex::new(Some(console)),
        process: ptr::null_mut(),
        pid: 0,
    };

    // A one-entry attribute list that says "attach to this pseudoconsole".
    let mut list_size = 0usize;
    unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut list_size) };
    let mut list = vec![0u8; list_size];
    let list_ptr = list.as_mut_ptr() as *mut c_void;
    if unsafe { InitializeProcThreadAttributeList(list_ptr, 1, 0, &mut list_size) } == 0 {
        return Err(last_error());
    }
    let attached = unsafe {
        UpdateProcThreadAttribute(
            list_ptr,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            console as *const c_void,
            mem::size_of::<HPCON>(),
            ptr::null_mut(),
            ptr::null(),
        )
    };
    if attached == 0 {
        let err = last_error();
        unsafe { DeleteProcThreadAttributeList(list_ptr) };
        return Err(err);
    }

    let mut startup: STARTUPINFOEXW = unsafe { mem::zeroed() };
    startup.StartupInfo.cb = mem::size_of::<STARTUPINFOEXW>() as u32;
    // Without this a child started from a process whose own output is
    // redirected inherits that redirection instead of the pseudoconsole.
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.lpAttributeList = list_ptr;

    let program = command.program.as_deref().unwrap_or("powershell.exe");
    let mut line = command_line(program, &command.args);
    let environment = environment_block(&command.env);
    let cwd = command.cwd.as_ref().map(|d| wide(d.as_os_str()));

    let mut info: PROCESS_INFORMATION = unsafe { mem::zeroed() };
    let created = unsafe {
        CreateProcessW(
            ptr::null(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            environment.as_ptr() as *const c_void,
            cwd.as_ref().map_or(ptr::null(), |d| d.as_ptr()),
            &startup.StartupInfo,
            &mut info,
        )
    };
    let err = last_error();
    unsafe { DeleteProcThreadAttributeList(list_ptr) };
    if created == 0 {
        return Err(err);
    }
    unsafe { CloseHandle(info.hThread) };
    inner.process = info.hProcess;
    inner.pid = info.dwProcessId;

    Ok((
        Reader(output_read.into_file()),
        Writer(input_write.into_file()),
        Child(Arc::new(inner)),
    ))
}

#[cfg(test)]
mod tests {
    use super::quote_arg;

    fn quoted(arg: &str) -> String {
        let mut out = String::new();
        quote_arg(arg, &mut out);
        out
    }

    #[test]
    fn quoting_follows_the_c_runtime_rules() {
        assert_eq!(quoted("plain"), "plain");
        assert_eq!(quoted(""), "\"\"");
        assert_eq!(quoted("two words"), "\"two words\"");
        assert_eq!(quoted(r"C:\dir\file"), r"C:\dir\file");
        assert_eq!(quoted(r"C:\my dir\"), r#""C:\my dir\\""#);
        assert_eq!(quoted(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quoted(r#"back\"slash"#), r#""back\\\"slash""#);
    }
}
