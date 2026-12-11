//! The Univrs kit core: everything shared that is not UI. Themes, colours,
//! Orbit's settings, scripts library and saved hosts, and fuzzy matching.
//! No GPUI dependency lives here.

pub mod buttons;
pub mod color;
pub mod fuzzy;
pub mod hosts;
pub mod paths;
pub mod scripts;
pub mod settings;
pub mod theme;
pub mod theme_import;

pub use color::Rgb;
