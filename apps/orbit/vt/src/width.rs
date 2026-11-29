//! How many cells a character takes.
//!
//! The tables in `width_table.rs` are generated (`cargo test -p orbit-vt
//! --test width_table -- --ignored regenerate`) and checked against the
//! `unicode-width` crate for every scalar value on each test run, so the
//! engine needs no Unicode dependency at run time and cannot drift from it
//! unnoticed.

use crate::width_table::{WIDE, ZERO};
use std::sync::OnceLock;

/// Code points below this are looked up in a flat table (two bits each,
/// 32 KiB, built on first use from the range tables). That covers the
/// Basic Multilingual Plane and the plane emoji live in. Above it are the
/// CJK extension planes, which the range tables answer in a few steps.
const FLAT_END: u32 = 0x2_0000;

fn flat() -> &'static [u8] {
    static FLAT: OnceLock<Vec<u8>> = OnceLock::new();
    FLAT.get_or_init(|| {
        // 01 = one cell everywhere, then overwrite the exceptions.
        let mut table = vec![0b0101_0101u8; (FLAT_END / 4) as usize];
        let mut set = |cp: u32, w: u8| {
            let (byte, shift) = ((cp / 4) as usize, (cp % 4) * 2);
            table[byte] = (table[byte] & !(0b11 << shift)) | (w << shift);
        };
        for (ranges, w) in [(&ZERO[..], 0u8), (&WIDE[..], 2u8)] {
            for &(lo, hi) in ranges {
                for cp in lo..=hi.min(FLAT_END - 1) {
                    set(cp, w);
                }
            }
        }
        table
    })
}

/// Cells `c` occupies: 0 (combining, joiners, format characters), 1, or 2
/// (East Asian wide and fullwidth, most emoji). `None` for control
/// characters, which are not printable at all.
#[inline]
pub fn width(c: char) -> Option<usize> {
    let cp = c as u32;
    if cp < 0x7f {
        return if cp >= 0x20 { Some(1) } else { None };
    }
    if cp < 0xa0 {
        return None;
    }
    if cp < FLAT_END {
        let w = (flat()[(cp / 4) as usize] >> ((cp % 4) * 2)) & 0b11;
        return Some(w as usize);
    }
    if in_table(&ZERO, cp) {
        Some(0)
    } else if in_table(&WIDE, cp) {
        Some(2)
    } else {
        Some(1)
    }
}

#[inline]
fn in_table(table: &[(u32, u32)], cp: u32) -> bool {
    table
        .binary_search_by(|&(lo, hi)| {
            if cp < lo {
                std::cmp::Ordering::Greater
            } else if cp > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}
