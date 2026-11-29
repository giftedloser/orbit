//! Terminal modes, as one word of bits.

use std::ops::{BitAnd, BitOr, BitOrAssign, BitXorAssign, Not};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mode(u32);

impl Mode {
    pub const SHOW_CURSOR: Mode = Mode(1 << 0);
    pub const APP_CURSOR: Mode = Mode(1 << 1);
    pub const APP_KEYPAD: Mode = Mode(1 << 2);
    pub const MOUSE_REPORT_CLICK: Mode = Mode(1 << 3);
    pub const BRACKETED_PASTE: Mode = Mode(1 << 4);
    pub const SGR_MOUSE: Mode = Mode(1 << 5);
    pub const MOUSE_MOTION: Mode = Mode(1 << 6);
    pub const LINE_WRAP: Mode = Mode(1 << 7);
    pub const LINE_FEED_NEW_LINE: Mode = Mode(1 << 8);
    pub const ORIGIN: Mode = Mode(1 << 9);
    pub const INSERT: Mode = Mode(1 << 10);
    pub const FOCUS_IN_OUT: Mode = Mode(1 << 11);
    pub const ALT_SCREEN: Mode = Mode(1 << 12);
    pub const MOUSE_DRAG: Mode = Mode(1 << 13);
    pub const UTF8_MOUSE: Mode = Mode(1 << 14);
    pub const ALTERNATE_SCROLL: Mode = Mode(1 << 15);
    pub const URGENCY_HINTS: Mode = Mode(1 << 16);
    /// Kitty keyboard protocol, flag 1.
    pub const DISAMBIGUATE_ESC_CODES: Mode = Mode(1 << 17);
    /// Flag 2.
    pub const REPORT_EVENT_TYPES: Mode = Mode(1 << 18);
    /// Flag 4.
    pub const REPORT_ALTERNATE_KEYS: Mode = Mode(1 << 19);
    /// Flag 8.
    pub const REPORT_ALL_KEYS_AS_ESC: Mode = Mode(1 << 20);
    /// Flag 16.
    pub const REPORT_ASSOCIATED_TEXT: Mode = Mode(1 << 21);
    /// The program is in the middle of a frame (mode 2026): hold repaints.
    pub const SYNC_UPDATE: Mode = Mode(1 << 22);

    pub const MOUSE_MODE: Mode =
        Mode(Self::MOUSE_REPORT_CLICK.0 | Self::MOUSE_MOTION.0 | Self::MOUSE_DRAG.0);
    pub const KITTY_KEYBOARD: Mode = Mode(
        Self::DISAMBIGUATE_ESC_CODES.0
            | Self::REPORT_EVENT_TYPES.0
            | Self::REPORT_ALTERNATE_KEYS.0
            | Self::REPORT_ALL_KEYS_AS_ESC.0
            | Self::REPORT_ASSOCIATED_TEXT.0,
    );
    /// What a terminal starts with.
    pub const DEFAULT: Mode = Mode(
        Self::SHOW_CURSOR.0 | Self::LINE_WRAP.0 | Self::ALTERNATE_SCROLL.0 | Self::URGENCY_HINTS.0,
    );

    #[inline]
    pub const fn empty() -> Mode {
        Mode(0)
    }
    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }
    #[inline]
    pub const fn contains(self, other: Mode) -> bool {
        self.0 & other.0 == other.0
    }
    #[inline]
    pub const fn intersects(self, other: Mode) -> bool {
        self.0 & other.0 != 0
    }
    #[inline]
    pub fn insert(&mut self, other: Mode) {
        self.0 |= other.0;
    }
    #[inline]
    pub fn remove(&mut self, other: Mode) {
        self.0 &= !other.0;
    }
    #[inline]
    pub fn set(&mut self, other: Mode, on: bool) {
        if on {
            self.insert(other)
        } else {
            self.remove(other)
        }
    }

    /// The kitty keyboard flags (1, 2, 4, 8, 16) as mode bits.
    pub(crate) fn from_kitty_flags(flags: u8) -> Mode {
        Mode(((flags & 0x1f) as u32) << 17)
    }

    pub(crate) fn kitty_flags(self) -> u8 {
        ((self.0 >> 17) & 0x1f) as u8
    }
}

impl Default for Mode {
    fn default() -> Self {
        Mode::DEFAULT
    }
}

impl BitOr for Mode {
    type Output = Mode;
    #[inline]
    fn bitor(self, rhs: Mode) -> Mode {
        Mode(self.0 | rhs.0)
    }
}
impl BitOrAssign for Mode {
    #[inline]
    fn bitor_assign(&mut self, rhs: Mode) {
        self.0 |= rhs.0;
    }
}
impl BitAnd for Mode {
    type Output = Mode;
    #[inline]
    fn bitand(self, rhs: Mode) -> Mode {
        Mode(self.0 & rhs.0)
    }
}
impl BitXorAssign for Mode {
    #[inline]
    fn bitxor_assign(&mut self, rhs: Mode) {
        self.0 ^= rhs.0;
    }
}
impl Not for Mode {
    type Output = Mode;
    #[inline]
    fn not(self) -> Mode {
        Mode(!self.0)
    }
}

impl std::fmt::Debug for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMES: [&str; 23] = [
            "SHOW_CURSOR",
            "APP_CURSOR",
            "APP_KEYPAD",
            "MOUSE_REPORT_CLICK",
            "BRACKETED_PASTE",
            "SGR_MOUSE",
            "MOUSE_MOTION",
            "LINE_WRAP",
            "LINE_FEED_NEW_LINE",
            "ORIGIN",
            "INSERT",
            "FOCUS_IN_OUT",
            "ALT_SCREEN",
            "MOUSE_DRAG",
            "UTF8_MOUSE",
            "ALTERNATE_SCROLL",
            "URGENCY_HINTS",
            "DISAMBIGUATE_ESC_CODES",
            "REPORT_EVENT_TYPES",
            "REPORT_ALTERNATE_KEYS",
            "REPORT_ALL_KEYS_AS_ESC",
            "REPORT_ASSOCIATED_TEXT",
            "SYNC_UPDATE",
        ];
        let mut first = true;
        f.write_str("Mode(")?;
        for (i, name) in NAMES.iter().enumerate() {
            if self.0 & (1 << i) != 0 {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        f.write_str(")")
    }
}
