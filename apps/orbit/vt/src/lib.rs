//! Orbit's terminal engine.
//!
//! Bytes from a program go in; a grid of cells, a cursor, modes and a queue
//! of events for the host come out. No UI, no I/O, no threads, and no
//! dependencies.
//!
//! ```
//! use orbit_vt::{Config, Term};
//!
//! let mut term = Term::new(Config::default(), 24, 80);
//! term.advance(b"\x1b[1;32mhello\x1b[0m, world\r\n");
//! assert_eq!(term.grid()[0][0].c, 'h');
//! assert_eq!(term.cursor().line, 1);
//! ```

mod base64;
pub mod cell;
pub mod event;
pub mod extra;
pub mod grid;
pub mod mode;
pub mod parser;
pub mod search;
pub mod selection;
pub mod term;
mod width;
mod width_table;

pub use cell::{Cell, Color, ExtraId, Flags, Rgb};
pub use event::{clipboard_reply, color_reply, Event, Progress, ShellEvent};
pub use extra::{Extra, Hyperlink, PromptMark, Status};
pub use grid::{Grid, Row, Scroll};
pub use mode::Mode;
pub use parser::{Params, Parser, Perform};
pub use search::Match;
pub use selection::{Point, Selection, SelectionRange, SelectionType, Side};
pub use term::{
    Charset, Config, Cursor, CursorShape, CursorStyle, Osc52, Term, COLOR_BACKGROUND, COLOR_CURSOR,
    COLOR_FOREGROUND,
};
pub use width::width;
