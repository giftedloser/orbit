//! Every command in Orbit is an action: bound to keys, listed in the
//! command palette, and overridable from `settings.toml`:
//!
//! ```toml
//! [keybindings]
//! split_right = "cmd-shift-right"
//! command_palette = "cmd-k"
//! ```

use gpui::{actions, App};
use std::collections::BTreeMap;
pub use univrs_ui::actions::*;

actions!(
    orbit,
    [
        // terminal
        ClearScrollback,
        ScrollPageUp,
        PreviousCommand,
        NextCommand,
        CopyCommandOutput,
        ShowHints,
        ShowOverview,
        ToggleFold,
        ToggleAllFolds,
        CopyCommandImage,
        RerunCommand,
        PreviousFailedCommand,
        NextFailedCommand,
        ScrollPageDown,
        ScrollToTop,
        ScrollToBottom,
        Find,
        FindNext,
        FindPrevious,
        // workspace
        NewTab,
        NewTabInHome,
        CloseTab,
        ClosePane,
        NextTab,
        PreviousTab,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectLastTab,
        SplitRight,
        SplitDown,
        FocusLeft,
        FocusRight,
        FocusUp,
        FocusDown,
        FocusNextPane,
        FocusPreviousPane,
        ToggleZoomPane,
        Split,
        StartTour,
        ResizeLeft,
        ResizeRight,
        ResizeUp,
        ResizeDown,
        ToggleBroadcast,
        CommandPalette,
        AppMenu,
        ToggleSidebar,
        ShowScripts,
        ShowHosts,
        NewScript,
        NewHost,
        QuickConnect,
        RenameTab,
        OpenSettings,
        PickTheme,
        IncreaseFontSize,
        DecreaseFontSize,
        ResetFontSize,
        NewWindow,
        CloseWindow,
        ToggleFullScreen,
        Minimize,
        Quit,
        OpenConfigFolder,
        ReloadConfig,
        ExportTheme,
        About,
    ]
);

use univrs_ui::keys::family;
pub use univrs_ui::keys::Binding;

// Keys are expressions, so the family's shared keys (`family::SAVE.win`)
// can stand in for a literal.
macro_rules! b {
    ($name:literal, $action:ident, $mac:expr, $win:expr, $ctx:literal) => {
        ($name, || Box::new($action), $mac, $win, Some($ctx))
    };
    ($name:literal, $action:ident, $mac:expr, $win:expr) => {
        ($name, || Box::new($action), $mac, $win, None)
    };
}

