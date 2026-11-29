# orbit-pty

Start a program on a pseudoterminal. One small API over what each operating system
offers: ConPTY on Windows, `openpty` on Unix.

I/O is plain blocking `Read` and `Write`, meant to be driven from a thread each.
There is no event loop to register with and no async runtime.

```rust
use std::io::Read;

let command = orbit_pty::Command {
    program: Some("git".into()),
    args: vec!["status".into()],
    ..Default::default()
};
let size = orbit_pty::Size { rows: 24, cols: 80, ..Default::default() };
let mut pty = orbit_pty::spawn(&command, size)?;

// Windows closes the output only once the child is known to be gone,
// so someone has to wait for it.
let child = pty.child.clone();
std::thread::spawn(move || child.wait());

let mut output = Vec::new();
pty.reader.read_to_end(&mut output)?;
```

| | |
|---|---|
| `spawn(&Command, Size)` | Start a program. `program: None` runs the user's login shell (through `login(1)` on macOS, as Terminal.app does) or `powershell.exe` on Windows. |
| `Reader` | What the program prints. `available()` says how much can be read without blocking. Returns `Ok(0)` at the end on every platform. |
| `Writer` | What the program reads as typed. |
| `Child` | `resize`, `wait` (exit code), `kill` (as closing the window would), `pid`. On Unix also what is in the foreground: its process group, its name and its working directory. Cheap to clone. |

Dependencies: `libc` on Unix, `windows-sys` on Windows. Nothing else.

## Tested where

The tests start real programs and check output, exit codes, the environment, the
working directory, argument quoting, input, the size a program sees and a resize,
and killing a program that would run forever.

They pass on Windows (ConPTY) and on Linux (run under WSL, as static binaries
cross-compiled with `--target x86_64-unknown-linux-musl`). The macOS-specific part,
starting the login shell through `login(1)`, is type-checked for macOS but has not
been run there yet.
