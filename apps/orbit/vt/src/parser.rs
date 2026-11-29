//! The byte-level parser: a DEC-compatible escape sequence state machine.
//!
//! It follows Paul Williams' VT500 state diagram, with two things done
//! differently for speed. Text never goes through the state machine a byte
//! at a time: in the ground state, runs of printable ASCII are found sixteen
//! bytes at once (SSE2 or NEON, eight with plain integer math elsewhere) and
//! handed over whole as [`Perform::print_ascii`]. And UTF-8 is decoded right
//! here, so the terminal only ever sees `char`s.
//!
//! The parser owns no terminal state. It turns bytes into calls on a
//! [`Perform`], and can be stopped and resumed at any byte boundary.

/// Most parameters a CSI or DCS sequence may carry. More than this and the
/// sequence is dropped.
pub const MAX_PARAMS: usize = 32;
const MAX_INTERMEDIATES: usize = 2;
/// Longest OSC or DCS payload kept. Past this the rest is discarded, so a
/// program that never ends a string cannot grow memory without bound.
const MAX_STRING: usize = 8 << 20;

/// What the parser calls as it recognises things.
pub trait Perform {
    /// One printable character.
    fn print(&mut self, c: char);

    /// A run of printable ASCII (0x20..=0x7E). Never empty.
    #[inline]
    fn print_ascii(&mut self, run: &[u8]) {
        for &b in run {
            self.print(b as char);
        }
    }

    /// A C0 control (BEL, BS, HT, LF, CR, …).
    fn execute(&mut self, byte: u8);

    /// `ESC [ … final`. Private markers (`?`, `>`, `<`, `=`) arrive in
    /// `intermediates`, before any true intermediate.
    fn csi(&mut self, params: &Params, intermediates: &[u8], final_byte: u8);

    /// `ESC intermediates final`.
    fn esc(&mut self, intermediates: &[u8], final_byte: u8);

    /// `ESC ] payload` ended by BEL (`bell_terminated`) or ST.
    fn osc(&mut self, payload: &[u8], bell_terminated: bool);

    /// `ESC P … final data ST`.
    fn dcs(&mut self, _params: &Params, _intermediates: &[u8], _final_byte: u8, _data: &[u8]) {}
}

/// Parameters of a CSI or DCS sequence. `1;2:3:4;5` is three parameters, the
/// second having two sub-parameters.
#[derive(Clone, Copy)]
pub struct Params {
    values: [u16; MAX_PARAMS],
    /// Index of the first value of each parameter.
    starts: [u8; MAX_PARAMS],
    len: u8,
    groups: u8,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            values: [0; MAX_PARAMS],
            starts: [0; MAX_PARAMS],
            len: 0,
            groups: 0,
        }
    }
}

impl Params {
    #[inline]
    fn clear(&mut self) {
        self.len = 0;
        self.groups = 0;
    }

    #[inline]
    fn is_full(&self) -> bool {
        self.len as usize == MAX_PARAMS
    }

    #[inline]
    fn push(&mut self, value: u16, sub: bool) {
        let i = self.len as usize;
        self.values[i] = value;
        if !sub || self.groups == 0 {
            self.starts[self.groups as usize] = self.len;
            self.groups += 1;
        }
        self.len += 1;
    }

    /// Number of parameters (not counting sub-parameters).
    #[inline]
    pub fn len(&self) -> usize {
        self.groups as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.groups == 0
    }

    /// The `n`th parameter with its sub-parameters.
    #[inline]
    pub fn group(&self, n: usize) -> Option<&[u16]> {
        if n >= self.groups as usize {
            return None;
        }
        let start = self.starts[n] as usize;
        let end = if n + 1 < self.groups as usize {
            self.starts[n + 1] as usize
        } else {
            self.len as usize
        };
        Some(&self.values[start..end])
    }

