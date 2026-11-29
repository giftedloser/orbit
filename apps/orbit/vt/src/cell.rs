//! One grid cell: sixteen bytes, `Copy`, no pointers.
//!
//! Everything a cell rarely carries (combining marks, a hyperlink, an
//! underline colour, a prompt mark) lives in the terminal's [`Extras`] table
//! and the cell holds a 16-bit handle to it. That keeps rows as flat memory:
//! scrolling, erasing and reflow are `memcpy`, never reference counting.
//!
//! [`Extras`]: crate::extra::Extras

use std::ops::{BitAnd, BitOr, BitOrAssign, Not};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// A cell colour. `Default` means the theme's foreground for `fg` and its
/// background for `bg`; `Indexed` is the 256-colour palette (0..16 are the
/// ANSI colours, which is also where SGR 30-37 and 90-97 land).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(Rgb),
}

/// Cell attributes, plus the structural bits that describe wide characters
/// and soft wraps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Flags(u16);

impl Flags {
    pub const BOLD: Flags = Flags(1 << 0);
    pub const ITALIC: Flags = Flags(1 << 1);
    pub const UNDERLINE: Flags = Flags(1 << 2);
    pub const DOUBLE_UNDERLINE: Flags = Flags(1 << 3);
    pub const UNDERCURL: Flags = Flags(1 << 4);
    pub const DOTTED_UNDERLINE: Flags = Flags(1 << 5);
    pub const DASHED_UNDERLINE: Flags = Flags(1 << 6);
    pub const DIM: Flags = Flags(1 << 7);
    pub const INVERSE: Flags = Flags(1 << 8);
    pub const HIDDEN: Flags = Flags(1 << 9);
    pub const STRIKEOUT: Flags = Flags(1 << 10);
    /// First cell of a double-width character.
    pub const WIDE: Flags = Flags(1 << 11);
    /// Second cell of a double-width character.
    pub const WIDE_SPACER: Flags = Flags(1 << 12);
    /// Last cell of a row, left empty because a double-width character did
    /// not fit and moved to the next row.
    pub const LEADING_SPACER: Flags = Flags(1 << 13);
    /// On a row's last cell: the line continues on the next row.
    pub const WRAPLINE: Flags = Flags(1 << 14);

    pub const ALL_UNDERLINES: Flags = Flags(
        Self::UNDERLINE.0
            | Self::DOUBLE_UNDERLINE.0
            | Self::UNDERCURL.0
            | Self::DOTTED_UNDERLINE.0
            | Self::DASHED_UNDERLINE.0,
    );
    pub const BOLD_ITALIC: Flags = Flags(Self::BOLD.0 | Self::ITALIC.0);
    pub const DIM_BOLD: Flags = Flags(Self::DIM.0 | Self::BOLD.0);
    /// Neither half of a wide character, nor the pad before one.
    pub const SPACERS: Flags = Flags(Self::WIDE_SPACER.0 | Self::LEADING_SPACER.0);

    #[inline]
    pub const fn empty() -> Flags {
        Flags(0)
    }
    #[inline]
    pub const fn bits(self) -> u16 {
        self.0
    }
    #[inline]
    pub const fn from_bits(bits: u16) -> Flags {
        Flags(bits)
    }
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    #[inline]
    pub const fn contains(self, other: Flags) -> bool {
        self.0 & other.0 == other.0
    }
    #[inline]
    pub const fn intersects(self, other: Flags) -> bool {
        self.0 & other.0 != 0
    }
    #[inline]
    pub fn insert(&mut self, other: Flags) {
        self.0 |= other.0;
    }
    #[inline]
    pub fn remove(&mut self, other: Flags) {
        self.0 &= !other.0;
    }
    #[inline]
    pub fn set(&mut self, other: Flags, on: bool) {
        if on {
            self.insert(other)
        } else {
            self.remove(other)
        }
    }
}

impl BitOr for Flags {
    type Output = Flags;
    #[inline]
    fn bitor(self, rhs: Flags) -> Flags {
        Flags(self.0 | rhs.0)
    }
}
impl BitOrAssign for Flags {
    #[inline]
    fn bitor_assign(&mut self, rhs: Flags) {
        self.0 |= rhs.0;
    }
}
impl BitAnd for Flags {
    type Output = Flags;
    #[inline]
    fn bitand(self, rhs: Flags) -> Flags {
        Flags(self.0 & rhs.0)
    }
}
impl Not for Flags {
    type Output = Flags;
    #[inline]
    fn not(self) -> Flags {
        Flags(!self.0)
    }
}

impl std::fmt::Debug for Flags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMES: [&str; 15] = [
            "BOLD",
            "ITALIC",
            "UNDERLINE",
            "DOUBLE_UNDERLINE",
            "UNDERCURL",
            "DOTTED_UNDERLINE",
            "DASHED_UNDERLINE",
            "DIM",
            "INVERSE",
            "HIDDEN",
            "STRIKEOUT",
            "WIDE",
            "WIDE_SPACER",
            "LEADING_SPACER",
            "WRAPLINE",
        ];
        let mut first = true;
        f.write_str("Flags(")?;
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

/// Handle into the terminal's [`Extras`](crate::extra::Extras) table.
/// Zero means the cell has nothing extra, which is nearly always.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ExtraId(pub(crate) u16);

impl ExtraId {
    pub const NONE: ExtraId = ExtraId(0);
    #[inline]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    #[inline]
    pub const fn is_some(self) -> bool {
        self.0 != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
    pub extra: ExtraId,
}

const _: () = assert!(std::mem::size_of::<Cell>() == 16);

impl Default for Cell {
    #[inline]
    fn default() -> Self {
        Cell::BLANK
    }
}

impl Cell {
    pub const BLANK: Cell = Cell {
        c: ' ',
        fg: Color::Default,
        bg: Color::Default,
        flags: Flags::empty(),
        extra: ExtraId::NONE,
    };

    /// An erased cell: blank, keeping only the background it was erased with.
    #[inline]
    pub const fn blank(bg: Color) -> Cell {
        Cell {
            c: ' ',
            fg: Color::Default,
            bg,
            flags: Flags::empty(),
            extra: ExtraId::NONE,
        }
    }

    /// Nothing to see and nothing to copy: a blank in default colours.
    #[inline]
    pub fn is_empty(&self) -> bool {
        (self.c == ' ' || self.c == '\t')
            && self.bg == Color::Default
            && self.fg == Color::Default
            && !self.flags.intersects(
                Flags::INVERSE
                    | Flags::ALL_UNDERLINES
                    | Flags::STRIKEOUT
                    | Flags::WRAPLINE
                    | Flags::WIDE_SPACER
                    | Flags::LEADING_SPACER,
            )
            && self.extra.is_none()
    }
}
