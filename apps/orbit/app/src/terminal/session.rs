//! A terminal session: a PTY child process feeding an `orbit_vt::Term`.
//!
//! I/O runs on its own thread (see `io`). Events are coalesced: a flood of
//! output produces one repaint per frame, never one per read.

use super::{
    io::{self, EventLoopSender, Msg},
    marks::{self, ShellState},
    sync::FairMutex,
    title::{self, TitleKind, TitleParts},
};
use crate::state::AppState;
use futures::{channel::mpsc, StreamExt};
use gpui::{ClipboardItem, Context, EventEmitter, SharedString, Task};
use orbit_vt::{
    Config as TermConfig, CursorShape as VtCursorShape, CursorStyle as VtCursorStyle,
    Event as VtEvent, Mode, Scroll, Term,
};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use univrs_core::{hosts::Host, settings::CursorShape};

/// What the PTY thread tells the UI thread.
#[derive(Debug)]
pub enum TermEvent {
    /// There is new output to draw.
    Wakeup,
    /// Something the terminal engine needs the UI for (title, bell,
    /// clipboard, a colour query).
    Vt(VtEvent),
    /// The child process ended, with its exit code if it had one.
    ChildExit(Option<i32>),
    /// The PTY is closed.
    Exit,
}

#[derive(Clone)]
pub struct Listener {
    tx: mpsc::UnboundedSender<TermEvent>,
    /// A wakeup is on its way to the UI thread; more would say the same.
    wake_pending: Arc<AtomicBool>,
}

impl Listener {
    pub fn send(&self, event: TermEvent) {
        if matches!(event, TermEvent::Wakeup) && self.wake_pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.tx.unbounded_send(event);
    }
}

/// Everything queued, leaving later output free to send a wakeup. The flag
/// clears only once the queue is empty: cleared sooner, a wakeup arriving in
/// between would be drained here with the flag left set, silencing all
/// further ones. Output that finds it still set is seen by this batch, which
/// reads the grid afterwards.
fn take_events(
    first: TermEvent,
    rx: &mut mpsc::UnboundedReceiver<TermEvent>,
    wake_pending: &AtomicBool,
) -> Vec<TermEvent> {
    let mut batch = vec![first];
    while let Ok(ev) = rx.try_recv() {
        batch.push(ev);
    }
    wake_pending.store(false, Ordering::Release);
    batch
}

/// Rendering asks about the pane's process many times a frame, and each
/// answer is a few system calls. No one can see this much staleness.
const PROCESS_TTL: Duration = Duration::from_millis(100);

type ProcessInfo = (Option<String>, Option<PathBuf>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dims {
    pub cols: usize,
    pub lines: usize,
    pub cell_w: f32,
    pub cell_h: f32,
}

impl Dims {
    fn pty_size(&self) -> orbit_pty::Size {
        orbit_pty::Size {
            rows: self.lines as u16,
            cols: self.cols as u16,
            cell_width: self.cell_w.round() as u16,
            cell_height: self.cell_h.round() as u16,
        }
    }
}

/// One per pane, so the size difference between variants doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum SessionKind {
    Local,
    Host(Host),
}

pub enum TerminalEvent {
    Output,
    TitleChanged,
    Bell,
    Exited,
    /// A program set the clipboard (OSC 52), with this many characters.
    ClipboardSet(usize),
}

