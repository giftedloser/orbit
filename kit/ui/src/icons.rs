//! A small, consistent stroke icon set (24px grid, 1.75 stroke), embedded.
//! Sizes follow the design contract: 12 (dense rows), 14 (toolbars), 18
//! (palette search only).

use gpui::{prelude::*, px, svg, Hsla, IntoElement, Svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Terminal,
    Plus,
    Close,
    SplitRight,
    SplitDown,
    Search,
    Settings,
    Scripts,
    Server,
    Command,
    Sidebar,
    Broadcast,
    Play,
    Edit,
    Trash,
    ChevronRight,
    ChevronDown,
    Folder,
    Lock,
    Maximize,
    WinMinimize,
    WinMaximize,
    WinRestore,
    WinClose,
    Check,
    ArrowUp,
    ArrowDown,
    Palette,
    Plug,
    Copy,
    Zoom,
    Keyboard,
    Warning,
    Dot,
    Mark,
    Herd,
    /// The Orbit cursor: a block with the orbit cut through it, the orbit
    /// alone (its blink), and its outline (unfocused).
    CursorOn,
    CursorOff,
    CursorUnfocused,
    Stop,
    Download,
    Refresh,
    Branch,
    PullRequest,
    Commit,
    External,
    Package,
    Pulse,
    Database,
    Code,
    FileText,
    FileCode,
    Eye,
    Columns,
    Outline,
    Pin,
    Clock,
    Save,
    Moon,
    FolderOpen,
    Note,
    Link,
    Printer,
    Hash,
    Wrap,
    Map,
    Star,
    Desktop,
    AppWindow,
    Key,
}

macro_rules! icon_svg {
    ($body:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
            $body,
            "</svg>"
        )
    };
}

