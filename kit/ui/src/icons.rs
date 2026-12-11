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
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Menu,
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
    Region,
    ScanText,
    Scroll,
    Redact,
    Record,
    Gif,
    Steps,
    Sliders,
    Pointer,
    ArrowTool,
    Text,
    Callout,
    Square,
    Circle,
    Line,
    StepNumber,
    Highlighter,
    Blur,
    Magnify,
    Spotlight,
    Crop,
    Scissors,
    Pen,
    Bucket,
    Eyedropper,
    Undo,
    Redo,
    Share,
    Image,
    Rotate,
    Minus,
    Video,
    Mic,
    Speaker,
    Webcam,
    Pause,
    Tag,
    Grid,
    Rewind,
    Forward,
    Lasso,
    Panorama,
    Cursor,
    Layers,
    Draw,
    /// An app's own icon, by name: the app's assets hold `icons/<name>.svg`.
    Own(&'static str),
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
            Icon::ChevronLeft => "chevron-left",
            Icon::ChevronRight => "chevron-right",
            Icon::ChevronDown => "chevron-down",
            Icon::Menu => "menu",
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
            Icon::Region => "region",
            Icon::ScanText => "scan-text",
            Icon::Scroll => "scroll",
            Icon::Redact => "redact",
            Icon::Record => "record",
            Icon::Gif => "gif",
            Icon::Steps => "steps",
            Icon::Sliders => "sliders",
            Icon::Pointer => "pointer",
            Icon::ArrowTool => "arrow-tool",
            Icon::Text => "text",
            Icon::Callout => "callout",
            Icon::Square => "square",
            Icon::Circle => "circle",
            Icon::Line => "line",
            Icon::StepNumber => "step-number",
            Icon::Highlighter => "highlighter",
            Icon::Blur => "blur",
            Icon::Magnify => "magnify",
            Icon::Spotlight => "spotlight",
            Icon::Crop => "crop",
            Icon::Scissors => "scissors",
            Icon::Pen => "pen",
            Icon::Bucket => "bucket",
            Icon::Eyedropper => "eyedropper",
            Icon::Undo => "undo",
            Icon::Redo => "redo",
            Icon::Share => "share",
            Icon::Image => "image",
            Icon::Rotate => "rotate",
            Icon::Minus => "minus",
            Icon::Video => "video",
            Icon::Mic => "mic",
            Icon::Speaker => "speaker",
            Icon::Webcam => "webcam",
            Icon::Pause => "pause",
            Icon::Tag => "tag",
            Icon::Grid => "grid",
            Icon::Rewind => "rewind",
            Icon::Forward => "forward",
            Icon::Lasso => "lasso",
            Icon::Panorama => "panorama",
            Icon::Cursor => "cursor",
            Icon::Layers => "layers",
            Icon::Draw => "draw",
            Icon::Own(name) => name,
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
            // Never asked for: `ALL` holds the kit's icons only.
            Icon::Own(_) => "",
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
            Icon::ChevronLeft => icon_svg!(r#"<path d="m15 5-7 7 7 7" stroke-width="2.25"/>"#),
            Icon::ChevronRight => ph!("chevron-right"),
            Icon::ChevronDown => ph!("chevron-down"),
            Icon::Menu => icon_svg!(r#"<path d="M4 7h16M4 12h16M4 17h16" stroke-width="2"/>"#),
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
            Icon::Region => icon_svg!(r#"<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/>"#),
            Icon::ScanText => {
                icon_svg!(r#"<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M8.5 9h7M12 9v7"/>"#)
            }
            Icon::Scroll => icon_svg!(
                r#"<rect x="7" y="3.5" width="10" height="17" rx="2"/><path d="M12 8v7.5M9.5 13l2.5 2.5 2.5-2.5"/>"#
            ),
            Icon::Redact => icon_svg!(
                r#"<path d="M4 7h7M4 17h5"/><rect x="13" y="5" width="7" height="4" rx="1" fill="black"/><rect x="11" y="15" width="9" height="4" rx="1" fill="black"/><path d="M4 12h16"/>"#
            ),
            Icon::Record => icon_svg!(
                r#"<circle cx="12" cy="12" r="7.5"/><circle cx="12" cy="12" r="3.5" fill="black" stroke="none"/>"#
            ),
            Icon::Gif => icon_svg!(
                r#"<rect x="3" y="5.5" width="18" height="13" rx="2"/><path d="M9 10H7.5a1.5 1.5 0 0 0-1.5 1.5v1A1.5 1.5 0 0 0 7.5 14H9v-2M12 10v4M15 14v-4h3M15 12h2.2"/>"#
            ),
            Icon::Steps => icon_svg!(
                r#"<path d="M10 6h10M10 12h10M10 18h10M4.5 5l1-.5V8M4 11.5a1 1 0 0 1 2 .3L4 14h2M4 17h2l-1 1.2a.9.9 0 1 1-1 1.3"/>"#
            ),
            Icon::Sliders => icon_svg!(
                r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#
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
            Icon::Pointer => icon_svg!(
                r#"<path d="M5.5 3.5 18 10.2l-5.6 1.6L10 17.5z"/><path d="m12.4 11.8 5.1 5.1"/>"#
            ),
            Icon::ArrowTool => icon_svg!(r#"<path d="M5 19 18.5 5.5M10 5h9v9"/>"#),
            Icon::Text => icon_svg!(r#"<path d="M5 6.5V4.5h14v2M12 4.5v15M9 19.5h6"/>"#),
            Icon::Callout => icon_svg!(r#"<path d="M4 5h16v10.5h-8.5L7 19.5v-4H4z"/>"#),
            Icon::Square => icon_svg!(r#"<rect x="4.5" y="4.5" width="15" height="15" rx="1.5"/>"#),
            Icon::Circle => icon_svg!(r#"<circle cx="12" cy="12" r="8"/>"#),
            Icon::Line => icon_svg!(r#"<path d="M5 19 19 5"/>"#),
            Icon::StepNumber => {
                icon_svg!(r#"<circle cx="12" cy="12" r="8.5"/><path d="M10.4 9.6 12.6 8v8"/>"#)
            }
            Icon::Highlighter => {
                icon_svg!(r#"<path d="m15 4.5 4.5 4.5-8.5 8.5H6.5V13z"/><path d="M4 20.5h16"/>"#)
            }
            Icon::Blur => icon_svg!(
                r#"<path d="M4 4h4v4H4zM12 4h4v4h-4zM8 8h4v4H8zM16 8h4v4h-4zM4 12h4v4H4zM12 12h4v4h-4zM8 16h4v4H8zM16 16h4v4h-4z" fill="black" stroke="none"/>"#
            ),
            Icon::Magnify => icon_svg!(
                r#"<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5M10.5 8v5M8 10.5h5"/>"#
            ),
            Icon::Spotlight => icon_svg!(
                r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4"/>"#
            ),
            Icon::Crop => icon_svg!(r#"<path d="M7 3v14h14M3 7h14v14"/>"#),
            Icon::Scissors => icon_svg!(
                r#"<circle cx="6" cy="7" r="2.5"/><circle cx="6" cy="17" r="2.5"/><path d="M8.2 8.3 20 17M8.2 15.7 20 7"/>"#
            ),
            Icon::Pen => icon_svg!(r#"<path d="m16.5 4.5 3 3L8 19l-4 1 1-4z"/>"#),
            Icon::Bucket => icon_svg!(
                r#"<path d="m5 11 6-6 7 7-6 6a1.5 1.5 0 0 1-2 0l-5-5a1.5 1.5 0 0 1 0-2z"/><path d="M4.5 11.5h13M20 15.5s1.5 1.8 1.5 2.8a1.5 1.5 0 0 1-3 0c0-1 1.5-2.8 1.5-2.8z"/>"#
            ),
            Icon::Eyedropper => icon_svg!(
                r#"<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L17 9l-2-2zM15 8l-8.5 8.5L5 20l3.5-1.5L17 10"/>"#
            ),
            Icon::Undo => {
                icon_svg!(r#"<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>"#)
            }
            Icon::Redo => icon_svg!(
                r#"<path d="m15 14 5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/>"#
            ),
            Icon::Share => icon_svg!(
                r#"<path d="M12 14.5V3.5M8 7.5l4-4 4 4"/><path d="M8.5 10.5H6a1.5 1.5 0 0 0-1.5 1.5v6.5A1.5 1.5 0 0 0 6 20h12a1.5 1.5 0 0 0 1.5-1.5V12a1.5 1.5 0 0 0-1.5-1.5h-2.5"/>"#
            ),
            Icon::Image => icon_svg!(
                r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m4 17 5-4.5 4 3.5 2.5-2 4.5 4"/>"#
            ),
            Icon::Rotate => icon_svg!(r#"<path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4.5h-4.5"/>"#),
            Icon::Minus => icon_svg!(r#"<path d="M5 12h14"/>"#),
            Icon::Video => icon_svg!(
                r#"<rect x="3" y="6" width="13" height="12" rx="2"/><path d="m16 10.5 5-3v9l-5-3"/>"#
            ),
            Icon::Mic => icon_svg!(
                r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>"#
            ),
            Icon::Speaker => icon_svg!(
                r#"<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>"#
            ),
            Icon::Webcam => icon_svg!(
                r#"<circle cx="12" cy="10" r="6.5"/><circle cx="12" cy="10" r="2.2"/><path d="M8 20.5h8M12 16.5v4"/>"#
            ),
            Icon::Pause => icon_svg!(r#"<path d="M8.5 5v14M15.5 5v14"/>"#),
            Icon::Tag => icon_svg!(
                r#"<path d="M3.5 12.5V4h8.5l8.5 8.5-8.5 8.5z"/><circle cx="8" cy="8.5" r="1.3"/>"#
            ),
            Icon::Grid => icon_svg!(
                r#"<rect x="4" y="4" width="6.5" height="6.5" rx="1"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1"/>"#
            ),
            Icon::Rewind => icon_svg!(r#"<path d="M11 6 4.5 12l6.5 6zM19.5 6 13 12l6.5 6z"/>"#),
            Icon::Forward => icon_svg!(r#"<path d="m13 6 6.5 6-6.5 6zM4.5 6 11 12l-6.5 6z"/>"#),
            Icon::Lasso => icon_svg!(
                r#"<path d="M12 4c4.7 0 8 2.6 8 6s-3.3 6-8 6-8-2.7-8-6 3.3-6 8-6z"/><path d="M8 15c-1.5 1.5-1 4 1.5 4.5"/>"#
            ),
            Icon::Panorama => icon_svg!(r#"<path d="M3 6.5c6 2 12 2 18 0v11c-6-2-12-2-18 0z"/>"#),
            Icon::Cursor => icon_svg!(r#"<path d="M6 3.5v14l3.8-3.6 2.4 5.6 2.2-1-2.4-5.4H17z"/>"#),
            Icon::Layers => icon_svg!(
                r#"<path d="m12 4 8.5 4.5L12 13 3.5 8.5z"/><path d="m3.5 12.5 8.5 4.5 8.5-4.5M3.5 16.5 12 21l8.5-4.5"/>"#
            ),
            Icon::Draw => {
                icon_svg!(r#"<path d="M4 17c3-6 5-9 7-9s1 5 3 5 3-3 5-5"/><path d="M4 20.5h16"/>"#)
            }
            Icon::Herd => icon_svg!(
                r#"<rect x="3" y="3" width="18" height="18" rx="5"/><path d="M9 7v10M9 12.5c0-1.7 1.3-3 3-3s3 1.3 3 3V17"/>"#
            ),
        }
    }
}

const ALL: [Icon; 117] = [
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
    Icon::ChevronLeft,
    Icon::ChevronRight,
    Icon::ChevronDown,
    Icon::Menu,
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
    Icon::Region,
    Icon::ScanText,
    Icon::Scroll,
    Icon::Redact,
    Icon::Record,
    Icon::Gif,
    Icon::Steps,
    Icon::Sliders,
    Icon::Pointer,
    Icon::ArrowTool,
    Icon::Text,
    Icon::Callout,
    Icon::Square,
    Icon::Circle,
    Icon::Line,
    Icon::StepNumber,
    Icon::Highlighter,
    Icon::Blur,
    Icon::Magnify,
    Icon::Spotlight,
    Icon::Crop,
    Icon::Scissors,
    Icon::Pen,
    Icon::Bucket,
    Icon::Eyedropper,
    Icon::Undo,
    Icon::Redo,
    Icon::Share,
    Icon::Image,
    Icon::Rotate,
    Icon::Minus,
    Icon::Video,
    Icon::Mic,
    Icon::Speaker,
    Icon::Webcam,
    Icon::Pause,
    Icon::Tag,
    Icon::Grid,
    Icon::Rewind,
    Icon::Forward,
    Icon::Lasso,
    Icon::Panorama,
    Icon::Cursor,
    Icon::Layers,
    Icon::Draw,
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