    /// The `n`th parameter's value, or `default` when it is missing or zero.
    #[inline]
    pub fn get_or(&self, n: usize, default: u16) -> u16 {
        match self.group(n) {
            Some(&[v, ..]) if v != 0 => v,
            _ => default,
        }
    }

    /// The `n`th parameter's value exactly as sent.
    #[inline]
    pub fn raw(&self, n: usize) -> Option<u16> {
        self.group(n).map(|g| g[0])
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u16]> + '_ {
        (0..self.len()).filter_map(move |n| self.group(n))
    }
}

impl std::fmt::Debug for Params {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum State {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    OscString,
    SosPmApcString,
}

#[derive(Default)]
pub struct Parser {
    state: State,
    params: Params,
    /// The parameter being read.
    param: u16,
    /// It follows a `:`.
    param_is_sub: bool,
    intermediates: [u8; MAX_INTERMEDIATES],
    n_intermediates: u8,
    /// The sequence broke a rule and will be dropped when it ends.
    ignoring: bool,
    /// OSC or DCS payload.
    string: Vec<u8>,
    dcs_final: u8,
    /// A UTF-8 sequence cut off by the end of the last chunk.
    partial: [u8; 4],
    partial_len: u8,
    strict_oracle: bool,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reproduce the `vte` crate's quirks. For differential tests only; see
    /// `Config::strict_oracle`.
    #[doc(hidden)]
    pub fn set_strict_oracle(&mut self, on: bool) {
        self.strict_oracle = on;
    }

    /// True between sequences: the next byte starts something new.
    pub fn is_ground(&self) -> bool {
        self.state == State::Ground && self.partial_len == 0
    }

    /// Feed bytes. May be called with any split of the stream.
    pub fn advance<P: Perform>(&mut self, p: &mut P, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            if self.state != State::Ground {
                self.step(p, bytes[0]);
                bytes = &bytes[1..];
                continue;
            }
            if self.partial_len != 0 {
                bytes = self.finish_partial(p, bytes);
                continue;
            }

            let run = printable_ascii_len(bytes);
            if run != 0 {
                p.print_ascii(&bytes[..run]);
                bytes = &bytes[run..];
                if bytes.is_empty() {
                    break;
                }
            }

            let b = bytes[0];
            if b >= 0x80 {
                match decode_utf8(bytes) {
                    Utf8::Char(c, len) => {
                        print_char(p, c);
                        bytes = &bytes[len..];
                    }
                    Utf8::Invalid(len) => {
                        // A stray 0x80..=0x9F is an 8-bit C1 control, not
                        // broken text. None of them do anything here.
                        if b > 0x9f {
                            p.print('\u{FFFD}');
                        }
                        bytes = &bytes[len..];
                    }
                    Utf8::Incomplete => {
                        self.partial[..bytes.len()].copy_from_slice(bytes);
                        self.partial_len = bytes.len() as u8;
                        break;
                    }
                }
            } else {
                bytes = &bytes[1..];
                match b {
                    0x1b => self.enter_escape(),
                    _ => p.execute(b),
                }
            }
        }
    }

