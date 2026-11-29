# orbit-vt

The terminal engine inside [Orbit](../README.md). Bytes from a program go in; a
grid of cells, a cursor, modes and a queue of events for the host come out.

No UI, no I/O, no threads, **no dependencies**. It builds for Windows, macOS, Linux
and WebAssembly from the same source, and the [playground](../site) runs it in a
browser tab.

```rust
use orbit_vt::{Config, Term};

let mut term = Term::new(Config::default(), 24, 80);
term.advance(b"\x1b[1;32mhello\x1b[0m, world\r\n");

assert_eq!(term.grid()[0][0].c, 'h');
assert_eq!(term.cursor().line, 1);
for event in term.take_events() {
    // replies to send back, a title, the bell, a finished command…
}
```

## What is in it

| | |
|---|---|
| **Parser** | A DEC-compatible escape sequence state machine. Runs of printable ASCII are found 16 bytes at a time (SSE2, NEON, or 8 at a time in a `u64` elsewhere) and handed over whole. UTF-8 is decoded in the parser, with broken input replaced the way the Unicode standard recommends. |
| **Cells** | 16 bytes, `Copy`, no pointers: character, foreground, background, flags, and a 16-bit handle. What a cell rarely has (combining marks, a hyperlink, an underline colour, a prompt mark) is interned in a side table, collected when nothing points at it. |
| **Grid** | Scrollback and screen as one deque of rows. A row remembers how much of it is in use, so erasing and scrolling a mostly empty row touch only the used part. |
| **Reflow** | On resize, lines are re-wrapped: wide characters never split, the cursor stays on its text, and the row at the top of the screen stays at the top when it can. |
| **Terminal** | Cursor movement, erasing, insert/delete, scrolling regions, the alternate screen, tab stops, character sets, 16/256/24-bit colour, five underline styles, OSC 8 hyperlinks, OSC 4/10/11/12 colours, OSC 52 clipboard, titles and the title stack, device status and mode reports, DECRQSS, synchronized updates (2026), bracketed paste, mouse and focus modes, the kitty keyboard protocol's flag stack. |
| **Shell integration** | OSC 133 prompt and command marks, OSC 7 working directory and OSC 9;4 progress are understood by the engine. A prompt's mark is stored on its last visible character, so it scrolls, re-wraps and gets erased with the text, and it survives the text being sent again unchanged (which is what Windows' console host does to the whole screen on every resize). |
| **Selection** | By cell, word, line or rectangle, following text as it scrolls, with text extraction that joins soft-wrapped rows. |
| **Search** | Literal search over logical lines, so a match can span a soft wrap. |

## How it is checked

