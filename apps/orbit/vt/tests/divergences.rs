//! Where orbit-vt and its oracle part ways, on purpose.
//!
//! The differential tests run orbit-vt with `strict_oracle`, which copies
//! `alacritty_terminal` 0.26 (and the `vte` 0.15 parser under it) exactly.
//! Every test here feeds one input to orbit-vt in both modes: the strict
//! result documents what the oracle does, the default result is what Orbit
//! ships. Most were found by the fuzzer.

use orbit_vt::{Config, Event, Flags, Mode, Osc52, ShellEvent, Status, Term};

fn term(strict: bool, lines: usize, cols: usize) -> Term {
    Term::new(
        Config {
            strict_oracle: strict,
            kitty_keyboard: true,
            osc52: Osc52::CopyPaste,
            ..Config::default()
        },
        lines,
        cols,
    )
}

fn both(lines: usize, cols: usize, input: &[u8]) -> (Term, Term) {
    let (mut ours, mut oracle) = (term(false, lines, cols), term(true, lines, cols));
    ours.advance(input);
    oracle.advance(input);
    (ours, oracle)
}

fn row(t: &Term, line: i32) -> String {
    t.grid()[line]
        .iter()
        .map(|c| c.c)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn screen(t: &Term) -> Vec<String> {
    (0..t.lines() as i32).map(|l| row(t, l)).collect()
}

fn replies(t: &mut Term) -> Vec<String> {
    t.take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::PtyWrite(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn cursor(t: &Term) -> (usize, usize) {
    (t.cursor().line, t.cursor().col)
}

#[test]
fn relative_moves_in_origin_mode_do_not_jump() {
    // Region rows 3..=8, origin mode, cursor to region row 2, then down 1.
    // The oracle adds the region's offset a second time.
    let (ours, oracle) = both(10, 20, b"\x1b[3;8r\x1b[?6h\x1b[2;5H\x1b[B");
    assert_eq!(cursor(&ours), (4, 4));
    assert_eq!(cursor(&oracle), (6, 4));

    // Up stops at the region's top instead of leaving it.
    let (ours, _) = both(10, 20, b"\x1b[3;8r\x1b[?6h\x1b[2;5H\x1b[9A");
    assert_eq!(cursor(&ours), (2, 4));

    // A column move does not change the row at all.
    let (ours, oracle) = both(10, 20, b"\x1b[3;8r\x1b[?6h\x1b[2;5H\x1b[9G");
    assert_eq!(cursor(&ours), (3, 8));
    assert_eq!(cursor(&oracle), (5, 8));
}

#[test]
fn cursor_position_report_is_relative_in_origin_mode() {
    let (mut ours, mut oracle) = both(10, 20, b"\x1b[3;8r\x1b[?6h\x1b[2;5H\x1b[6n");
    assert_eq!(replies(&mut ours), ["\x1b[2;5R"]);
    assert_eq!(replies(&mut oracle), ["\x1b[4;5R"]);
}

#[test]
fn delete_characters_never_reaches_left_of_the_cursor() {
    // Ten columns, cursor on column 6, delete 8: only what is at and right
    // of the cursor may go. The oracle clamps the count to the row's width
    // and wipes columns 2..5 too.
    let (ours, oracle) = both(2, 10, b"0123456789\r\x1b[6C\x1b[8P");
    assert_eq!(row(&ours, 0), "012345");
    assert_eq!(row(&oracle, 0), "01");
}

#[test]
fn erase_above_clears_the_first_row_from_the_second() {
    let (ours, oracle) = both(4, 10, b"one\r\ntwo\r\nthree\x1b[2;2H\x1b[1J");
    assert_eq!(screen(&ours), ["", "  o", "three", ""]);
    assert_eq!(screen(&oracle), ["one", "  o", "three", ""]);
}

#[test]
fn line_feed_new_line_mode_works() {
    let (ours, oracle) = both(4, 10, b"\x1b[20hab\ncd");
    assert_eq!(screen(&ours)[..2], ["ab", "cd"]);
    assert_eq!(screen(&oracle)[..2], ["ab", "  cd"]);
}

#[test]
fn clearing_an_empty_screen_adds_no_history() {
    let (ours, oracle) = both(4, 10, b"\x1b[2J");
    assert_eq!(ours.history(), 0);
    assert_eq!(oracle.history(), 1);
}

#[test]
fn clearing_keeps_a_hyperlinked_blank() {
    // A blank cell under a hyperlink is content: it scrolls into history
    // with the rest. The oracle sees an empty row and drops it.
    let (ours, oracle) = both(4, 10, b"x\r\n\x1b]8;;http://a\x07 \x1b]8;;\x07\x1b[2J");
    assert_eq!(ours.history(), 2);
    assert_eq!(oracle.history(), 1);
}

#[test]
fn kitty_keyboard_query_reports_the_flags_in_effect() {
    let (mut ours, mut oracle) = both(4, 10, b"\x1b[=5;1u\x1b[?u");
    assert_eq!(replies(&mut ours), ["\x1b[?5u"]);
    assert_eq!(replies(&mut oracle), ["\x1b[?0u"]);
}

#[test]
fn a_utf8_payload_does_not_end_a_device_control_string() {
    // 本 is E6 9C AC. The oracle takes the 9C for a string terminator and
    // prints the rest of the payload as text.
    let input = "\x1bPtmux;本\x1b\\ok".as_bytes();
    let (ours, oracle) = both(2, 20, input);
    assert_eq!(row(&ours, 0), "ok");
    assert_eq!(row(&oracle, 0), "\u{FFFD}ok");
}

#[test]
fn a_character_after_a_split_one_survives() {
    // "ІIړ" arriving with the first character cut in half. The oracle
    // prints it, then skips the `I` that followed.
    let bytes = "ІIړ".as_bytes();
    let (mut ours, mut oracle) = (term(false, 2, 10), term(true, 2, 10));
    for t in [&mut ours, &mut oracle] {
        t.advance(&bytes[..1]);
        t.advance(&bytes[1..]);
    }
    assert_eq!(row(&ours, 0), "ІIړ");
    assert_eq!(row(&oracle, 0), "Іړ");
}

#[test]
fn a_title_with_broken_utf8_keeps_what_it_can() {
    let (mut ours, mut oracle) = both(2, 10, b"\x1b]0;build \xff done\x07");
    let title = |t: &mut Term| {
        t.take_events().into_iter().find_map(|e| match e {
            Event::Title(s) => Some(s),
            _ => None,
        })
    };
    assert_eq!(title(&mut ours).as_deref(), Some("build \u{FFFD} done"));
    assert_eq!(title(&mut oracle).as_deref(), Some(""));
}

#[test]
fn repeat_ignores_a_delete_in_between() {
    let (ours, oracle) = both(2, 10, b"a\x7f\x1b[3b");
    assert_eq!(row(&ours, 0), "aaaa");
    assert_eq!(row(&oracle, 0), "a");
}

#[test]
fn combining_marks_are_capped_per_cell() {
    // 65535 repeats of a combining mark: the oracle stores every one.
    let (ours, _) = both(2, 10, "e\u{301}\x1b[65535b".as_bytes());
    assert_eq!(ours.zerowidth(&ours.grid()[0][0]).len(), 32);
}

#[test]
fn an_unusable_scrolling_region_is_refused() {
    // Top margin below the screen: the oracle ends up with an empty region.
    let (ours, oracle) = both(5, 10, b"\x1b[9;20r");
    assert_eq!(ours.scroll_region(), 0..5);
    assert_eq!(oracle.scroll_region(), 5..5);
}

#[test]
fn editing_a_wrapped_row_clears_its_wrap_mark() {
    // "abcdefg" on five columns wraps row 0 into row 1. Deleting two cells at
    // its start shifts the row left. orbit-vt drops the wrap mark from the
    // shifted cells, so the row ends there; the oracle carries the mark along
    // to column 2, the middle of the row.
    let wrapped = |t: &Term| -> Vec<usize> {
        (0..t.cols())
            .filter(|&c| t.grid()[0][c].flags.contains(Flags::WRAPLINE))
            .collect()
    };
    let (ours, oracle) = both(3, 5, b"abcdefg\x1b[H\x1b[2P");
    assert_eq!(row(&ours, 0), "cde");
    assert_eq!(row(&oracle, 0), "cde");
    assert_eq!(wrapped(&ours), Vec::<usize>::new());
    assert_eq!(wrapped(&oracle), [2]);

    // Inserting does the same in the other direction.
    let (ours, _) = both(3, 5, b"abcdefg\x1b[H\x1b[2@");
    assert_eq!(wrapped(&ours), Vec::<usize>::new());
}

#[test]
fn back_tab_with_no_stop_goes_to_the_first_column() {
    let (ours, oracle) = both(2, 40, b"\x1b[3g\x1b[21G\x1b[Z");
    assert_eq!(cursor(&ours), (0, 0));
    assert_eq!(cursor(&oracle), (0, 20));
}

// ── things only orbit-vt understands ─────────────────────────────────────

#[test]
fn soft_reset() {
    let (ours, oracle) = both(5, 10, b"\x1b[2;4r\x1b[?6h\x1b[4h\x1b[1;31m\x1b[!p");
    assert_eq!(ours.scroll_region(), 0..5);
    assert!(!ours.mode().intersects(Mode::ORIGIN | Mode::INSERT));
    assert!(ours.cursor().template.flags.is_empty());
    assert!(oracle.mode().contains(Mode::ORIGIN));
}

#[test]
fn the_older_alternate_screen_modes() {
    for mode in ["47", "1047"] {
        let (ours, oracle) = both(3, 10, format!("main\x1b[?{mode}halt").as_bytes());
        assert!(ours.mode().contains(Mode::ALT_SCREEN));
        assert_eq!(row(&ours, 0), "    alt");
        assert!(!oracle.mode().contains(Mode::ALT_SCREEN));
    }
}

#[test]
fn tab_stops_can_be_reset() {
    let (ours, oracle) = both(2, 40, b"\x1b[3g\x1b[?5W\t");
    assert_eq!(cursor(&ours), (0, 8));
    assert_eq!(cursor(&oracle), (0, 39));
}

#[test]
fn synchronized_updates_are_visible_as_a_mode() {
    let (mut ours, mut oracle) = both(2, 10, b"\x1b[?2026h\x1b[?2026$p");
    assert!(ours.mode().contains(Mode::SYNC_UPDATE));
    assert_eq!(replies(&mut ours), ["\x1b[?2026;1$y"]);
    assert_eq!(replies(&mut oracle), ["\x1b[?2026;2$y"]);
}

#[test]
fn settings_can_be_asked_for() {
    let (mut ours, mut oracle) = both(5, 10, b"\x1b[2;4r\x1bP$qr\x1b\\\x1b[4 q\x1bP$q q\x1b\\");
    assert_eq!(
        replies(&mut ours),
        ["\x1bP1$r2;4r\x1b\\", "\x1bP1$r4 q\x1b\\"]
    );
    assert!(replies(&mut oracle).is_empty());
}

#[test]
fn shell_integration_is_part_of_the_engine() {
    let input = b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;3\x07\
                  \x1b]133;A\x07$ \x1b]133;B\x07\x1b]7;file://host/tmp/a%20b\x07\x1b]9;4;1;42\x07";
    let (mut ours, mut oracle) = both(6, 20, input);

    let shell: Vec<ShellEvent> = ours
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Shell(s) => Some(s),
            _ => None,
        })
        .collect();
    assert!(matches!(
        shell[..],
        [
            ShellEvent::PromptStart,
            ShellEvent::PromptEnd,
            ShellEvent::CommandStart,
            ShellEvent::CommandEnd {
                status: Status::Failed(3),
                ..
            },
            ShellEvent::PromptStart,
            ShellEvent::PromptEnd,
            ShellEvent::Cwd(Some(_)),
            ShellEvent::Progress(Some(orbit_vt::Progress::Percent(42))),
        ]
    ));
    assert_eq!(shell[6], ShellEvent::Cwd(Some("/tmp/a b".into())));

    // Each prompt left a mark on its last cell; the second one knows how
    // the command before it ended.
    let marks = ours.marks_in(0, 5);
    assert_eq!(marks.len(), 2);
    assert_eq!((marks[0].0, marks[0].1.prev), (0, Status::Unknown));
    assert_eq!((marks[1].0, marks[1].1.prev), (2, Status::Failed(3)));
    assert_eq!(ours.mark_at(2).unwrap().0, 0);

    assert!(oracle
        .take_events()
        .iter()
        .all(|e| !matches!(e, Event::Shell(_))));
    assert!(oracle.marks_in(0, 5).is_empty());
}