impl Icon {
    pub fn name(self) -> &'static str {
        match self {
            Icon::Terminal => "terminal",
            Icon::Plus => "plus",
            Icon::Close => "close",
            Icon::SplitRight => "split-right",
            Icon::SplitDown => "split-down",
            Icon::Search => "search",
            Icon::Settings => "settings",
            Icon::Scripts => "scripts",
            Icon::Server => "server",
            Icon::Command => "command",
            Icon::Sidebar => "sidebar",
            Icon::Broadcast => "broadcast",
            Icon::Play => "play",
            Icon::Edit => "edit",
            Icon::Trash => "trash",
            Icon::ChevronRight => "chevron-right",
            Icon::ChevronDown => "chevron-down",
            Icon::Folder => "folder",
            Icon::Lock => "lock",
            Icon::Maximize => "maximize",
            Icon::WinMinimize => "win-minimize",
            Icon::WinMaximize => "win-maximize",
            Icon::WinRestore => "win-restore",
            Icon::WinClose => "win-close",
            Icon::Check => "check",
            Icon::ArrowUp => "arrow-up",
            Icon::ArrowDown => "arrow-down",
            Icon::Palette => "palette",
            Icon::Plug => "plug",
            Icon::Copy => "copy",
            Icon::Zoom => "zoom",
            Icon::Keyboard => "keyboard",
            Icon::Warning => "warning",
            Icon::Dot => "dot",
            Icon::Mark => "mark",
            Icon::Herd => "herd",
            Icon::CursorOn => "cursor-on",
            Icon::CursorOff => "cursor-off",
            Icon::CursorUnfocused => "cursor-unfocused",
            Icon::Stop => "stop",
            Icon::Download => "download",
            Icon::Refresh => "refresh",
            Icon::Branch => "branch",
            Icon::PullRequest => "pull-request",
            Icon::Commit => "commit",
            Icon::External => "external",
            Icon::Package => "package",
            Icon::Pulse => "pulse",
            Icon::Database => "database",
            Icon::Code => "code",
            Icon::FileText => "file-text",
            Icon::FileCode => "file-code",
            Icon::Eye => "eye",
            Icon::Columns => "columns",
            Icon::Outline => "outline",
            Icon::Pin => "pin",
            Icon::Clock => "clock",
            Icon::Save => "save",
            Icon::Moon => "moon",
            Icon::FolderOpen => "folder-open",
            Icon::Note => "note",
            Icon::Link => "link",
            Icon::Printer => "printer",
            Icon::Hash => "hash",
            Icon::Wrap => "wrap",
            Icon::Map => "map",
            Icon::Star => "star",
            Icon::Desktop => "desktop",
            Icon::AppWindow => "app-window",
            Icon::Key => "key",
        }
    }

    pub fn path(self) -> String {
        format!("icons/{}.svg", self.name())
    }

    fn svg(self) -> &'static str {
        // Phosphor (bold), MIT: assets/icons/LICENSE-phosphor. Our own marks
        // and the Windows caption glyphs stay custom.
        macro_rules! ph {
            ($f:literal) => {
                include_str!(concat!("../../assets/icons/", $f, ".svg"))
            };
        }
        match self {
            Icon::Terminal => ph!("terminal"),
            Icon::Plus => ph!("plus"),
            Icon::Close => ph!("close"),
            Icon::SplitRight => ph!("split-right"),
            Icon::SplitDown => ph!("split-down"),
            Icon::Search => ph!("search"),
            Icon::Settings => ph!("settings"),
            Icon::Scripts => ph!("scripts"),
            Icon::Server => ph!("server"),
            Icon::Command => ph!("command"),
            Icon::Sidebar => ph!("sidebar"),
            Icon::Broadcast => ph!("broadcast"),
            Icon::Play => ph!("play"),
            Icon::Edit => ph!("edit"),
            Icon::Trash => ph!("trash"),
            Icon::ChevronRight => ph!("chevron-right"),
            Icon::ChevronDown => ph!("chevron-down"),
            Icon::Folder => ph!("folder"),
            Icon::Lock => ph!("lock"),
            Icon::Maximize => ph!("maximize"),
            Icon::Check => ph!("check"),
            Icon::ArrowUp => ph!("arrow-up"),
            Icon::ArrowDown => ph!("arrow-down"),
            Icon::Palette => ph!("palette"),
            Icon::Plug => ph!("plug"),
            Icon::Copy => ph!("copy"),
            Icon::Zoom => ph!("zoom"),
            Icon::Keyboard => ph!("keyboard"),
            Icon::Warning => ph!("warning"),
            Icon::Stop => ph!("stop"),
            Icon::Download => ph!("download"),
            Icon::Refresh => ph!("refresh"),
            Icon::Branch => ph!("branch"),
            Icon::PullRequest => ph!("pull-request"),
            Icon::Commit => ph!("commit"),
            Icon::External => ph!("external"),
            Icon::Package => ph!("package"),
            Icon::Pulse => ph!("pulse"),
            Icon::Database => ph!("database"),
            Icon::Code => ph!("code"),
            Icon::FileText => icon_svg!(
                r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M9 13h6M9 17h4"/>"#
            ),
            Icon::FileCode => icon_svg!(
                r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M10 12.5l-2 2 2 2M14 12.5l2 2-2 2"/>"#
            ),
            Icon::Eye => icon_svg!(
                r#"<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>"#
            ),
            Icon::Columns => icon_svg!(
                r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M12 4.5v15"/>"#
            ),
            Icon::Outline => icon_svg!(
                r#"<path d="M4 6h11M7 12h10M7 18h7"/><circle cx="4" cy="12" r=".6"/><circle cx="4" cy="18" r=".6"/>"#
            ),
            Icon::Pin => icon_svg!(
                r#"<path d="M9 4h6l-1 5 3.5 3.5v1.5h-11v-1.5L10 9z"/><path d="M12 14v6"/>"#
            ),
            Icon::Clock => {
                icon_svg!(r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>"#)
            }
            Icon::Save => icon_svg!(
                r#"<path d="M5 4h11l3 3v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>"#
            ),
            Icon::Moon => icon_svg!(
                r#"<path d="M19.5 14.6A8 8 0 1 1 9.4 4.5a6.4 6.4 0 0 0 10.1 10.1z" fill="black" stroke="none"/><circle cx="18.2" cy="5.8" r="1.3" fill="black" stroke="none"/>"#
            ),
            Icon::FolderOpen => icon_svg!(
                r#"<path d="M3.5 18.5V6a1.5 1.5 0 0 1 1.5-1.5h4l2 2h6.5A1.5 1.5 0 0 1 19 8v2"/><path d="M3.5 18.5 6 11h15.5l-2.5 7.5z"/>"#
            ),
            Icon::Note => icon_svg!(
                r#"<path d="M5 4h14v11l-5 5H5z"/><path d="M14 20v-5h5M8.5 9h7M8.5 12.5h4"/>"#
            ),
            Icon::Link => icon_svg!(
                r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#
            ),
            Icon::Printer => icon_svg!(
                r#"<path d="M7 9V4h10v5"/><rect x="4" y="9" width="16" height="7" rx="1.5"/><path d="M7 14h10v6H7z"/>"#
            ),
            Icon::Hash => icon_svg!(r#"<path d="M5 9h15M4 15h15M10 4 8 20M16 4l-2 16"/>"#),
            Icon::Wrap => icon_svg!(
                r#"<path d="M4 6h16M4 12h13a3 3 0 0 1 0 6h-4M4 18h5"/><path d="m14.5 16 -2 2 2 2"/>"#
            ),
            Icon::Map => icon_svg!(
                r#"<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M8 8h8M8 11h5M8 14h7M8 17h4"/>"#
            ),
            // The Reach mark: a four-point star with a halftone tail.
            Icon::Star => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="black"><rect x="2" y="2" width="1.8" height="1.8" opacity=".3"/><rect x="5" y="5" width="2.1" height="2.1" opacity=".55"/><rect x="8.1" y="8.1" width="2.4" height="2.4" opacity=".8"/><path d="M16 7.2 17.5 13 23 14.5 17.5 16 16 21.8 14.5 16 9 14.5 14.5 13Z"/></g></svg>"##
            }
            Icon::Desktop => icon_svg!(
                r#"<rect x="3" y="4.5" width="18" height="12" rx="1.5"/><path d="M9 20h6M12 16.5V20"/>"#
            ),
            Icon::AppWindow => icon_svg!(
                r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M3.5 9h17M6.5 6.8h.01M9 6.8h.01"/>"#
            ),
            Icon::Key => icon_svg!(
                r#"<circle cx="8" cy="15" r="4"/><path d="m11 12 8.5-8.5M16 7l2.5 2.5M14 9l2 2"/>"#
            ),
            Icon::WinMinimize => icon_svg!(r#"<path d="M5 12h14"/>"#),
            Icon::WinMaximize => icon_svg!(r#"<rect x="5" y="5" width="14" height="14" rx="1"/>"#),
            Icon::WinRestore => icon_svg!(
                r#"<rect x="5" y="8" width="11" height="11" rx="1"/><path d="M8 5h10a1 1 0 0 1 1 1v10"/>"#
            ),
            Icon::WinClose => icon_svg!(r#"<path d="M6 6l12 12M18 6L6 18"/>"#),
            Icon::Dot => {
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="5" fill="black"/></svg>"#
            }
            // The Orbit mark: Saturn. A solid planet; the ring passes behind
            // it above and in front of it below, with a gap cut either side.
            Icon::Mark => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><defs><mask id="f"><rect width="24" height="24" fill="white"/><path d="M23 12A11 2.3 0 0 1 1 12" transform="rotate(-20 12 12)" fill="none" stroke="black" stroke-width="3.4"/></mask><mask id="b"><rect width="24" height="24" fill="white"/><circle cx="12" cy="12" r="6.9" fill="black"/></mask></defs><circle cx="12" cy="12" r="6" fill="black" mask="url(#f)"/><g fill="none" stroke="black" stroke-width="1.75" stroke-linecap="round"><path d="M1 12A11 2.3 0 0 1 23 12" transform="rotate(-20 12 12)" mask="url(#b)"/><path d="M23 12A11 2.3 0 0 1 1 12" transform="rotate(-20 12 12)"/></g></svg>"##
            }
            Icon::CursorOn => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20" preserveAspectRatio="none"><path fill="black" fill-rule="evenodd" d="M0 0 L0 12 L10 7 L10 0ZM10 20 L10 10 L0 15 L0 20Z"/></svg>"##
            }
            Icon::CursorOff => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20" preserveAspectRatio="none"><path fill="black" fill-rule="evenodd" d="M0 12 L0 15 L10 10 L10 7Z"/></svg>"##
            }
            Icon::CursorUnfocused => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20" preserveAspectRatio="none"><path fill="black" fill-rule="evenodd" d="M0 15 L0 20 L10 20 L10 10ZM9 19 L1 19 L1 15.62 L9 11.62ZM10 7 L10 0 L0 0 L0 12ZM1 1 L9 1 L9 6.38 L1 10.38Z"/></svg>"##
            }
            Icon::Herd => icon_svg!(
                r#"<rect x="3" y="3" width="18" height="18" rx="5"/><path d="M9 7v10M9 12.5c0-1.7 1.3-3 3-3s3 1.3 3 3V17"/>"#
            ),
        }
    }
}