A terminal has thousands of small behaviours and no specification that covers them
all. orbit-vt is tested against an engine that has been right for years,
[`alacritty_terminal`](https://crates.io/crates/alacritty_terminal), which is a
dev-dependency used as an oracle and nothing else.

**Differential fuzzing** ([`tests/differential.rs`](tests/differential.rs)). A
generator produces byte streams: text in several scripts, every escape sequence
either engine understands, and plain garbage including invalid UTF-8. Both engines
are fed the same bytes and must end on identical screens: every cell of the screen
and scrollback (character, colours, flags, combining marks, hyperlink, underline
colour), the cursor, the modes, and every reply they sent. A disagreement is shrunk
to a minimal input and printed.

This comparison runs orbit-vt with `Config::strict_oracle`, a hidden switch that
makes it copy the oracle's known bugs, so that no input has to be excluded.
**That is a compatibility mode, not what Orbit ships.**

**Invariant fuzzing** ([`tests/invariants.rs`](tests/invariants.rs)). The shipping
mode gets the same generated streams with resizes mixed in, and after each one
`Term::validate()` checks everything that must hold regardless of input. A second
test resizes a transcript through random sizes and requires that not one character
is lost or reordered.

**Divergences** ([`tests/divergences.rs`](tests/divergences.rs)). Every place the
two modes differ has a test that feeds one input to both and states what each does.

**Behaviour** ([`tests/behavior.rs`](tests/behavior.rs)). What the right answer is,
sequence by sequence, checked by reading the screen.

**Widths**. The character width tables are generated from the `unicode-width`
crate and compared against it for every Unicode scalar value on each test run.

```sh
cargo test -p orbit-vt --release                       # everything, 20,000 to 60,000 cases per fuzzer
ORBIT_FUZZ_CASES=5000000 cargo test -p orbit-vt --release --test differential
ORBIT_FUZZ_SEED=12345    cargo test -p orbit-vt --release --test differential   # replay one case
```

### Where the two engines differ

Places where orbit-vt deliberately does something different from `alacritty_terminal`
0.26 and the `vte` 0.15 parser under it, each reduced by the fuzzer to a few bytes.
Most are small and a few are judgement calls. orbit-vt reproduces the left-hand
column only in strict mode. They are written up for both projects in
[`docs/upstream-reports.md`](../docs/upstream-reports.md): the right place for a
fix is upstream.

| Input | alacritty_terminal 0.26 | orbit-vt |
|---|---|---|
| `CSI n P` near the right edge | erases cells to the left of the cursor | deletes only at and right of the cursor |
| `CSI 1 J` on the second row | does not clear the first row | clears it |
| `CSI A/B/E/F/G` in origin mode | adds the region offset twice | moves by what was asked |
| `CSI 6 n` in origin mode | reports the absolute row | reports the row within the region |
| A UTF-8 character split across two reads | prints it, then drops the next character | prints both |
| `DCS` carrying UTF-8 such as 本 | ends the string at byte `9C` | ends it at the terminator |
| `CSI = 5 u` then `CSI ? u` | reports keyboard flags 0 | reports 5 |
| `CSI 2 J` on an empty screen | adds a blank line to scrollback | adds nothing |
| `CSI 20 h` then LF | ignores the mode | returns the carriage too |
| A title containing an invalid byte | discards the whole title | keeps it, with U+FFFD |
| `DEL` then `CSI n b` | repeats nothing | repeats the last printed character |
| `CSI Z` with no tab stop to the left | stays put | goes to the first column |
| Insert/delete on a wrapped row | the wrap mark travels mid-row | the edited row stops wrapping |
| `CSI 9;20r` on a 5-row screen | the scrolling region becomes empty | the request is refused |

orbit-vt also understands things the oracle does not: DECSTR, modes 47 and 1047,
DECRQSS, `CSI ? 5 W`, OSC 7, OSC 9;4 and OSC 133.

## How fast it is

The same generated bytes through both engines, 64 MiB per workload, 50×160 grid,
10,000 rows of scrollback, best of seven runs. No rendering, no PTY.

| workload | orbit-vt | alacritty_terminal | ratio |
|---|---:|---:|---:|
| plain text | 387 MiB/s | 129 MiB/s | 3.0× |
| long lines (wrapping) | 542 MiB/s | 153 MiB/s | 3.5× |
| coloured output | 268 MiB/s | 142 MiB/s | 1.9× |
| unicode text | 162 MiB/s | 119 MiB/s | 1.4× |
| full-screen repaint | 369 MiB/s | 236 MiB/s | 1.6× |
| scrolling region | 418 MiB/s | 118 MiB/s | 3.5× |

Intel Core Ultra 7 255H, Windows 11, Rust 1.100, measured at 0.2.0. Numbers move by a few percent
between runs. Run it yourself:

```sh
cargo run -p orbit-vt --release --example bench
```

A cell is 16 bytes here and 24 in `alacritty_terminal`, so the same scrollback
takes a third less memory.

## Limits

- Combining marks are capped at 32 per cell.
- Grapheme clusters are not merged: an emoji joined with ZWJ takes the cells of its
  parts, as in most terminals today.
- At most 65,535 distinct "extras" (links, mark stacks, prompt marks) can be alive
  at once; past that, new ones are dropped while the text is kept.
- No image protocols.
