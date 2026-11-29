//! What the terminal tells its host.
//!
//! The engine never calls out. Things the host must act on (a reply to send
//! to the program, a title, the bell, a finished command) queue up as events
//! and are collected with [`Term::take_events`](crate::Term::take_events)
//! after each batch of input.

use crate::{cell::Rgb, extra::Status};

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// The program set the window title.
    Title(String),
    /// The program gave the title back.
    ResetTitle,
    Bell,
    /// Bytes to send to the program: the answer to a query.
    PtyWrite(String),
    /// OSC 52: put this text on the clipboard.
    ClipboardStore(String),
    /// OSC 52: the program asks for the clipboard. Answer with
    /// [`clipboard_reply`].
    ClipboardLoad {
        clipboard: u8,
        terminator: &'static str,
    },
    /// The program asks what a colour is (OSC 4, 10, 11, 12). `index` is a
    /// palette index, or 256/257/258 for foreground/background/cursor. Only
    /// the host knows the theme; answer with [`color_reply`].
    ColorRequest {
        index: usize,
        prefix: String,
        terminator: &'static str,
    },
    /// The cursor's shape or blinking changed.
    CursorStyleChanged,
    /// A mouse reporting mode changed: the pointer shape may need to.
    MouseModeChanged,
    /// Shell integration (OSC 133, OSC 7, OSC 9;4).
    Shell(ShellEvent),
}

#[derive(Clone, PartialEq, Debug)]
pub enum ShellEvent {
    /// A prompt is being drawn (`133;A`).
    PromptStart,
    /// The prompt is done and the user may type (`133;B`).
    PromptEnd,
    /// A command started running (`133;C`).
    CommandStart,
    /// It finished (`133;D`), with how it went and how long it took.
    CommandEnd { status: Status, ms: u64 },
    /// The shell's working directory (`133;P;cwd=…` or OSC 7).
    Cwd(Option<String>),
    /// A program's own progress report (OSC 9;4). `None` clears it.
    Progress(Option<Progress>),
}

/// OSC 9;4 `state;percent`, per the ConEmu convention.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    Percent(u8),
    Failing(u8),
    Paused(u8),
    Unknown,
}

impl Progress {
    pub fn parse(payload: &str) -> Option<Progress> {
        let mut parts = payload.split(';');
        let state = parts.next()?.trim();
        let pct = parts
            .next()
            .and_then(|p| p.trim().parse::<u32>().ok())
            .unwrap_or(0)
            .min(100) as u8;
        match state {
            "1" => Some(Progress::Percent(pct)),
            "2" => Some(Progress::Failing(pct)),
            "3" => Some(Progress::Unknown),
            "4" => Some(Progress::Paused(pct)),
            _ => None,
        }
    }
}

/// The reply to an [`Event::ColorRequest`].
pub fn color_reply(prefix: &str, color: Rgb, terminator: &str) -> String {
    format!(
        "\x1b]{};rgb:{1:02x}{1:02x}/{2:02x}{2:02x}/{3:02x}{3:02x}{4}",
        prefix, color.r, color.g, color.b, terminator
    )
}

/// The reply to an [`Event::ClipboardLoad`].
pub fn clipboard_reply(clipboard: u8, text: &str, terminator: &str) -> String {
    format!(
        "\x1b]52;{};{}{}",
        clipboard as char,
        crate::base64::encode(text.as_bytes()),
        terminator
    )
}