const ALL: [Icon; 70] = [
    Icon::Terminal,
    Icon::Plus,
    Icon::Close,
    Icon::SplitRight,
    Icon::SplitDown,
    Icon::Search,
    Icon::Settings,
    Icon::Scripts,
    Icon::Server,
    Icon::Command,
    Icon::Sidebar,
    Icon::Broadcast,
    Icon::Play,
    Icon::Edit,
    Icon::Trash,
    Icon::ChevronRight,
    Icon::ChevronDown,
    Icon::Folder,
    Icon::Lock,
    Icon::Maximize,
    Icon::WinMinimize,
    Icon::WinMaximize,
    Icon::WinRestore,
    Icon::WinClose,
    Icon::Check,
    Icon::ArrowUp,
    Icon::ArrowDown,
    Icon::Palette,
    Icon::Plug,
    Icon::Copy,
    Icon::Zoom,
    Icon::Keyboard,
    Icon::Warning,
    Icon::Dot,
    Icon::Mark,
    Icon::Herd,
    Icon::CursorOn,
    Icon::CursorOff,
    Icon::CursorUnfocused,
    Icon::Stop,
    Icon::Download,
    Icon::Refresh,
    Icon::Branch,
    Icon::PullRequest,
    Icon::Commit,
    Icon::External,
    Icon::Package,
    Icon::Pulse,
    Icon::Database,
    Icon::Code,
    Icon::FileText,
    Icon::FileCode,
    Icon::Eye,
    Icon::Columns,
    Icon::Outline,
    Icon::Pin,
    Icon::Clock,
    Icon::Save,
    Icon::Moon,
    Icon::FolderOpen,
    Icon::Note,
    Icon::Link,
    Icon::Printer,
    Icon::Hash,
    Icon::Wrap,
    Icon::Map,
    Icon::Star,
    Icon::Desktop,
    Icon::AppWindow,
    Icon::Key,
];

pub fn svg_for(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    ALL.iter().find(|i| i.name() == name).map(|i| i.svg())
}

pub fn icon(i: Icon, size: f32, color: Hsla) -> Svg {
    svg()
        .path(i.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}

#[allow(dead_code)]
pub fn icon_el(i: Icon, size: f32, color: Hsla) -> impl IntoElement {
    icon(i, size, color)
}