    /// Complete (or give up on) a UTF-8 sequence split across two chunks.
    fn finish_partial<'a, P: Perform>(&mut self, p: &mut P, bytes: &'a [u8]) -> &'a [u8] {
        let had = self.partial_len as usize;
        let mut buf = [0u8; 4];
        buf[..had].copy_from_slice(&self.partial[..had]);
        let take = (4 - had).min(bytes.len());
        buf[had..had + take].copy_from_slice(&bytes[..take]);
        if self.strict_oracle {
            // The oracle prints the first character of the joined buffer but
            // skips every valid byte after it too: a character that follows
            // a split one can vanish.
            return match std::str::from_utf8(&buf[..had + take]) {
                Ok(text) => {
                    let c = text.chars().next().unwrap();
                    self.partial_len = 0;
                    p.print(c);
                    &bytes[c.len_utf8() - had..]
                }
                Err(err) if err.valid_up_to() > 0 => {
                    let text = std::str::from_utf8(&buf[..err.valid_up_to()]).unwrap();
                    self.partial_len = 0;
                    p.print(text.chars().next().unwrap());
                    &bytes[err.valid_up_to() - had..]
                }
                Err(err) => match err.error_len() {
                    Some(len) => {
                        self.partial_len = 0;
                        p.print('\u{FFFD}');
                        &bytes[len.saturating_sub(had)..]
                    }
                    None => {
                        self.partial[..had + take].copy_from_slice(&buf[..had + take]);
                        self.partial_len = (had + take) as u8;
                        &bytes[take..]
                    }
                },
            };
        }
        match decode_utf8(&buf[..had + take]) {
            Utf8::Char(c, len) => {
                self.partial_len = 0;
                print_char(p, c);
                &bytes[len - had..]
            }
            Utf8::Invalid(len) => {
                // The stored prefix was valid so far, so the bad byte is new
                // and is looked at again from the ground state.
                self.partial_len = 0;
                p.print('\u{FFFD}');
                &bytes[len.saturating_sub(had)..]
            }
            Utf8::Incomplete => {
                self.partial[..had + take].copy_from_slice(&buf[..had + take]);
                self.partial_len = (had + take) as u8;
                &bytes[take..]
            }
        }
    }

    fn enter_escape(&mut self) {
        self.state = State::Escape;
        self.n_intermediates = 0;
        self.ignoring = false;
    }

    fn clear_sequence(&mut self) {
        self.params.clear();
        self.param = 0;
        self.param_is_sub = false;
        self.n_intermediates = 0;
        self.ignoring = false;
    }

    #[inline]
    fn collect(&mut self, b: u8) {
        if (self.n_intermediates as usize) < MAX_INTERMEDIATES {
            self.intermediates[self.n_intermediates as usize] = b;
            self.n_intermediates += 1;
        } else {
            self.ignoring = true;
        }
    }

    #[inline]
    fn digit(&mut self, b: u8) {
        self.param = self
            .param
            .saturating_mul(10)
            .saturating_add((b - b'0') as u16);
    }

    /// End the parameter being read. `next_is_sub`: a `:` ended it.
    #[inline]
    fn end_param(&mut self, next_is_sub: bool) {
        if self.params.is_full() {
            self.ignoring = true;
        } else {
            self.params.push(self.param, self.param_is_sub);
        }
        self.param = 0;
        self.param_is_sub = next_is_sub;
    }

    fn intermediates(&self) -> &[u8] {
        &self.intermediates[..self.n_intermediates as usize]
    }

    fn csi_dispatch<P: Perform>(&mut self, p: &mut P, b: u8) {
        self.end_param(false);
        self.state = State::Ground;
        if !self.ignoring {
            p.csi(&self.params, self.intermediates(), b);
        }
    }

    fn esc_dispatch<P: Perform>(&mut self, p: &mut P, b: u8) {
        self.state = State::Ground;
        if !self.ignoring {
            p.esc(self.intermediates(), b);
        }
    }

    fn dcs_hook(&mut self, b: u8) {
        self.end_param(false);
        self.dcs_final = b;
        self.string.clear();
        self.state = State::DcsPassthrough;
    }

    fn dcs_dispatch<P: Perform>(&mut self, p: &mut P) {
        if !self.ignoring {
            p.dcs(
                &self.params,
                self.intermediates(),
                self.dcs_final,
                &self.string,
            );
        }
        self.release_string();
    }

    fn osc_dispatch<P: Perform>(&mut self, p: &mut P, bell: bool) {
        p.osc(&self.string, bell);
        self.release_string();
    }

    /// Empty the string buffer, and give its memory back if a huge payload
    /// (a clipboard, an image) made it grow.
    fn release_string(&mut self) {
        self.string.clear();
        if self.string.capacity() > 64 << 10 {
            self.string = Vec::new();
        }
    }

    #[inline]
    fn put(&mut self, b: u8) {
        if self.string.len() < MAX_STRING {
            self.string.push(b);
        }
    }

    /// One byte in any state but ground.
    fn step<P: Perform>(&mut self, p: &mut P, b: u8) {
        use State::*;

        // Strings swallow nearly everything.
        match self.state {
            OscString => {
                match b {
                    0x07 => {
                        self.state = Ground;
                        self.osc_dispatch(p, true);
                    }
                    0x18 | 0x1a => {
                        self.state = Ground;
                        self.osc_dispatch(p, false);
                        p.execute(b);
                    }
                    0x1b => {
                        self.osc_dispatch(p, false);
                        self.enter_escape();
                    }
                    0x00..=0x1f => {}
                    _ => self.put(b),
                }
                return;
            }
            DcsPassthrough => {
                match b {
                    0x18 | 0x1a => {
                        self.state = Ground;
                        self.dcs_dispatch(p);
                        p.execute(b);
                    }
                    0x1b => {
                        self.dcs_dispatch(p);
                        self.enter_escape();
                    }
                    // The oracle ends a DCS at a raw 0x9C. That byte is also
                    // the middle of many UTF-8 characters, which a
                    // passthrough payload may well contain.
                    0x9c if self.strict_oracle => {
                        self.state = Ground;
                        self.dcs_dispatch(p);
                    }
                    0x7f => {}
                    _ => self.put(b),
                }
                return;
            }
            DcsIgnore | SosPmApcString => {
                match b {
                    0x18 | 0x1a => {
                        self.state = Ground;
                        p.execute(b);
                    }
                    0x1b => self.enter_escape(),
                    _ => {}
                }
                return;
            }
            _ => {}
        }

        // Controls act in the middle of a sequence without ending it.
        match b {
            0x18 | 0x1a => {
                self.state = Ground;
                p.execute(b);
                return;
            }
            0x1b => {
                self.enter_escape();
                return;
            }
            0x00..=0x1f => {
                if !matches!(self.state, DcsEntry | DcsParam | DcsIntermediate) {
                    p.execute(b);
                }
                return;
            }
            // DEL, and bytes that are not ASCII, mean nothing inside a
            // sequence.
            0x7f..=0xff => return,
            _ => {}
        }

        match self.state {
            Escape => match b {
                0x20..=0x2f => {
                    self.collect(b);
                    self.state = EscapeIntermediate;
                }
                b'[' => {
                    self.clear_sequence();
                    self.state = CsiEntry;
                }
                b']' => {
                    self.string.clear();
                    self.state = OscString;
                }
                b'P' => {
                    self.clear_sequence();
                    self.state = DcsEntry;
                }
                b'X' | b'^' | b'_' => self.state = SosPmApcString,
                _ => self.esc_dispatch(p, b),
            },
            EscapeIntermediate => match b {
                0x20..=0x2f => self.collect(b),
                _ => self.esc_dispatch(p, b),
            },
            CsiEntry | CsiParam => match b {
                b'0'..=b'9' => {
                    self.digit(b);
                    self.state = CsiParam;
                }
                b':' => {
                    self.end_param(true);
                    self.state = CsiParam;
                }
                b';' => {
                    self.end_param(false);
                    self.state = CsiParam;
                }
                0x3c..=0x3f => {
                    if self.state == CsiEntry {
                        self.collect(b);
                        self.state = CsiParam;
                    } else {
                        self.state = CsiIgnore;
                    }
                }
                0x20..=0x2f => {
                    self.collect(b);
                    self.state = CsiIntermediate;
                }
                _ => self.csi_dispatch(p, b),
            },
            CsiIntermediate => match b {
                0x20..=0x2f => self.collect(b),
                0x30..=0x3f => self.state = CsiIgnore,
                _ => self.csi_dispatch(p, b),
            },
            CsiIgnore => {
                if b >= 0x40 {
                    self.state = Ground;
                }
            }
            DcsEntry | DcsParam => match b {
                b'0'..=b'9' => {
                    self.digit(b);
                    self.state = DcsParam;
                }
                b':' => {
                    self.end_param(true);
                    self.state = DcsParam;
                }
                b';' => {
                    self.end_param(false);
                    self.state = DcsParam;
                }
                0x3c..=0x3f => {
                    if self.state == DcsEntry {
                        self.collect(b);
                        self.state = DcsParam;
                    } else {
                        self.state = DcsIgnore;
                    }
                }
                0x20..=0x2f => {
                    self.collect(b);
                    self.state = DcsIntermediate;
                }
                _ => self.dcs_hook(b),
            },
            DcsIntermediate => match b {
                0x20..=0x2f => self.collect(b),
                0x30..=0x3f => self.state = DcsIgnore,
                _ => self.dcs_hook(b),
            },
            Ground | OscString | DcsPassthrough | DcsIgnore | SosPmApcString => unreachable!(),
        }
    }
}

