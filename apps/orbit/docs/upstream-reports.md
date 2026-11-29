# Reports for alacritty and vte

Differential fuzzing compares `orbit-vt` with `alacritty_terminal` 0.26.0, which
parses with `vte` 0.15.0. Where the two disagreed and the difference looked like a
defect in the oracle rather than in `orbit-vt`, it is written up here so it can be
sent to the projects that can fix it.

**Status: none of these have been filed.** Each was reproduced by running the
released crates named above. On 2026-11-11 the source behind each one was also
compared with both projects' `master` branches (`alacritty_terminal` 0.26.1-dev,
`vte` 0.15.0): the responsible code is unchanged in all thirteen. That is a reading
of the source, not a second run, so reproduce against `master` and search the
tracker before opening an issue. Each has a test in
[`apps/orbit/vt/tests/divergences.rs`](../vt/tests/divergences.rs)
that shows both behaviours.

Reproductions are given as shell `printf` arguments. Sizes are rows × columns.

## Clear defects

### 1. vte: a character after a split UTF-8 character is dropped

- **Where:** `vte` `src/lib.rs`, `advance_partial_utf8`.
- **Reproduce:** feed the parser `"\xd0"` and then `"\x86I\xda\x93"` as two separate
  `advance` calls (the text `ІIړ` with the first character cut in half).
- **Expected:** `І`, `I`, `ړ` are printed.
- **Actual:** `І` and `ړ` are printed; `I` is lost.
- **Why:** when the completed buffer holds more than one valid character followed by
  an incomplete one, the function prints the first character but returns
  `valid_bytes - old_bytes`, which skips every valid byte, not just the first
  character's.
- **Impact:** any read boundary that lands inside a multi-byte character, followed by
  an ASCII byte and another multi-byte lead, loses a character. Real output can hit
  this.

### 2. alacritty_terminal: `DCH` erases cells to the left of the cursor

- **Where:** `term/mod.rs`, `delete_chars`.
- **Reproduce:** 2 × 10: `printf '0123456789\r\033[6C\033[8P'`
- **Expected:** `012345` (only cells at and right of the cursor are deleted).
- **Actual:** `01`.
- **Why:** the count is clamped to the row's width rather than to the cells right of
  the cursor, and the final blanking starts at `columns - count`.

### 3. alacritty_terminal: `ED 1` leaves the first row when the cursor is on the second

- **Where:** `term/mod.rs`, `clear_screen`, `ClearMode::Above`.
- **Reproduce:** 4 × 10: `printf 'one\r\ntwo\r\nthree\033[2;2H\033[1J'`
- **Expected:** row 1 is cleared.
- **Actual:** row 1 still reads `one`.
- **Why:** the rows above are cleared only `if cursor.line > 1`; it should be `> 0`.

### 4. alacritty_terminal: relative cursor moves jump in origin mode

- **Where:** `term/mod.rs`, `move_up`, `move_down`, `move_down_and_cr`,
  `move_up_and_cr`, `goto_col`, which all go through `goto`.
- **Reproduce:** 10 × 20: `printf '\033[3;8r\033[?6h\033[2;5H\033[B'`
- **Expected:** the cursor moves down one row (to row 5 of the screen).
- **Actual:** it lands on row 7. `CSI G` changes the row as well as the column.
- **Why:** `goto` adds the scrolling region's offset when origin mode is on, but
  these callers pass a row that is already absolute.
- **Related:** `CSI 6 n` reports the absolute row in origin mode; xterm reports the
  row within the region.

### 5. vte: a raw `0x9C` ends a DCS string in the middle of a UTF-8 character

- **Where:** `vte` `src/lib.rs`, `advance_dcs_passthrough`.
- **Reproduce:** `printf '\033Ptmux;本\033\\ok'` (`本` is `E6 9C AC`).
- **Expected:** the string ends at `ESC \`; `ok` is printed.
- **Actual:** the string ends at the `9C` inside `本`, and the rest of the payload is
  printed as text.
- **Note:** OSC strings do not treat `0x9C` this way in the same parser, so the two
  string types are inconsistent.

### 6. alacritty_terminal: the kitty keyboard query ignores `CSI = flags u`

- **Where:** `term/mod.rs`, `report_keyboard_mode`.
- **Reproduce:** with `kitty_keyboard` enabled: `printf '\033[=5;1u\033[?u'`
- **Expected:** `CSI ? 5 u`.
- **Actual:** `CSI ? 0 u`.
- **Why:** the reply is built from the top of the mode stack, which `CSI =` does not
  touch; the mode bits themselves are set correctly.

## Smaller things, and judgement calls

These are differences from xterm or from what a user would expect, but reasonable
people may call some of them intended.

| | Reproduce | alacritty_terminal 0.26 | xterm / orbit-vt |
|---|---|---|---|
| 7 | `printf '\033[2J'` on an empty screen with no scrollback | one blank row is added to scrollback | nothing is added |
| 8 | `printf '\033[20hab\ncd'` | LNM is stored but line feed ignores it | line feed also returns the carriage |
| 9 | `printf '\033]0;build \xff done\007'` | the title becomes empty (every `;`-separated piece that is not valid UTF-8 is dropped) | the title is kept, with U+FFFD |
| 10 | `printf 'a\177\033[3b'` | nothing is repeated: DEL counts as the last printed character | `a` is repeated |
| 11 | `printf '\033[3g\033[21G\033[Z'` | the cursor stays at column 21 | it goes to the first column |
| 12 | `ICH`, `DCH` or insert mode on a row that soft-wraps | the cell carrying the "row wraps" flag is shifted along the row, so the mark can sit mid-row | the edited row stops wrapping |
| 13 | `printf '\033[9;20r'` on a 5-row screen | the scrolling region becomes empty (rows 5..5) | the request is refused |

## Not defects

For completeness, things `orbit-vt` does that the oracle simply does not implement,
which the fuzzer also reported as differences: DECSTR, modes 47 and 1047, DECRQSS,
`CSI ? 5 W`, OSC 7, OSC 9;4, OSC 133, and reporting mode 2026 as set while a
synchronized update is open.