pub fn defaults() -> Vec<Binding> {
    vec![
        b!(
            "copy",
            Copy,
            family::COPY.mac,
            family::COPY.term,
            "Terminal"
        ),
        b!(
            "paste",
            Paste,
            family::PASTE.mac,
            family::PASTE.term,
            "Terminal"
        ),
        b!("select_all", SelectAll, "cmd-a", "ctrl-shift-a", "Terminal"),
        b!(
            "clear_scrollback",
            ClearScrollback,
            "cmd-k",
            "ctrl-shift-k",
            "Terminal"
        ),
        b!(
            "scroll_page_up",
            ScrollPageUp,
            "shift-pageup",
            "shift-pageup",
            "Terminal"
        ),
        b!(
            "scroll_page_down",
            ScrollPageDown,
            "shift-pagedown",
            "shift-pagedown",
            "Terminal"
        ),
        b!(
            "scroll_to_top",
            ScrollToTop,
            "cmd-home",
            "shift-home",
            "Terminal"
        ),
        b!(
            "scroll_to_bottom",
            ScrollToBottom,
            "cmd-end",
            "shift-end",
            "Terminal"
        ),
        b!(
            "previous_command",
            PreviousCommand,
            "cmd-up",
            "ctrl-shift-up",
            "Terminal"
        ),
        b!(
            "next_command",
            NextCommand,
            "cmd-down",
            "ctrl-shift-down",
            "Terminal"
        ),
        b!(
            "copy_command_output",
            CopyCommandOutput,
            "cmd-shift-c",
            "ctrl-shift-y",
            "Terminal"
        ),
        b!("show_hints", ShowHints, "cmd-j", "ctrl-shift-j", "Terminal"),
        b!(
            "rerun_command",
            RerunCommand,
            "cmd-r",
            "ctrl-shift-r",
            "Terminal"
        ),
        b!(
            "show_overview",
            ShowOverview,
            "cmd-shift-\\",
            "ctrl-shift-\\"
        ),
        b!(
            "copy_command_image",
            CopyCommandImage,
            "cmd-alt-c",
            "ctrl-alt-c",
            "Terminal"
        ),
        b!(
            "toggle_fold",
            ToggleFold,
            "cmd-shift-l",
            "ctrl-shift-l",
            "Terminal"
        ),
        b!(
            "toggle_all_folds",
            ToggleAllFolds,
            "cmd-alt-l",
            "ctrl-alt-l",
            "Terminal"
        ),
        b!(
            "previous_failed_command",
            PreviousFailedCommand,
            "cmd-shift-up",
            "ctrl-alt-shift-up",
            "Terminal"
        ),
        b!(
            "next_failed_command",
            NextFailedCommand,
            "cmd-shift-down",
            "ctrl-alt-shift-down",
            "Terminal"
        ),
        b!("find", Find, "cmd-f", "ctrl-shift-f", "Terminal"),
        b!("find_next", FindNext, "cmd-g", "f3"),
        b!("find_previous", FindPrevious, "cmd-shift-g", "shift-f3"),
        b!("new_tab", NewTab, family::NEW_TAB.mac, family::NEW_TAB.term),
        b!("new_tab_in_home", NewTabInHome, "cmd-shift-t", "ctrl-alt-t"),
        // On Windows, Close tab is the family's close, Shift added for the
        // terminal; the pane alone is Ctrl+Alt+W.
        b!("close_pane", ClosePane, "cmd-w", "ctrl-alt-w"),
        b!("close_tab", CloseTab, "cmd-shift-w", family::CLOSE_TAB.term),
        b!("next_tab", NextTab, "ctrl-tab", "ctrl-tab"),
        b!(
            "previous_tab",
            PreviousTab,
            "ctrl-shift-tab",
            "ctrl-shift-tab"
        ),
        b!("next_tab_alt", NextTab, "cmd-shift-]", "ctrl-pagedown"),
        b!(
            "previous_tab_alt",
            PreviousTab,
            "cmd-shift-[",
            "ctrl-pageup"
        ),
        b!("select_tab_1", SelectTab1, "cmd-1", "alt-1"),
        b!("select_tab_2", SelectTab2, "cmd-2", "alt-2"),
        b!("select_tab_3", SelectTab3, "cmd-3", "alt-3"),
        b!("select_tab_4", SelectTab4, "cmd-4", "alt-4"),
        b!("select_tab_5", SelectTab5, "cmd-5", "alt-5"),
        b!("select_tab_6", SelectTab6, "cmd-6", "alt-6"),
        b!("select_tab_7", SelectTab7, "cmd-7", "alt-7"),
        b!("select_tab_8", SelectTab8, "cmd-8", "alt-8"),
        b!("select_last_tab", SelectLastTab, "cmd-9", "alt-9"),
        // Splits along the pane's longer side: right, then down, then
        // right… so pressing it again and again builds a grid.
        b!("split", Split, family::SPLIT.mac, family::SPLIT.term),
        b!("split_right", SplitRight, "cmd-alt-d", "ctrl-alt-shift-d"),
        b!("split_down", SplitDown, "cmd-shift-d", "ctrl-alt-d"),
        // Push the focused pane's edge that way (the divider beside it).
        b!("resize_left", ResizeLeft, "cmd-ctrl-left", "alt-shift-left"),
        b!(
            "resize_right",
            ResizeRight,
            "cmd-ctrl-right",
            "alt-shift-right"
        ),
        b!("resize_up", ResizeUp, "cmd-ctrl-up", "alt-shift-up"),
        b!("resize_down", ResizeDown, "cmd-ctrl-down", "alt-shift-down"),
        b!("focus_left", FocusLeft, "cmd-alt-left", "alt-left"),
        b!("focus_right", FocusRight, "cmd-alt-right", "alt-right"),
        b!("focus_up", FocusUp, "cmd-alt-up", "alt-up"),
        b!("focus_down", FocusDown, "cmd-alt-down", "alt-down"),
        b!("focus_next_pane", FocusNextPane, "cmd-]", "ctrl-alt-]"),
        b!(
            "focus_previous_pane",
            FocusPreviousPane,
            "cmd-[",
            "ctrl-alt-["
        ),
        b!(
            "toggle_zoom_pane",
            ToggleZoomPane,
            "cmd-shift-enter",
            "ctrl-shift-enter"
        ),
        b!(
            "toggle_broadcast",
            ToggleBroadcast,
            "cmd-shift-b",
            "ctrl-alt-b"
        ),
        b!("command_palette", CommandPalette, "cmd-p", "ctrl-shift-p"),
        b!(
            "command_palette_alt",
            CommandPalette,
            "cmd-shift-p",
            "ctrl-shift-space"
        ),
        // F10 and Alt belong to what runs in the terminal.
        b!("app_menu", AppMenu, "cmd-shift-m", "ctrl-shift-m"),
        b!("toggle_sidebar", ToggleSidebar, "cmd-b", "ctrl-shift-b"),
        b!("show_scripts", ShowScripts, "cmd-shift-s", "ctrl-shift-s"),
        b!("show_hosts", ShowHosts, "cmd-shift-h", "ctrl-shift-h"),
        b!("quick_connect", QuickConnect, "cmd-shift-o", "ctrl-shift-o"),
        b!("new_script", NewScript, "cmd-alt-s", "ctrl-alt-s"),
        // Shift added to Ctrl+Alt+R, which Reach takes from any app. F2
        // would be the Windows key, but programs in the terminal need it.
        b!("rename_tab", RenameTab, "cmd-shift-r", "ctrl-alt-shift-r"),
        b!("open_settings", OpenSettings, "cmd-,", "ctrl-,"),
        b!("pick_theme", PickTheme, "cmd-shift-,", "ctrl-shift-,"),
        b!(
            "increase_font_size",
            IncreaseFontSize,
            family::ZOOM_IN.mac,
            family::ZOOM_IN.term
        ),
        b!(
            "increase_font_size_alt",
            IncreaseFontSize,
            "cmd-+",
            "ctrl-+"
        ),
        b!(
            "decrease_font_size",
            DecreaseFontSize,
            family::ZOOM_OUT.mac,
            family::ZOOM_OUT.term
        ),
        b!(
            "reset_font_size",
            ResetFontSize,
            family::ZOOM_RESET.mac,
            family::ZOOM_RESET.term
        ),
        b!("new_window", NewWindow, "cmd-n", family::NEW_WINDOW.term),
        b!("close_window", CloseWindow, "cmd-shift-alt-w", "alt-f4"),
        b!("toggle_full_screen", ToggleFullScreen, "cmd-ctrl-f", "f11"),
        b!("minimize", Minimize, "cmd-m", "ctrl-alt-m"),
        b!("quit", Quit, family::QUIT.mac, family::QUIT.term),
        // overlays
        b!("dismiss", Dismiss, "escape", "escape", "Overlay"),
        b!("confirm", Confirm, "enter", "enter", "Overlay"),
        b!("select_next", SelectNext, "down", "down", "Overlay"),
        b!("select_previous", SelectPrevious, "up", "up", "Overlay"),
        b!("select_next_tab", SelectNext, "tab", "tab", "Palette"),
        b!(
            "select_previous_tab",
            SelectPrevious,
            "shift-tab",
            "shift-tab",
            "Palette"
        ),
        b!("switch_library_panel", SwitchPanel, "tab", "tab", "Library"),
        b!("focus_next_field", FocusNextField, "tab", "tab", "Dialog"),
        b!(
            "focus_previous_field",
            FocusPreviousField,
            "shift-tab",
            "shift-tab",
            "Dialog"
        ),
        b!(
            "submit_form",
            SubmitForm,
            "cmd-enter",
            "ctrl-enter",
            "Dialog"
        ),
        b!(
            "select_next_ctrl",
            SelectNext,
            "ctrl-n",
            "ctrl-n",
            "Overlay"
        ),
        b!(
            "select_previous_ctrl",
            SelectPrevious,
            "ctrl-p",
            "ctrl-p",
            "Overlay"
        ),
        // text input
        b!(
            "input_backspace",
            Backspace,
            "backspace",
            "backspace",
            "TextInput"
        ),
        b!("input_delete", Delete, "delete", "delete", "TextInput"),
        b!(
            "input_delete_word",
            DeleteWordLeft,
            "alt-backspace",
            "ctrl-backspace",
            "TextInput"
        ),
        b!(
            "input_delete_start",
            DeleteToStart,
            "cmd-backspace",
            "ctrl-shift-backspace",
            "TextInput"
        ),
        b!("input_left", Left, "left", "left", "TextInput"),
        b!("input_right", Right, "right", "right", "TextInput"),
        b!(
            "input_word_left",
            WordLeft,
            "alt-left",
            "ctrl-left",
            "TextInput"
        ),
        b!(
            "input_word_right",
            WordRight,
            "alt-right",
            "ctrl-right",
            "TextInput"
        ),
        b!(
            "input_select_left",
            SelectLeft,
            "shift-left",
            "shift-left",
            "TextInput"
        ),
        b!(
            "input_select_right",
            SelectRight,
            "shift-right",
            "shift-right",
            "TextInput"
        ),
        b!("input_home", Home, "cmd-left", "home", "TextInput"),
        b!("input_end", End, "cmd-right", "end", "TextInput"),
        b!("input_home_alt", Home, "home", "home", "TextInput"),
        b!("input_end_alt", End, "end", "end", "TextInput"),
        b!(
            "input_select_all",
            SelectAll,
            "cmd-a",
            "ctrl-a",
            "TextInput"
        ),
        b!("input_copy", Copy, "cmd-c", "ctrl-c", "TextInput"),
        b!("input_paste", Paste, "cmd-v", "ctrl-v", "TextInput"),
        b!("input_cut", Cut, "cmd-x", "ctrl-x", "TextInput"),
        b!(
            "input_select_word_left",
            SelectWordLeft,
            "alt-shift-left",
            "ctrl-shift-left",
            "TextInput"
        ),
        b!(
            "input_select_word_right",
            SelectWordRight,
            "alt-shift-right",
            "ctrl-shift-right",
            "TextInput"
        ),
        b!(
            "input_select_home",
            SelectHome,
            "cmd-shift-left",
            "shift-home",
            "TextInput"
        ),
        b!(
            "input_select_end",
            SelectEnd,
            "cmd-shift-right",
            "shift-end",
            "TextInput"
        ),
        b!(
            "input_newline",
            InsertNewline,
            "shift-enter",
            "shift-enter",
            "MultilineInput"
        ),
        b!(
            "input_newline_enter",
            InsertNewline,
            "enter",
            "enter",
            "MultilineInput"
        ),
    ]
}

/// Install key bindings: defaults with user overrides applied. An override
/// of `""` removes a binding.
pub fn bind_keys(cx: &mut App, overrides: &BTreeMap<String, String>) {
    univrs_ui::keys::bind(cx, &defaults(), overrides);
}

/// Human label for a keystroke string ("cmd-shift-p" → "⌘⇧P").
pub fn pretty_keys(ks: &str) -> String {
    univrs_ui::keys::pretty_keys(ks)
}

/// Shortcut label for a named binding, respecting overrides.
pub fn shortcut_for(name: &str, overrides: &BTreeMap<String, String>) -> Option<String> {
    univrs_ui::keys::shortcut_for(&defaults(), name, overrides)
}
