//! The rare parts of a cell, interned.
//!
//! A cell that carries combining marks, a hyperlink, an underline colour or
//! a prompt mark stores a 16-bit [`ExtraId`]; the data itself lives here,
//! once per distinct value. A thousand cells under one hyperlink share one
//! entry. Entries nothing points at any more are collected by
//! [`Term`](crate::Term) when the table grows.

use crate::cell::{Color, ExtraId};
use std::{collections::HashMap, sync::Arc};

/// An OSC 8 hyperlink. Cells with the same `id` belong to the same link even
/// when they are not adjacent.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hyperlink {
    pub id: Option<String>,
    pub uri: String,
}

/// How a command ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Status {
    #[default]
    Unknown,
    Ok,
    Failed(i32),
}

/// Left on the last cell of a shell prompt (OSC 133 `B`). Because it rides
/// in the cell, it scrolls, reflows and gets erased with the prompt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PromptMark {
    /// Rows from the prompt's first row down to this one.
    pub up: u32,
    /// How the command before this prompt ended, and how long it ran.
    pub prev: Status,
    pub prev_ms: Option<u64>,
    /// The output of this prompt's command is collapsed in the view.
    pub folded: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Extra {
    /// Combining marks and other zero-width characters stacked on the cell.
    pub zerowidth: Vec<char>,
    pub underline_color: Option<Color>,
    pub hyperlink: Option<Arc<Hyperlink>>,
    pub mark: Option<PromptMark>,
}

impl Extra {
    fn is_default(&self) -> bool {
        self.zerowidth.is_empty()
            && self.underline_color.is_none()
            && self.hyperlink.is_none()
            && self.mark.is_none()
    }
}

/// Most distinct extras alive at once. Beyond it, new ones are dropped
/// (the cell still shows its character and colours).
const MAX_EXTRAS: usize = u16::MAX as usize;

pub struct Extras {
    /// `items[0]` is the empty extra that `ExtraId::NONE` names.
    items: Vec<Arc<Extra>>,
    index: HashMap<Arc<Extra>, u16>,
    /// Collect garbage once the table reaches this size.
    gc_at: usize,
}

impl Default for Extras {
    fn default() -> Self {
        Extras {
            items: vec![Arc::new(Extra::default())],
            index: HashMap::new(),
            gc_at: 1024,
        }
    }
}

impl Extras {
    #[inline]
    pub fn get(&self, id: ExtraId) -> &Extra {
        &self.items[id.0 as usize]
    }

    /// Entries in the table, including the empty one.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.len() == 1
    }

    pub(crate) fn wants_gc(&self) -> bool {
        self.items.len() >= self.gc_at
    }

    pub fn intern(&mut self, extra: Extra) -> ExtraId {
        if extra.is_default() {
            return ExtraId::NONE;
        }
        if let Some(&id) = self.index.get(&extra) {
            return ExtraId(id);
        }
        if self.items.len() >= MAX_EXTRAS {
            return ExtraId::NONE;
        }
        let id = self.items.len() as u16;
        let extra = Arc::new(extra);
        self.items.push(extra.clone());
        self.index.insert(extra, id);
        ExtraId(id)
    }

    /// The id for `id`'s extra after `f` changed it.
    pub fn update(&mut self, id: ExtraId, f: impl FnOnce(&mut Extra)) -> ExtraId {
        let mut extra = (*self.items[id.0 as usize]).clone();
        f(&mut extra);
        self.intern(extra)
    }

    /// Keep only the entries `live` marks, and return where each old id went
    /// (dead ones map to `NONE`).
    pub(crate) fn compact(&mut self, live: &[bool]) -> Vec<ExtraId> {
        let mut remap = vec![ExtraId::NONE; self.items.len()];
        let mut items = Vec::with_capacity(self.items.len());
        items.push(self.items[0].clone());
        self.index.clear();
        for (old, item) in self.items.iter().enumerate().skip(1) {
            if live[old] {
                let id = items.len() as u16;
                remap[old] = ExtraId(id);
                self.index.insert(item.clone(), id);
                items.push(item.clone());
            }
        }
        self.items = items;
        self.gc_at = (self.items.len() * 2).clamp(1024, MAX_EXTRAS);
        remap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning_shares_equal_values() {
        let mut t = Extras::default();
        let link = Arc::new(Hyperlink {
            id: None,
            uri: "https://example.com".into(),
        });
        let a = t.intern(Extra {
            hyperlink: Some(link.clone()),
            ..Default::default()
        });
        let b = t.intern(Extra {
            hyperlink: Some(link),
            ..Default::default()
        });
        assert_eq!(a, b);
        assert!(a.is_some());
        assert_eq!(t.intern(Extra::default()), ExtraId::NONE);
    }

    #[test]
    fn update_back_to_nothing_is_none() {
        let mut t = Extras::default();
        let a = t.update(ExtraId::NONE, |e| e.zerowidth.push('\u{301}'));
        assert_eq!(t.get(a).zerowidth, ['\u{301}']);
        assert_eq!(t.update(a, |e| e.zerowidth.clear()), ExtraId::NONE);
    }

    #[test]
    fn compact_remaps() {
        let mut t = Extras::default();
        let ids: Vec<ExtraId> = (0..4)
            .map(|i| {
                t.intern(Extra {
                    zerowidth: vec![char::from_u32(0x300 + i).unwrap()],
                    ..Default::default()
                })
            })
            .collect();
        let mut live = vec![false; t.len()];
        live[ids[1].0 as usize] = true;
        live[ids[3].0 as usize] = true;
        let remap = t.compact(&live);
        assert_eq!(t.len(), 3);
        assert_eq!(remap[ids[0].0 as usize], ExtraId::NONE);
        assert_eq!(t.get(remap[ids[1].0 as usize]).zerowidth, ['\u{301}']);
        assert_eq!(t.get(remap[ids[3].0 as usize]).zerowidth, ['\u{303}']);
        // Still interned after the move.
        let again = t.intern(Extra {
            zerowidth: vec!['\u{303}'],
            ..Default::default()
        });
        assert_eq!(again, remap[ids[3].0 as usize]);
    }
}