/// C1 controls reach us as U+0080..U+009F once decoded. Nothing here acts on
/// them, and they are not printable.
#[inline]
fn print_char<P: Perform>(p: &mut P, c: char) {
    if !('\u{80}'..='\u{9f}').contains(&c) {
        p.print(c);
    }
}

enum Utf8 {
    /// A scalar value and the bytes it took.
    Char(char, usize),
    /// This many bytes are a broken sequence: one U+FFFD.
    Invalid(usize),
    /// Valid so far, but the input ended.
    Incomplete,
}

/// Decode one scalar from the front of `b` (`b[0] >= 0x80`). Broken input is
/// consumed a "maximal subpart" at a time, as the Unicode standard recommends
/// and as `String::from_utf8_lossy` does.
#[inline]
fn decode_utf8(b: &[u8]) -> Utf8 {
    let b0 = b[0];
    let (len, lo, hi) = match b0 {
        0xc2..=0xdf => (2, 0x80, 0xbf),
        0xe0 => (3, 0xa0, 0xbf),
        0xe1..=0xec | 0xee..=0xef => (3, 0x80, 0xbf),
        0xed => (3, 0x80, 0x9f),
        0xf0 => (4, 0x90, 0xbf),
        0xf1..=0xf3 => (4, 0x80, 0xbf),
        0xf4 => (4, 0x80, 0x8f),
        _ => return Utf8::Invalid(1),
    };
    let Some(&b1) = b.get(1) else {
        return Utf8::Incomplete;
    };
    if b1 < lo || b1 > hi {
        return Utf8::Invalid(1);
    }
    let mut cp = match len {
        2 => (b0 & 0x1f) as u32,
        3 => (b0 & 0x0f) as u32,
        _ => (b0 & 0x07) as u32,
    };
    cp = (cp << 6) | (b1 & 0x3f) as u32;
    for i in 2..len {
        let Some(&bi) = b.get(i) else {
            return Utf8::Incomplete;
        };
        if bi & 0xc0 != 0x80 {
            return Utf8::Invalid(i);
        }
        cp = (cp << 6) | (bi & 0x3f) as u32;
    }
    // The ranges above exclude surrogates and overlong forms.
    Utf8::Char(unsafe { char::from_u32_unchecked(cp) }, len)
}