/// The notice shown when a program sets the clipboard: it can swap what
/// you paste next, so it never happens silently.
pub fn clipboard_notice(chars: usize) -> String {
    format!(
        "A program copied {chars} character{} to the clipboard",
        if chars == 1 { "" } else { "s" }
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Idle,
    Quiet,
    Working,
}

pub struct Terminal {
    pub term: Arc<FairMutex<Term>>,
    sender: EventLoopSender,
    pub kind: SessionKind,
    title: Option<String>,
    pub exit_code: Option<i32>,
    pub exited: bool,
    pub dims: Dims,
    pub started: Instant,
    pub last_bell: Option<Instant>,
    pub last_output: Option<Instant>,
    /// The running command's text, keyed by when it started.
    cmd_cache: Mutex<Option<(Instant, String)>>,
    process: RefCell<Option<(Instant, ProcessInfo)>>,
    pub cwd_hint: Option<PathBuf>,
    /// The local shell's program ("" = the login shell on Unix).
    pub program: String,
    /// Shell-integration state (command running, last exit status).
    pub shell: Arc<Mutex<ShellState>>,
    _io: Task<()>,
}

impl EventEmitter<TerminalEvent> for Terminal {}

pub fn vt_cursor(shape: CursorShape, blink: bool) -> VtCursorStyle {
    VtCursorStyle {
        shape: match shape {
            CursorShape::Block | CursorShape::Orbit => VtCursorShape::Block,
            CursorShape::Beam => VtCursorShape::Beam,
            CursorShape::Underline => VtCursorShape::Underline,
        },
        blinking: blink,
    }
}

/// The engine's settings, from Orbit's.
fn term_config(s: &univrs_core::settings::Settings) -> TermConfig {
    TermConfig {
        scrollback: s.terminal.scrollback,
        default_cursor_style: vt_cursor(s.appearance.cursor_style, s.appearance.cursor_blink),
        word_separators: s.terminal.word_separators.clone(),
        // The kitty keyboard protocol, at the level `keys` implements:
        // unambiguous escape codes. Programs that ask for more get this.
        kitty_keyboard: true,
        kitty_keyboard_flags: 1,
        ..TermConfig::default()
    }
}

/// A spawned PTY + grid, not yet attached to the UI.
pub struct Spawned {
    term: Arc<FairMutex<Term>>,
    sender: EventLoopSender,
    rx: mpsc::UnboundedReceiver<TermEvent>,
    wake_pending: Arc<AtomicBool>,
    kind: SessionKind,
    dims: Dims,
    cwd: Option<PathBuf>,
    program: String,
    shell: Arc<Mutex<ShellState>>,
}

/// The theme's accent as 0xRRGGBB, for shells started from here on.
/// `spawn` is UI-free, so this can't come from `AppState`.
static SHELL_ACCENT: AtomicU32 = AtomicU32::new(0);

pub fn note_accent(c: univrs_core::Rgb) {
    let v = u32::from_be_bytes([0, c.r, c.g, c.b]);
    SHELL_ACCENT.store(v, Ordering::Relaxed);
}

impl Terminal {
    /// Spawn the child process. Fallible and UI-free so errors can be shown
    /// before any pane is created.
    pub fn spawn(
        kind: SessionKind,
        cwd: Option<PathBuf>,
        dims: Dims,
        settings: &univrs_core::settings::Settings,
        restore: Option<&str>,
    ) -> anyhow::Result<Spawned> {
        let (tx, rx) = mpsc::unbounded();
        let wake_pending = Arc::new(AtomicBool::new(false));
        let listener = Listener {
            tx,
            wake_pending: wake_pending.clone(),
        };

        let mut env: HashMap<String, String> = settings.shell.env.clone().into_iter().collect();
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        env.insert("TERM_PROGRAM".into(), "Orbit".into());
        env.insert(
            "TERM_PROGRAM_VERSION".into(),
            env!("CARGO_PKG_VERSION").into(),
        );
        if std::env::var("LANG").is_err() {
            env.insert("LANG".into(), "en_US.UTF-8".into());
        }
        // The `orbit` command sits in `bin` inside the install (beside the
        // app in a cargo build), and takes its colour from the theme.
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| {
            let dir = e.parent()?.to_path_buf();
            let bin = dir.join("bin");
            Some(if bin.is_dir() { bin } else { dir })
        }) {
            env.insert("ORBIT_BIN_DIR".into(), dir.to_string_lossy().into_owned());
        }
        let a = SHELL_ACCENT.load(Ordering::Relaxed).to_be_bytes();
        env.insert("ORBIT_ACCENT".into(), format!("{};{};{}", a[1], a[2], a[3]));
        // cargo only reports progress to terminals it recognises.
        env.entry("CARGO_TERM_PROGRESS_TERM_INTEGRATION".into())
            .or_insert_with(|| "true".into());

        let program = match &kind {
            SessionKind::Local => local_program(&settings.shell),
            SessionKind::Host(_) => String::new(),
        };
        // Every session gets its own nonce, hooks or not: OSC 133 marks
        // without it (from an SSH host, or anything a program prints) never
        // become command blocks.
        let nonce = super::integration::new_nonce();
        let shell = match &kind {
            SessionKind::Local => {
                let extra = if settings.terminal.shell_integration {
                    super::integration::apply(&mut env, &local_program(&settings.shell), &nonce)
                } else {
                    vec![]
                };
                local_shell(&settings.shell, extra)
            }
            SessionKind::Host(host) => Some(host_shell(host)?),
        };

        let working_directory = cwd.or_else(|| {
            let wd = settings.shell.working_directory.trim();
            if wd.is_empty() {
                dirs_home()
            } else {
                Some(univrs_core::paths::expand_tilde(wd))
            }
        });

        let (program_path, args) = match shell {
            Some((program, args)) => (Some(program), args),
            // The user's login shell.
            None => (None, Vec::new()),
        };
        let command = orbit_pty::Command {
            program: program_path,
            args,
            cwd: working_directory.clone(),
            env: env.into_iter().collect(),
        };
        let pty = orbit_pty::spawn(&command, dims.pty_size())?;

        let mut term = Term::new(term_config(settings), dims.lines, dims.cols);
        term.set_cell_pixels(dims.cell_w.round() as u16, dims.cell_h.round() as u16);
        term.set_shell_nonce(Some(nonce));
        // Replay a saved session's scrollback before the shell says anything.
        if let Some(text) = restore.filter(|t| !t.is_empty()) {
            term.advance(text.as_bytes());
            term.advance("\x1b[0;90m── restored ──\x1b[0m\r\n".as_bytes());
            // Nothing in a replay is a live program asking a question.
            term.take_events();
        }
        let term = Arc::new(FairMutex::new(term));
        let shell_state = Arc::new(Mutex::new(ShellState::default()));
        let sender = io::start(pty, term.clone(), listener, shell_state.clone())?;

        Ok(Spawned {
            term,
            sender,
            rx,
            wake_pending,
            kind,
            dims,
            cwd: working_directory,
            program,
            shell: shell_state,
        })
    }

    pub fn attach(s: Spawned, cx: &mut Context<Self>) -> Self {
        let Spawned {
            term,
            sender,
            rx,
            wake_pending,
            kind,
            dims,
            cwd,
            program,
            shell,
        } = s;
        let io = cx.spawn(async move |this, cx| {
            let mut rx = rx;
            while let Some(first) = rx.next().await {
                let batch = take_events(first, &mut rx, &wake_pending);
                if this.update(cx, |t, cx| t.handle_events(batch, cx)).is_err() {
                    break;
                }
            }
        });

        Self {
            term,
            sender,
            kind,
            title: None,
            exit_code: None,
            exited: false,
            dims,
            started: Instant::now(),
            last_bell: None,
            last_output: None,
            cmd_cache: Mutex::new(None),
            process: RefCell::new(None),
            cwd_hint: cwd,
            program,
            shell,
            _io: io,
        }
    }

    fn handle_events(&mut self, events: Vec<TermEvent>, cx: &mut Context<Self>) {
        let mut dirty = false;
        let mut output = false;
        for ev in events {
            match ev {
                TermEvent::Wakeup => {
                    dirty = true;
                    output = true;
                }
                TermEvent::Vt(VtEvent::MouseModeChanged | VtEvent::CursorStyleChanged) => {
                    dirty = true
                }
                TermEvent::Vt(VtEvent::Title(t)) => {
                    self.title = Some(t);
                    cx.emit(TerminalEvent::TitleChanged);
                    dirty = true;
                }
                TermEvent::Vt(VtEvent::ResetTitle) => {
                    self.title = None;
                    cx.emit(TerminalEvent::TitleChanged);
                    dirty = true;
                }
                TermEvent::Vt(VtEvent::ClipboardStore(text)) => {
                    let chars = text.chars().count();
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    cx.emit(TerminalEvent::ClipboardSet(chars));
                }
                TermEvent::Vt(VtEvent::ClipboardLoad {
                    clipboard,
                    terminator,
                }) => {
                    let text = cx
                        .read_from_clipboard()
                        .and_then(|c| c.text())
                        .unwrap_or_default();
                    self.write_str(&orbit_vt::clipboard_reply(clipboard, &text, terminator));
                }
                TermEvent::Vt(VtEvent::ColorRequest {
                    index,
                    prefix,
                    terminator,
                }) => {
                    let p = &cx.global::<AppState>().palette;
                    let c = match index {
                        0..=255 => p.ansi[index],
                        256 => p.term_fg,
                        257 => p.term_bg,
                        258 => p.cursor,
                        _ => p.term_fg,
                    };
                    let rgb = orbit_vt::Rgb::new(c.r, c.g, c.b);
                    self.write_str(&orbit_vt::color_reply(&prefix, rgb, terminator));
                }
                TermEvent::Vt(VtEvent::Bell) => {
                    self.last_bell = Some(Instant::now());
                    cx.emit(TerminalEvent::Bell);
                    dirty = true;
                }
                // Replies and shell marks are dealt with on the PTY thread.
                TermEvent::Vt(VtEvent::PtyWrite(s)) => self.write_str(&s),
                TermEvent::Vt(VtEvent::Shell(_)) => {}
                TermEvent::ChildExit(code) => self.exit_code = code,
                TermEvent::Exit => {
                    self.exited = true;
                    cx.emit(TerminalEvent::Exited);
                    dirty = true;
                }
            }
        }
        if output {
            self.last_output = Some(Instant::now());
            cx.emit(TerminalEvent::Output);
        }
        if dirty {
            cx.notify();
        }
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        if self.exited {
            return;
        }
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    /// Text of the line the cursor is on (trailing blanks trimmed).
    pub fn cursor_line(&self) -> String {
        let term = self.term.lock();
        let row = &term.grid()[term.cursor().line as i32];
        row.iter()
            .map(|cell| cell.c)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    pub fn write_str(&self, s: &str) {
        self.write(s.as_bytes().to_vec());
    }

    /// User input: snap back to the bottom and clear any selection first.
    pub fn input(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        {
            let mut term = self.term.lock();
            if term.grid().display_offset() != 0 {
                term.scroll_display(Scroll::Bottom);
            }
            term.selection = None;
        }
        self.write(bytes);
    }

    /// Paste text, honouring bracketed paste mode.
    pub fn paste(&self, text: &str) {
        let bracketed = self.mode().contains(Mode::BRACKETED_PASTE);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        if bracketed {
            self.input(bracketed_paste(&text).into_bytes());
        } else {
            self.input(text.into_bytes());
        }
    }

    pub fn mode(&self) -> Mode {
        self.term.lock().mode()
    }

    pub fn resize(&mut self, dims: Dims) {
        if dims == self.dims || dims.cols == 0 || dims.lines == 0 {
            return;
        }
        self.dims = dims;
        {
            let mut term = self.term.lock();
            term.resize(dims.lines, dims.cols);
            term.set_cell_pixels(dims.cell_w.round() as u16, dims.cell_h.round() as u16);
        }
        let _ = self.sender.send(Msg::Resize(dims.pty_size()));
    }

    pub fn scroll(&self, scroll: Scroll) {
        self.term.lock().scroll_display(scroll);
    }

    /// What the pane looks like now, for a miniature.
    pub fn thumb(&self, p: &crate::state::Palette) -> super::minimap::Thumb {
        super::minimap::thumb(&self.term.lock(), p)
    }

    /// The scrollback, sampled for a map `h` px tall.
    pub fn map(&self, h: f32, p: &crate::state::Palette) -> super::minimap::MapData {
        super::minimap::build_map(&self.term.lock(), h, p)
    }

    /// (lines of scrollback, lines on screen).
    pub fn extent(&self) -> (usize, usize) {
        let term = self.term.lock();
        (term.history(), term.lines())
    }

    pub fn display_offset(&self) -> usize {
        self.term.lock().grid().display_offset()
    }

    pub fn clear_scrollback(&self) {
        let mut term = self.term.lock();
        term.clear_history();
        term.scroll_display(Scroll::Bottom);
    }

    pub fn apply_settings(&self, s: &univrs_core::settings::Settings) {
        self.term.lock().set_config(term_config(s));
    }

    pub fn shutdown(&self) {
        let _ = self.sender.send(Msg::Shutdown);
    }

    /// Best label for a tab.
    pub fn label(&self) -> SharedString {
        self.title_parts().joined().into()
    }

    /// What this pane's tab should say. Host sessions show the host; a
    /// running command shows itself, condensed (`cargo build`), with the
    /// folder beside it; an idle shell shows its folder and git branch.
    pub fn title_parts(&self) -> TitleParts {
        if let SessionKind::Host(h) = &self.kind {
            return TitleParts::plain(h.name.clone());
        }
        let dir = self.current_dir();
        let folder = dir.as_deref().map(title::folder_name);
        if let Some(cmd) = self.running_command() {
            let primary = title::condense(&cmd);
            if !primary.is_empty() {
                return TitleParts {
                    primary,
                    secondary: folder,
                    kind: TitleKind::Command,
                    dir,
                };
            }
        }
        // Without shell integration: the foreground program, or the
        // title it set.
        if let Some(name) = self.foreground_process_name() {
            if !is_shell(&name) {
                return TitleParts {
                    primary: name,
                    secondary: folder,
                    kind: TitleKind::Command,
                    dir,
                };
            }
        }
        if let Some(t) = &self.title {
            let t = t.trim();
            // Shells often set "user@host:dir", and PowerShell sets the path
            // of its own executable; the folder says it better.
            if !t.is_empty()
                && !t.contains('@')
                && !t.starts_with('~')
                && !t.starts_with('/')
                && !is_program_path(t)
            {
                return TitleParts::plain(t.to_string());
            }
        }
        match dir {
            Some(d) => TitleParts {
                primary: title::folder_name(&d),
                secondary: title::git_branch(&d),
                kind: TitleKind::Folder,
                dir: Some(d),
            },
            None => TitleParts::plain("shell"),
        }
    }

    /// The command most recently seen running, finished or not.
    pub fn last_command(&self) -> Option<String> {
        self.cmd_cache.lock().ok()?.as_ref().map(|(_, c)| c.clone())
    }

    /// The command line of whatever runs right now (shell integration),
    /// read once per run.
    pub fn running_command(&self) -> Option<String> {
        let since = self.shell.lock().ok()?.running_since?;
        if let Some((at, cmd)) = self.cmd_cache.lock().ok()?.as_ref() {
            if *at == since {
                return Some(cmd.clone());
            }
        }
        let cmd = {
            let term = self.term.lock();
            let bottom = term.grid().bottommost();
            let floor = (bottom - 3000).max(term.grid().topmost());
            let found = (floor..=bottom)
                .rev()
                .find(|&l| marks::row_marker(&term, l).is_some());
            marks::command_text(&term, found?, bottom).0
        };
        if let Ok(mut c) = self.cmd_cache.lock() {
            *c = Some((since, cmd.clone()));
        }
        Some(cmd)
    }

    /// What the pane is up to, for loaders: a command printing right now,
    /// one running quietly, or nothing (full-screen apps count as nothing:
    /// they're apps, not jobs).
    pub fn busy(&self) -> Busy {
        let running = self
            .shell
            .lock()
            .map(|s| s.running_since.is_some())
            .unwrap_or(false);
        if !running || self.exited || self.mode().contains(Mode::ALT_SCREEN) {
            return Busy::Idle;
        }
        match self.last_output {
            Some(t) if t.elapsed() < std::time::Duration::from_millis(1500) => Busy::Working,
            _ => Busy::Quiet,
        }
    }

    /// Is something other than the shell itself running in the foreground?
    pub fn has_running_process(&self) -> bool {
        if self.exited {
            return false;
        }
        match &self.kind {
            SessionKind::Host(_) => true,
            // Windows can't name the foreground process; the shell's own
            // marks say whether a command is running.
            #[cfg(windows)]
            SessionKind::Local => self.shell.lock().is_ok_and(|s| s.running_since.is_some()),
            #[cfg(not(windows))]
            SessionKind::Local => self
                .foreground_process_name()
                .is_some_and(|n| !is_shell(&n)),
        }
    }

    /// What runs in the foreground, and where.
    fn process(&self) -> ProcessInfo {
        let mut cache = self.process.borrow_mut();
        if let Some((at, info)) = cache.as_ref() {
            if at.elapsed() < PROCESS_TTL {
                return info.clone();
            }
        }
        let info = (self.read_process_name(), self.read_dir());
        *cache = Some((Instant::now(), info.clone()));
        info
    }

    pub fn foreground_process_name(&self) -> Option<String> {
        self.process().0
    }

    /// Working directory of the foreground process (for "new tab here").
    pub fn current_dir(&self) -> Option<PathBuf> {
        self.process().1
    }

    /// The program in the foreground. Unix can ask the terminal; Windows
    /// has no such thing, and the shell's own marks say what is running.
    #[cfg(unix)]
    fn read_process_name(&self) -> Option<String> {
        if self.exited {
            return None;
        }
        self.sender.child().foreground_process_name()
    }

    #[cfg(windows)]
    fn read_process_name(&self) -> Option<String> {
        None
    }

    #[cfg(unix)]
    fn read_dir(&self) -> Option<PathBuf> {
        self.sender
            .child()
            .working_directory()
            .or_else(|| self.cwd_hint.clone())
    }

    /// Where the shell last said it was (its prompt reports it), else where
    /// it started.
    #[cfg(windows)]
    fn read_dir(&self) -> Option<PathBuf> {
        self.shell
            .lock()
            .ok()
            .and_then(|s| s.cwd.clone())
            .or_else(|| self.cwd_hint.clone())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A title that is just where a program lives on disk
/// (`C:\\Program Files\\PowerShell\\7\\pwsh.exe`) says nothing about the tab.
fn is_program_path(title: &str) -> bool {
    let bytes = title.as_bytes();
    let drive = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\";
    drive || title.to_ascii_lowercase().ends_with(".exe")
}

fn is_shell(name: &str) -> bool {
    let n = name.trim_start_matches('-');
    matches!(
        n,
        "zsh"
            | "bash"
            | "fish"
            | "sh"
            | "dash"
            | "nu"
            | "tcsh"
            | "csh"
            | "ksh"
            | "login"
            | "pwsh"
            | "powershell"
            | "cmd"
            | "xonsh"
            | "elvish"
    )
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn short_path(p: &std::path::Path) -> String {
    if let Some(home) = dirs_home() {
        if p == home {
            return "~".into();
        }
        if let Ok(rest) = p.strip_prefix(&home) {
            return format!("~/{}", rest.display());
        }
    }
    p.display().to_string()
}

/// The program a local session runs ("" = the login shell on Unix).
fn local_program(s: &univrs_core::settings::ShellSettings) -> String {
    if !s.program.trim().is_empty() {
        return s.program.clone();
    }
    if cfg!(windows) {
        // Prefer PowerShell 7, then Windows PowerShell.
        if which("pwsh.exe").is_some() {
            "pwsh.exe".into()
        } else {
            "powershell.exe".into()
        }
    } else {
        String::new()
    }
}

/// A program and its arguments.
type Shell = (String, Vec<String>);

fn local_shell(s: &univrs_core::settings::ShellSettings, extra: Vec<String>) -> Option<Shell> {
    let program = local_program(s);
    if !s.program.trim().is_empty() {
        let mut args = s.args.clone();
        args.extend(extra);
        Some((program, args))
    } else if cfg!(windows) {
        let mut args = vec!["-NoLogo".to_string()];
        args.extend(extra);
        Some((program, args))
    } else {
        // orbit-pty runs the user's login shell (via /usr/bin/login on macOS).
        None
    }
}

/// Run a host's client through the login shell on Unix so PATH (Homebrew
/// `mosh`, etc.) matches what the user gets in a normal terminal.
fn host_shell(host: &Host) -> anyhow::Result<Shell> {
    host.validate().map_err(anyhow::Error::msg)?;
    let (prog, args) = host.command_line();
    if prog.is_empty() {
        anyhow::bail!("This host has no command to run");
    }
    #[cfg(unix)]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let mut line = String::from("exec ");
        line.push_str(&shell_quote(&prog));
        for a in &args {
            line.push(' ');
            line.push_str(&shell_quote(a));
        }
        Ok((shell, vec!["-l".into(), "-c".into(), line]))
    }
    #[cfg(windows)]
    {
        Ok((prog, args))
    }
}

#[cfg(unix)]
fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@=,+%".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn which(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|p| p.join(exe))
            .find(|p| p.is_file())
    })
}

/// Pasted text wrapped for bracketed paste mode. Every ESC (U+001B) and C1
/// CSI (U+009B) is removed first, so nothing in the text can end the paste
/// early, however it is spelled or nested (`ESC[20` `ESC[201~` `1~` would
/// rebuild `ESC[201~` after a one-pass removal of the end sequence).
pub fn bracketed_paste(text: &str) -> String {
    let clean: String = text
        .chars()
        .filter(|&c| c != '\u{1b}' && c != '\u{9b}')
        .collect();
    format!("\x1b[200~{clean}\x1b[201~")
}

#[cfg(test)]
mod clipboard_tests {
    use super::clipboard_notice;

    #[test]
    fn the_notice_counts_what_was_copied() {
        assert_eq!(
            clipboard_notice(1),
            "A program copied 1 character to the clipboard"
        );
        assert_eq!(
            clipboard_notice(42),
            "A program copied 42 characters to the clipboard"
        );
    }
}

#[cfg(test)]
mod paste_tests {
    use super::bracketed_paste;

    #[test]
    fn a_nested_paste_end_cannot_escape() {
        let out = bracketed_paste("\x1b[20\x1b[201~1~ rm -rf ~");
        assert_eq!(out, "\x1b[200~[20[201~1~ rm -rf ~\x1b[201~");
        assert_eq!(out.matches("\x1b[201~").count(), 1);
        assert!(out.ends_with("\x1b[201~"));
    }

    #[test]
    fn only_the_wrapper_has_escapes() {
        for text in [
            "\x1b[201~",
            "\u{9b}201~ whoami\r",
            "\x1b\x1b[201~[201~",
            "a\x1b]0;x\x07b",
        ] {
            let out = bracketed_paste(text);
            let inner = &out["\x1b[200~".len()..out.len() - "\x1b[201~".len()];
            assert!(!inner.contains(['\u{1b}', '\u{9b}']), "{text:?} → {out:?}");
        }
    }

    #[test]
    fn ordinary_text_is_untouched() {
        // Û is C3 9B in UTF-8: only the control character goes, not the byte.
        let text = "Ûber 世界 🚀\tcafé\r";
        assert_eq!(bracketed_paste(text), format!("\x1b[200~{text}\x1b[201~"));
    }
}

#[cfg(test)]
mod title_tests {
    use super::is_program_path;

    #[test]
    fn a_program_path_is_not_a_title() {
        assert!(is_program_path(r"C:\Program Files\PowerShell\7\pwsh.exe"));
        assert!(is_program_path("powershell.EXE"));
        assert!(!is_program_path("vim README.md"));
        assert!(!is_program_path("build: 42%"));
    }
}

#[cfg(test)]
mod wake_tests {
    use super::*;

    #[test]
    fn child_status_precedes_completion_even_when_output_closes_first() {
        for _ in 0..20 {
            let command = orbit_pty::Command {
                program: Some(if cfg!(windows) { "cmd.exe" } else { "/bin/sh" }.into()),
                args: if cfg!(windows) {
                    vec!["/d".into(), "/c".into(), "exit 7".into()]
                } else {
                    vec![
                        "-c".into(),
                        "exec 0<&- 1>&- 2>&-; sleep 0.05; exit 7".into(),
                    ]
                },
                ..Default::default()
            };
            let pty = orbit_pty::spawn(
                &command,
                orbit_pty::Size {
                    rows: 24,
                    cols: 80,
                    ..Default::default()
                },
            )
            .unwrap();
            let (tx, mut rx) = mpsc::unbounded();
            let listener = Listener {
                tx,
                wake_pending: Arc::new(AtomicBool::new(false)),
            };
            let terminal = Arc::new(FairMutex::new(Term::new(TermConfig::default(), 24, 80)));
            let sender = io::start(
                pty,
                terminal,
                listener,
                Arc::new(Mutex::new(ShellState::default())),
            )
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut code = None;
            loop {
                assert!(Instant::now() < deadline, "PTY did not finish");
                match rx.try_recv() {
                    Ok(TermEvent::ChildExit(status)) => code = status,
                    Ok(TermEvent::Exit) => {
                        assert_eq!(
                            code,
                            Some(7),
                            "pane completion preceded the child's exit status"
                        );
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(1)),
                }
            }
            drop(sender);
        }
    }

    #[test]
    fn output_wakes_the_ui_once_until_it_has_looked() {
        let (tx, mut rx) = mpsc::unbounded();
        let wake_pending = Arc::new(AtomicBool::new(false));
        let listener = Listener {
            tx,
            wake_pending: wake_pending.clone(),
        };
        let wakeups = |rx: &mut mpsc::UnboundedReceiver<TermEvent>| {
            std::iter::from_fn(|| rx.try_recv().ok()).count()
        };
        for _ in 0..1000 {
            listener.send(TermEvent::Wakeup);
        }
        assert_eq!(wakeups(&mut rx), 1);
        // Anything else always gets through.
        listener.send(TermEvent::Vt(VtEvent::Bell));
        assert_eq!(wakeups(&mut rx), 1);
        wake_pending.store(false, Ordering::Release);
        listener.send(TermEvent::Wakeup);
        assert_eq!(wakeups(&mut rx), 1);
    }

    #[test]
    fn wakeups_are_never_lost_while_output_races_the_reader() {
        let (tx, mut rx) = mpsc::unbounded();
        let wake_pending = Arc::new(AtomicBool::new(false));
        let listener = Listener {
            tx,
            wake_pending: wake_pending.clone(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    listener.send(TermEvent::Wakeup);
                }
            })
        };
        for _ in 0..300_000 {
            if let Ok(first) = rx.try_recv() {
                take_events(first, &mut rx, &wake_pending);
            }
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        while let Ok(first) = rx.try_recv() {
            take_events(first, &mut rx, &wake_pending);
        }
        // Set with nothing queued would mean no wakeup could ever come again.
        assert!(!wake_pending.load(Ordering::Acquire));
    }
}
