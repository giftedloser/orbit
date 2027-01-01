//! Actions the shared controls answer to. They keep the `orbit::`
//! namespace, so keymaps and `settings.toml` overrides written for Orbit
//! keep working unchanged; each app binds keys to them itself.

use gpui::actions;

actions!(
    orbit,
    [
        Copy,
        Cut,
        Paste,
        SelectAll,
        // overlays
        Dismiss,
        SwitchPanel,
        Confirm,
        SelectNext,
        SelectPrevious,
        FocusNextField,
        FocusPreviousField,
        SubmitForm,
        // text input
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteToStart,
        Left,
        Right,
        WordLeft,
        WordRight,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        Home,
        End,
        InsertNewline,
    ]
);