/// Length of the run of printable ASCII (0x20..=0x7E) at the front of
/// `bytes`.
#[inline]
pub fn printable_ascii_len(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        printable_ascii_len_sse2(bytes)
    }
    #[cfg(target_arch = "aarch64")]
    {
        printable_ascii_len_neon(bytes)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        printable_ascii_len_swar(bytes)
    }
}

#[inline]
fn is_printable(b: u8) -> bool {
    (0x20..0x7f).contains(&b)
}

#[inline]
fn printable_ascii_len_scalar(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !is_printable(b))
        .unwrap_or(bytes.len())
}

/// Eight bytes at a time in a `u64`. Used where there is no SIMD path, and
/// tested everywhere.
#[cfg_attr(any(target_arch = "x86_64", target_arch = "aarch64"), allow(dead_code))]
#[inline]
pub(crate) fn printable_ascii_len_swar(bytes: &[u8]) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGHS: u64 = 0x8080_8080_8080_8080;
    let mut i = 0;
    while i + 8 <= bytes.len() {
        let w = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        // High bit set in a byte that is below 0x20, is 0x7F, or is 0x80 and
        // above. Borrows and carries can only add false alarms above a byte
        // that already raised a true one, and we look at the lowest.
        let below = w.wrapping_sub(ONES * 0x20) & !w;
        let above = w.wrapping_add(ONES) | w;
        let bad = (below | above) & HIGHS;
        if bad != 0 {
            return i + (bad.trailing_zeros() / 8) as usize;
        }
        i += 8;
    }
    i + printable_ascii_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn printable_ascii_len_sse2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;
    let mut i = 0;
    // SSE2 is part of the x86_64 baseline; every load is bounds-checked by
    // the loop condition.
    unsafe {
        let lo = _mm_set1_epi8(0x1f);
        let hi = _mm_set1_epi8(0x7f);
        while i + 16 <= bytes.len() {
            let v = _mm_loadu_si128(bytes.as_ptr().add(i) as *const __m128i);
            // Signed compares: bytes at 0x80 and above are negative, so they
            // fail `v > 0x1f` on their own.
            let ok = _mm_and_si128(_mm_cmpgt_epi8(v, lo), _mm_cmplt_epi8(v, hi));
            let mask = _mm_movemask_epi8(ok) as u32;
            if mask != 0xffff {
                return i + (!mask).trailing_zeros() as usize;
            }
            i += 16;
        }
    }
    i + printable_ascii_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn printable_ascii_len_neon(bytes: &[u8]) -> usize {
    use std::arch::aarch64::*;
    let mut i = 0;
    // NEON is part of the aarch64 baseline; every load is bounds-checked by
    // the loop condition.
    unsafe {
        let lo = vdupq_n_u8(0x1f);
        let hi = vdupq_n_u8(0x7f);
        while i + 16 <= bytes.len() {
            let v = vld1q_u8(bytes.as_ptr().add(i));
            let ok = vandq_u8(vcgtq_u8(v, lo), vcltq_u8(v, hi));
            if vminvq_u8(ok) != 0xff {
                return i + printable_ascii_len_scalar(&bytes[i..i + 16]);
            }
            i += 16;
        }
    }
    i + printable_ascii_len_scalar(&bytes[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Debug, PartialEq)]
    struct Log(Vec<String>);

    impl Perform for Log {
        fn print(&mut self, c: char) {
            self.0.push(format!("print {c:?}"));
        }
        fn print_ascii(&mut self, run: &[u8]) {
            self.0
                .push(format!("text {:?}", std::str::from_utf8(run).unwrap()));
        }
        fn execute(&mut self, byte: u8) {
            self.0.push(format!("exec {byte:02x}"));
        }
        fn csi(&mut self, params: &Params, intermediates: &[u8], final_byte: u8) {
            self.0.push(format!(
                "csi {:?} {:?} {}",
                params,
                std::str::from_utf8(intermediates).unwrap(),
                final_byte as char
            ));
        }
        fn esc(&mut self, intermediates: &[u8], final_byte: u8) {
            self.0.push(format!(
                "esc {:?} {}",
                std::str::from_utf8(intermediates).unwrap(),
                final_byte as char
            ));
        }
        fn osc(&mut self, payload: &[u8], bell: bool) {
            self.0
                .push(format!("osc {:?} {bell}", String::from_utf8_lossy(payload)));
        }
        fn dcs(&mut self, params: &Params, intermediates: &[u8], final_byte: u8, data: &[u8]) {
            self.0.push(format!(
                "dcs {:?} {:?} {} {:?}",
                params,
                std::str::from_utf8(intermediates).unwrap(),
                final_byte as char,
                String::from_utf8_lossy(data)
            ));
        }
    }

    fn run(bytes: &[u8]) -> Vec<String> {
        let mut log = Log::default();
        Parser::new().advance(&mut log, bytes);
        log.0
    }

    /// The same bytes, fed one at a time, with text runs merged back.
    fn run_bytewise(bytes: &[u8]) -> Vec<String> {
        let mut log = Log::default();
        let mut parser = Parser::new();
        for b in bytes {
            parser.advance(&mut log, std::slice::from_ref(b));
        }
        log.0
    }

    #[test]
    fn text_and_controls() {
        assert_eq!(
            run(b"hello\r\nworld"),
            ["text \"hello\"", "exec 0d", "exec 0a", "text \"world\""]
        );
    }

    #[test]
    fn csi_params_and_subparams() {
        assert_eq!(
            run(b"\x1b[1;2:3:4;5m"),
            ["csi [[1], [2, 3, 4], [5]] \"\" m"]
        );
        assert_eq!(run(b"\x1b[m"), ["csi [[0]] \"\" m"]);
        assert_eq!(run(b"\x1b[;H"), ["csi [[0], [0]] \"\" H"]);
        assert_eq!(run(b"\x1b[?1049h"), ["csi [[1049]] \"?\" h"]);
        assert_eq!(run(b"\x1b[?2026$p"), ["csi [[2026]] \"?$\" p"]);
        assert_eq!(run(b"\x1b[4 q"), ["csi [[4]] \" \" q"]);
    }

    #[test]
    fn params_saturate() {
        assert_eq!(run(b"\x1b[99999999999A"), ["csi [[65535]] \"\" A"]);
    }

    #[test]
    fn too_many_params_drops_the_sequence() {
        let mut seq = b"\x1b[".to_vec();
        for _ in 0..MAX_PARAMS {
            seq.extend_from_slice(b"1;");
        }
        seq.push(b'm');
        seq.extend_from_slice(b"ok");
        assert_eq!(run(&seq), ["text \"ok\""]);
    }

    #[test]
    fn a_private_marker_after_params_drops_the_sequence() {
        assert_eq!(run(b"\x1b[1?hx"), ["text \"x\""]);
    }

    #[test]
    fn controls_inside_a_sequence_still_run() {
        assert_eq!(run(b"\x1b[1\n2A"), ["exec 0a", "csi [[12]] \"\" A"]);
    }

    #[test]
    fn cancel_aborts() {
        assert_eq!(run(b"\x1b[12\x18A"), ["exec 18", "text \"A\""]);
    }

    #[test]
    fn escape_restarts() {
        assert_eq!(run(b"\x1b[12\x1b[3B"), ["csi [[3]] \"\" B"]);
    }

    #[test]
    fn esc_sequences() {
        assert_eq!(
            run(b"\x1b7\x1b(0\x1b#8"),
            ["esc \"\" 7", "esc \"(\" 0", "esc \"#\" 8"]
        );
    }

    #[test]
    fn osc_bel_and_st() {
        assert_eq!(run(b"\x1b]0;hi\x07"), ["osc \"0;hi\" true"]);
        assert_eq!(
            run(b"\x1b]8;;http://x\x1b\\"),
            ["osc \"8;;http://x\" false", "esc \"\" \\"]
        );
    }

    #[test]
    fn osc_keeps_utf8() {
        assert_eq!(run("\x1b]2;héllo\x07".as_bytes()), ["osc \"2;héllo\" true"]);
    }

    #[test]
    fn dcs_collects_its_data() {
        assert_eq!(
            run(b"\x1bP1$qm\x1b\\"),
            ["dcs [[1]] \"$\" q \"m\"", "esc \"\" \\"]
        );
    }

    #[test]
    fn apc_is_swallowed() {
        assert_eq!(
            run(b"\x1b_Gf=100;data\x1b\\x"),
            ["esc \"\" \\", "text \"x\""]
        );
    }

    #[test]
    fn utf8_decodes() {
        assert_eq!(
            run("aé世🚀".as_bytes()),
            ["text \"a\"", "print 'é'", "print '世'", "print '🚀'"]
        );
    }

    #[test]
    fn utf8_split_at_every_byte() {
        let text = "aé世🚀z\x1b[1mñ";
        let whole = run(text.as_bytes());
        for cut in 1..text.len() {
            let mut log = Log::default();
            let mut p = Parser::new();
            p.advance(&mut log, &text.as_bytes()[..cut]);
            p.advance(&mut log, &text.as_bytes()[cut..]);
            let merged: Vec<String> = log
                .0
                .into_iter()
                .filter(|s| !s.starts_with("text \"\""))
                .collect();
            // A cut inside an ASCII run makes two runs; nothing else differs.
            if merged != whole {
                assert_eq!(merged.len(), whole.len() + 1, "cut at {cut}");
            }
        }
    }

    /// Text only: what the parser printed, as a string.
    fn printed(events: Vec<String>) -> String {
        let mut got = String::new();
        for ev in events {
            if let Some(t) = ev.strip_prefix("text ") {
                got.push_str(&t[1..t.len() - 1]);
            } else if let Some(c) = ev.strip_prefix("print ") {
                got.push(c.chars().nth(1).unwrap());
            }
        }
        got
    }

    #[test]
    fn broken_utf8_becomes_one_replacement_per_broken_sequence() {
        // The same answer `String::from_utf8_lossy` gives, except that a
        // sequence cut off by the end of input stays pending, and a stray
        // 0x80..=0x9F (a C1 control) is dropped.
        let cases: [(&[u8], &str); 10] = [
            (b"a\xffb", "a\u{FFFD}b"),
            (b"\xc3(", "\u{FFFD}("),
            (b"\xe2\x82", ""),
            (b"\xe2\x82(", "\u{FFFD}("),
            (b"\xf0\x9f\x9a(", "\u{FFFD}("),
            (b"\xed\xa0\x80z", "\u{FFFD}\u{FFFD}z"),
            (b"\xc0\xafz", "\u{FFFD}\u{FFFD}z"),
            (b"\xf4\x90\x80\x80z", "\u{FFFD}z"),
            (b"\x80\x9fz", "z"),
            (b"\xa0\xbfz", "\u{FFFD}\u{FFFD}z"),
        ];
        for (bytes, want) in cases {
            assert_eq!(printed(run(bytes)), want, "{bytes:x?}");
            assert_eq!(printed(run_bytewise(bytes)), want, "{bytes:x?} bytewise");
        }
    }

    #[test]
    fn ascii_scanners_agree() {
        let mut data = Vec::new();
        let mut x: u32 = 0x1234_5678;
        for _ in 0..4096 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            // Mostly printable, with the interesting edges mixed in.
            data.push(match x % 23 {
                0 => 0x1f,
                1 => 0x7f,
                2 => 0x80,
                3 => 0xff,
                4 => 0x00,
                5 => 0x20,
                6 => 0x7e,
                _ => 0x20 + (x >> 8) as u8 % 0x5f,
            });
        }
        for start in 0..data.len() {
            let s = &data[start..];
            let want = printable_ascii_len_scalar(s);
            assert_eq!(printable_ascii_len_swar(s), want, "swar at {start}");
            assert_eq!(printable_ascii_len(s), want, "simd at {start}");
        }
    }
}
