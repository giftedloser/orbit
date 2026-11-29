//! PTY I/O: bytes from the child into the terminal engine, keystrokes back
//! out. Three small threads per pane, each blocked on the one thing it
//! waits for:
//!
//! - the reader blocks on output, and feeds the engine;
//! - the writer blocks on a queue of input, and writes it out (a paste into
//!   a program that isn't reading must never stall the UI);
//! - the waiter blocks on the child's exit.
//!
//! Everything the engine has to say after a read is handled on the reader
//! thread: answers to the program's queries go straight to the writer,
//! shell-integration marks update the shared shell state at the moment they
//! arrive, and only what the UI must act on is sent to it.

use super::{
    marks::ShellState,
    session::{Listener, TermEvent},
    sync::FairMutex,
};
use orbit_pty::{Child, Pty, Reader, Size};
use orbit_vt::{Event, Mode, Term};
use std::{
    borrow::Cow,
    io::{self, ErrorKind, Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

/// Most bytes read before the terminal is locked no matter who holds it.
const READ_BUFFER_SIZE: usize = 0x10_0000;
/// Most bytes parsed while holding the terminal's lock. Past this the lock
/// is released so a frame can be drawn.
const MAX_LOCKED_READ: usize = u16::MAX as usize;
/// How long a program may hold the screen still with a synchronized update
/// (mode 2026) before it is shown anyway.
const SYNC_TIMEOUT: Duration = Duration::from_millis(150);
/// After the child exits, how long its last output gets to arrive before
/// the pane is declared finished regardless. (A background job can keep
/// the terminal open long after the shell is gone.)
const DRAIN_AFTER_EXIT: Duration = Duration::from_millis(150);

#[derive(Debug)]
pub enum Msg {
    Input(Cow<'static, [u8]>),
    Shutdown,
    Resize(Size),
}

type Input = Cow<'static, [u8]>;

/// The UI's handle on a running pane.
#[derive(Clone)]
pub struct EventLoopSender {
    input: Sender<Input>,
    child: Child,
}

impl EventLoopSender {
    pub fn send(&self, msg: Msg) -> io::Result<()> {
        match msg {
            Msg::Input(bytes) => self
                .input
                .send(bytes)
                .map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "PTY writer closed")),
            Msg::Resize(size) => self.child.resize(size),
            Msg::Shutdown => {
                self.child.kill();
                Ok(())
            }
        }
    }

    /// The program running in the pane.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn child(&self) -> &Child {
        &self.child
    }
}

/// Start the three threads for `pty`.
pub fn start(
    pty: Pty,
    terminal: Arc<FairMutex<Term>>,
    listener: Listener,
    shell: Arc<Mutex<ShellState>>,
) -> io::Result<EventLoopSender> {
    let Pty {
        reader,
        mut writer,
        child,
    } = pty;
    let (input, queue) = mpsc::channel::<Input>();
    let (drained, output_done) = mpsc::channel();
    let thread = |name: &str| std::thread::Builder::new().name(name.into());

    thread("PTY writer").spawn(move || {
        for bytes in queue {
            if writer
                .write_all(&bytes)
                .and_then(|_| writer.flush())
                .is_err()
            {
                break;
            }
        }
    })?;

    {
        let (listener, child) = (listener.clone(), child.clone());
        thread("PTY waiter").spawn(move || {
            let code = child.wait();
            // A closed output pipe does not mean the program has exited.
            // Always publish the status before completion: failed host panes
            // are kept open based on this code.
            listener.send(TermEvent::ChildExit(code));
            let _ = output_done.recv_timeout(DRAIN_AFTER_EXIT);
            listener.send(TermEvent::Exit);
            listener.send(TermEvent::Wakeup);
        })?;
    }

    {
        let replies = input.clone();
        thread("PTY reader").spawn(move || {
            let mut reader = ReadLoop {
                reader,
                terminal,
                listener: listener.clone(),
                shell,
                replies,
                sync_timer: Arc::new(AtomicBool::new(false)),
            };
            reader.run();
            let _ = drained.send(());
        })?;
    }

    Ok(EventLoopSender { input, child })
}

struct ReadLoop {
    reader: Reader,
    terminal: Arc<FairMutex<Term>>,
    listener: Listener,
    shell: Arc<Mutex<ShellState>>,
    /// The writer's queue, for answering the program's queries.
    replies: Sender<Input>,
    /// A delayed repaint for an unfinished synchronized update is pending.
    sync_timer: Arc<AtomicBool>,
}

impl ReadLoop {
    fn run(&mut self) {
        let mut buf = vec![0u8; READ_BUFFER_SIZE];
        loop {
            // Sleep here until the program prints something.
            let mut filled = match self.reader.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };

            // From now until this batch is parsed, the UI waits its turn
            // behind us rather than slipping in between reads.
            let terminal = self.terminal.clone();
            let lease = terminal.lease();
            let mut term = loop {
                if let Some(term) = terminal.try_lock_unfair() {
                    break term;
                }
                // A frame is being drawn. Keep reading meanwhile, as long
                // as there is more and room for it.
                if filled < buf.len() && self.reader.available() > 0 {
                    let n = self.reader.read(&mut buf[filled..]).unwrap_or(0);
                    if n > 0 {
                        filled += n;
                        continue;
                    }
                }
                break terminal.lock_unfair();
            };

            self.parse(&mut term, &buf[..filled]);
            let mut parsed = filled;
            // More arrived while parsing: take it under the same lock, up
            // to a point.
            while parsed < MAX_LOCKED_READ && self.reader.available() > 0 {
                match self.reader.read(&mut buf) {
                    Ok(n) if n > 0 => {
                        self.parse(&mut term, &buf[..n]);
                        parsed += n;
                    }
                    _ => break,
                }
            }

            let syncing = term.mode().contains(Mode::SYNC_UPDATE);
            drop(term);
            drop(lease);

            if !syncing {
                self.listener.send(TermEvent::Wakeup);
            } else if !self.sync_timer.swap(true, Ordering::AcqRel) {
                // The screen is half drawn: hold the repaint until the
                // program ends the update, or takes too long.
                let (timer, listener) = (self.sync_timer.clone(), self.listener.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(SYNC_TIMEOUT);
                    timer.store(false, Ordering::Release);
                    listener.send(TermEvent::Wakeup);
                });
            }
        }
    }

    fn parse(&self, term: &mut Term, bytes: &[u8]) {
        term.advance(bytes);
        if !term.has_events() {
            return;
        }
        for event in term.take_events() {
            match event {
                // Answers to the program's own questions go straight back.
                Event::PtyWrite(text) => {
                    let _ = self.replies.send(text.into_bytes().into());
                }
                Event::Shell(mark) => {
                    if let Ok(mut shell) = self.shell.lock() {
                        shell.apply(&mark);
                    }
                }
                other => self.listener.send(TermEvent::Vt(other)),
            }
        }
    }
}
