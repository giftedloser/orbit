//! What the terminal does, sequence by sequence, checked by reading the
//! screen. The differential tests prove agreement with another engine; these
//! say what the right answer is.

use orbit_vt::{
    Color, Config, Event, Flags, Mode, Point, Rgb, Scroll, Selection, SelectionType, Side, Term,
};

fn term(lines: usize, cols: usize) -> Term {
    Term::new(
        Config {
            scrollback: 100,
            ..Config::default()
        },
        lines,
        cols,
    )
}

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut t = term(lines, cols);
    t.advance(input.as_bytes());
    t
}

fn row(t: &Term, line: i32) -> String {
    t.grid()[line]
        .iter()
        .filter(|c| !c.flags.intersects(Flags::SPACERS))
        .map(|c| c.c)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn screen(t: &Term) -> Vec<String> {
    (0..t.lines() as i32).map(|l| row(t, l)).collect()
}

fn all(t: &Term) -> Vec<String> {
    (t.grid().topmost()..t.lines() as i32)
        .map(|l| row(t, l))
        .collect()
}

fn cursor(t: &Term) -> (usize, usize) {
    (t.cursor().line, t.cursor().col)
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

#[test]
fn kitty_flag_changes_survive_nested_programs_and_screen_switches() {
    let mut t = Term::new(
        Config {
            kitty_keyboard: true,
            ..Config::default()
        },
        4,
        10,
    );
    // A shell sets its mode, a nested program pushes another, then exits.
    t.advance(b"\x1b[=1u\x1b[>4u\x1b[<u\x1b[?u");
    assert_eq!(replies(&mut t), ["\x1b[?1u"]);

    // Changing the current stack entry must also survive a later push/pop.
    t.advance(b"\x1b[>1u\x1b[=2;2u\x1b[>4u\x1b[<u\x1b[?u");
    assert_eq!(replies(&mut t), ["\x1b[?3u"]);

    // Main and alternate screens keep independent current modes.
    t.advance(b"\x1b[?1049h\x1b[?u\x1b[=8u\x1b[?1049l\x1b[?u\x1b[?1049h\x1b[?u");
    assert_eq!(replies(&mut t), ["\x1b[?0u", "\x1b[?3u", "\x1b[?8u"]);
}

#[test]
fn invalid_hex_color_lengths_are_ignored() {
    let mut t = term(2, 10);
    for length in [51, 0, 1, 2, 4, 5, 7, 8, 10, 11, 13, 48, 300] {
        let input = format!("\x1b]10;#{}\x07", "0".repeat(length));
        t.advance(input.as_bytes());
        assert!(t.colors().iter().all(Option::is_none), "length {length}");
    }
}

// ── writing ──────────────────────────────────────────────────────────────

#[test]
fn text_wraps_at_the_right_edge_and_remembers_it() {
    let t = fed(3, 5, "abcdefg");
    assert_eq!(screen(&t), ["abcde", "fg", ""]);
    assert!(t.grid()[0].wraps());
    assert!(!t.grid()[1].wraps());
    assert_eq!(cursor(&t), (1, 2));
}

#[test]
fn the_cursor_waits_at_the_edge_before_wrapping() {
    // Five characters in five columns: still on the first row. xterm calls
    // this the "last column flag".
    let mut t = fed(3, 5, "abcde");
    assert_eq!(cursor(&t), (0, 4));
    assert!(t.cursor().pending_wrap);
    // A carriage return there stays on the row.
    t.advance(b"\rX");
    assert_eq!(screen(&t)[0], "Xbcde");
}

#[test]
fn autowrap_can_be_turned_off() {
    let t = fed(3, 5, "\x1b[?7labcdefgh");
    assert_eq!(screen(&t), ["abcdh", "", ""]);
}

#[test]
fn output_past_the_bottom_scrolls_into_history() {
    let t = fed(3, 5, "1\r\n2\r\n3\r\n4\r\n5");
    assert_eq!(screen(&t), ["3", "4", "5"]);
    assert_eq!(all(&t), ["1", "2", "3", "4", "5"]);
    assert_eq!(t.history(), 2);
    assert_eq!(t.scrolled(), 2);
}

#[test]
fn wide_characters_take_two_cells() {
    let t = fed(2, 10, "a世b");
    let r = &t.grid()[0];
    assert_eq!((r[0].c, r[1].c, r[3].c), ('a', '世', 'b'));
    assert!(r[1].flags.contains(Flags::WIDE));
    assert!(r[2].flags.contains(Flags::WIDE_SPACER));
    assert_eq!(cursor(&t), (0, 4));
}

#[test]
fn a_wide_character_that_does_not_fit_moves_down_whole() {
    let t = fed(2, 5, "abcd世");
    assert!(t.grid()[0][4].flags.contains(Flags::LEADING_SPACER));
    assert!(t.grid()[0].wraps());
    assert_eq!(t.grid()[1][0].c, '世');
}

#[test]
fn overwriting_half_a_wide_character_erases_the_other_half() {
    let mut t = fed(2, 10, "世界");
    t.advance(b"\r\x1b[Cx");
    // 'x' landed on the second half of 世: the first half is gone too.
    let r = &t.grid()[0];
    assert_eq!((r[0].c, r[1].c), (' ', 'x'));
    assert!(!r[0].flags.contains(Flags::WIDE));
    assert_eq!(r[2].c, '界');
}

#[test]
fn combining_marks_join_the_character_before_them() {
    let t = fed(2, 10, "e\u{301}x");
    assert_eq!(t.grid()[0][0].c, 'e');
    assert_eq!(t.zerowidth(&t.grid()[0][0]), ['\u{301}']);
    assert_eq!(t.grid()[0][1].c, 'x');
}

#[test]
fn insert_mode_pushes_text_right() {
    let t = fed(2, 6, "abcdef\r\x1b[4hXY");
    assert_eq!(screen(&t)[0], "XYabcd");
}

#[test]
fn line_drawing_charset() {
    let t = fed(2, 10, "\x1b(0lqk\x1b(Blqk");
    assert_eq!(screen(&t)[0], "┌─┐lqk");
}

#[test]
fn shift_out_selects_the_second_charset() {
    let t = fed(2, 10, "\x1b)0a\x0ea\x0fa");
    assert_eq!(screen(&t)[0], "a▒a");
}

#[test]
fn repeat() {
    let t = fed(2, 10, "ab\x1b[3b");
    assert_eq!(screen(&t)[0], "abbbb");
}

// ── moving ───────────────────────────────────────────────────────────────

#[test]
fn cursor_addressing_is_one_based_and_clamped() {
    let mut t = term(5, 10);
    t.advance(b"\x1b[3;4H");
    assert_eq!(cursor(&t), (2, 3));
    t.advance(b"\x1b[99;99H");
    assert_eq!(cursor(&t), (4, 9));
    t.advance(b"\x1b[H");
    assert_eq!(cursor(&t), (0, 0));
    t.advance(b"\x1b[2B\x1b[3C\x1b[A\x1b[D");
    assert_eq!(cursor(&t), (1, 2));
}

#[test]
fn tabs_stop_every_eight_columns_until_told_otherwise() {
    let mut t = term(2, 40);
    t.advance(b"\t");
    assert_eq!(cursor(&t).1, 8);
    t.advance(b"a\t");
    assert_eq!(cursor(&t).1, 16);
    // Set one at 20, clear the rest.
    t.advance(b"\x1b[3g\x1b[21G\x1bH\r\t");
    assert_eq!(cursor(&t).1, 20);
    t.advance(b"\x1b[Z");
    assert_eq!(cursor(&t).1, 0);
}

#[test]
fn a_tab_is_remembered_for_copying() {
    let t = fed(2, 20, "a\tb");
    assert_eq!(
        t.bounds_to_string(Point::new(0, 0), Point::new(0, 19)),
        "a\tb"
    );
}

#[test]
fn save_and_restore_cursor_keeps_attributes() {
    let mut t = term(5, 10);
    t.advance(b"\x1b[2;3H\x1b[31m\x1b7\x1b[H\x1b[0m\x1b8x");
    assert_eq!(t.grid()[1][2].c, 'x');
    assert_eq!(t.grid()[1][2].fg, Color::Indexed(1));
}

// ── scrolling ────────────────────────────────────────────────────────────

#[test]
fn a_scrolling_region_leaves_the_rest_alone() {
    let mut t = fed(5, 10, "top\r\na\r\nb\r\nc\r\nstatus");
    t.advance(b"\x1b[2;4r\x1b[4;1H\n");
    assert_eq!(screen(&t), ["top", "b", "c", "", "status"]);
    // Nothing from inside a region that starts below the top is kept.
    assert_eq!(t.history(), 0);
}

#[test]
fn reverse_index_scrolls_down_at_the_top() {
    let t = fed(3, 10, "a\r\nb\r\nc\x1b[H\x1bM");
    assert_eq!(screen(&t), ["", "a", "b"]);
}

#[test]
fn insert_and_delete_lines() {
    let mut t = fed(4, 10, "a\r\nb\r\nc\r\nd");
    t.advance(b"\x1b[2;1H\x1b[L");
    assert_eq!(screen(&t), ["a", "", "b", "c"]);
    t.advance(b"\x1b[2M");
    assert_eq!(screen(&t), ["a", "c", "", ""]);
}

#[test]
fn scroll_up_and_down_by_count() {
    let mut t = fed(4, 10, "a\r\nb\r\nc\r\nd");
    t.advance(b"\x1b[2S");
    assert_eq!(screen(&t), ["c", "d", "", ""]);
    t.advance(b"\x1b[T");
    assert_eq!(screen(&t), ["", "c", "d", ""]);
}

// ── erasing ──────────────────────────────────────────────────────────────

#[test]
fn erase_in_line() {
    let mut t = fed(2, 10, "0123456789");
    t.advance(b"\x1b[5G\x1b[K");
    assert_eq!(screen(&t)[0], "0123");
    t.advance(b"\x1b[3G\x1b[1K");
    assert_eq!(screen(&t)[0], "   3");
    t.advance(b"\x1b[2K");
    assert_eq!(screen(&t)[0], "");
}

#[test]
fn erased_cells_take_the_current_background() {
    let t = fed(2, 5, "\x1b[44m\x1b[2K");
    assert!(t.grid()[0].iter().all(|c| c.bg == Color::Indexed(4)));
}

#[test]
fn insert_delete_and_erase_characters() {
    let mut t = fed(2, 8, "abcdefgh");
    t.advance(b"\x1b[3G\x1b[2@");
    assert_eq!(screen(&t)[0], "ab  cdef");
    t.advance(b"\x1b[2P");
    assert_eq!(screen(&t)[0], "abcdef");
    t.advance(b"\x1b[2X");
    assert_eq!(screen(&t)[0], "ab  ef");
}

#[test]
fn clearing_the_screen_keeps_what_was_on_it_in_scrollback() {
    let mut t = fed(4, 10, "one\r\ntwo\r\n");
    t.advance(b"\x1b[2J");
    assert_eq!(screen(&t), ["", "", "", ""]);
    assert_eq!(all(&t)[..2], ["one", "two"]);
    // And `clear`'s other half drops it for good.
    t.advance(b"\x1b[3J");
    assert_eq!(t.history(), 0);
}

// ── the alternate screen ─────────────────────────────────────────────────

#[test]
fn the_alternate_screen_comes_and_goes_without_a_trace() {
    let mut t = fed(3, 10, "shell\r\n$ ");
    t.advance(b"\x1b[?1049h\x1b[2J\x1b[Hfull screen\r\nprogram\r\nx\r\ny\r\nz");
    assert!(t.mode().contains(Mode::ALT_SCREEN));
    assert_eq!(t.history(), 0);
    t.advance(b"\x1b[?1049l");
    assert_eq!(screen(&t), ["shell", "$", ""]);
    assert_eq!(cursor(&t), (1, 2));
}

// ── colours and attributes ───────────────────────────────────────────────

#[test]
fn sgr_colours_in_every_spelling() {
    let t = fed(
        2,
        20,
        "\x1b[31ma\x1b[92mb\x1b[38;5;200mc\x1b[38;2;1;2;3md\x1b[38:2:4:5:6me\x1b[38:2::7:8:9mf\x1b[39mg",
    );
    let fg: Vec<Color> = t.grid()[0][..7].iter().map(|c| c.fg).collect();
    assert_eq!(
        fg,
        [
            Color::Indexed(1),
            Color::Indexed(10),
            Color::Indexed(200),
            Color::Rgb(Rgb::new(1, 2, 3)),
            Color::Rgb(Rgb::new(4, 5, 6)),
            Color::Rgb(Rgb::new(7, 8, 9)),
            Color::Default,
        ]
    );
}

#[test]
fn sgr_attributes_set_and_clear() {
    let t = fed(
        2,
        20,
        "\x1b[1;3;4;7;9ma\x1b[22;23;24;27;29mb\x1b[4:3mc\x1b[21md\x1b[0me",
    );
    let f: Vec<Flags> = t.grid()[0][..5].iter().map(|c| c.flags).collect();
    assert_eq!(
        f[0],
        Flags::BOLD | Flags::ITALIC | Flags::UNDERLINE | Flags::INVERSE | Flags::STRIKEOUT
    );
    assert_eq!(f[1], Flags::empty());
    assert_eq!(f[2], Flags::UNDERCURL);
    assert_eq!(f[3], Flags::UNDERCURL);
    assert_eq!(f[4], Flags::empty());
}

#[test]
fn underline_colour() {
    let t = fed(2, 10, "\x1b[4;58;5;9ma\x1b[59mb");
    assert_eq!(t.underline_color(&t.grid()[0][0]), Some(Color::Indexed(9)));
    assert_eq!(t.underline_color(&t.grid()[0][1]), None);
}

#[test]
fn hyperlinks_cover_what_is_written_under_them() {
    let t = fed(
        2,
        30,
        "\x1b]8;id=a;https://orbit.dev\x1b\\link\x1b]8;;\x1b\\ plain",
    );
    let link = t.hyperlink(&t.grid()[0][0]).unwrap();
    assert_eq!(
        (link.uri.as_str(), link.id.as_deref()),
        ("https://orbit.dev", Some("a"))
    );
    assert!(t.hyperlink(&t.grid()[0][3]).is_some());
    assert!(t.hyperlink(&t.grid()[0][4]).is_none());
    // Four cells, one stored link.
    assert_eq!(t.extras().len(), 2);
}

#[test]
fn palette_overrides_and_queries() {
    let mut t = fed(
        2,
        10,
        "\x1b]4;1;#ff8000\x07\x1b]11;rgb:10/20/30\x07\x1b]10;?\x07",
    );
    assert_eq!(t.colors()[1], Some(Rgb::new(0xff, 0x80, 0)));
    assert_eq!(
        t.colors()[orbit_vt::COLOR_BACKGROUND],
        Some(Rgb::new(0x10, 0x20, 0x30))
    );
    let events = t.take_events();
    assert!(matches!(
        &events[..],
        [Event::ColorRequest { index: 256, prefix, terminator: "\x07" }] if prefix == "10"
    ));
    assert_eq!(
        orbit_vt::color_reply("10", Rgb::new(1, 2, 3), "\x07"),
        "\x1b]10;rgb:0101/0202/0303\x07"
    );
    t.advance(b"\x1b]104\x07");
    assert_eq!(t.colors()[1], None);
}

// ── talking back ─────────────────────────────────────────────────────────

#[test]
fn queries_are_answered() {
    let mut t = fed(
        5,
        10,
        "\x1b[3;4H\x1b[6n\x1b[5n\x1b[c\x1b[18t\x1b[?7$p\x1b[?1$p\x1b[?9999$p",
    );
    assert_eq!(
        replies(&mut t),
        [
            "\x1b[3;4R",
            "\x1b[0n",
            "\x1b[?6c",
            "\x1b[8;5;10t",
            "\x1b[?7;1$y",
            "\x1b[?1;2$y",
            "\x1b[?9999;0$y",
        ]
    );
}

#[test]
fn titles_are_set_stacked_and_restored() {
    let mut t = fed(2, 10, "\x1b]0;one\x07\x1b[22t\x1b]2;two\x07\x1b[23t");
    assert_eq!(t.title(), Some("one"));
    let titles: Vec<String> = t
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Title(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["one", "two", "one"]);
}

#[test]
fn clipboard_writes_are_allowed_and_reads_are_not_by_default() {
    let mut t = fed(2, 10, "\x1b]52;c;aGk=\x07\x1b]52;c;?\x07");
    assert_eq!(t.take_events(), [Event::ClipboardStore("hi".into())]);
}

#[test]
fn bell() {
    let mut t = fed(2, 10, "\x07");
    assert_eq!(t.take_events(), [Event::Bell]);
}

#[test]
fn a_full_reset_forgets_everything() {
    let t = fed(3, 10, "a\r\nb\r\nc\r\nd\x1b[?1049h\x1b[31m\x1b[2;3r\x1bc");
    assert_eq!(t.history(), 0);
    assert_eq!(screen(&t), ["", "", ""]);
    assert_eq!(t.mode(), Mode::DEFAULT);
    assert_eq!(t.scroll_region(), 0..3);
    assert_eq!(t.cursor().template.fg, Color::Default);
}

// ── selection and copying ────────────────────────────────────────────────

fn select(t: &mut Term, ty: SelectionType, a: (i32, usize, Side), b: (i32, usize, Side)) {
    let mut sel = Selection::new(ty, Point::new(a.0, a.1), a.2);
    sel.update(Point::new(b.0, b.1), b.2);
    t.selection = Some(sel);
}

#[test]
fn a_click_selects_nothing_and_a_drag_selects_cells() {
    let mut t = fed(2, 20, "hello world");
    select(
        &mut t,
        SelectionType::Simple,
        (0, 2, Side::Left),
        (0, 2, Side::Left),
    );
    assert_eq!(t.selection_to_string(), None);
    select(
        &mut t,
        SelectionType::Simple,
        (0, 0, Side::Left),
        (0, 4, Side::Right),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("hello"));
    // Half cells at either end don't count.
    select(
        &mut t,
        SelectionType::Simple,
        (0, 0, Side::Right),
        (0, 4, Side::Left),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("ell"));
    // Dragging backwards is the same selection.
    select(
        &mut t,
        SelectionType::Simple,
        (0, 4, Side::Right),
        (0, 0, Side::Left),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("hello"));
}

#[test]
fn copying_joins_wrapped_rows_and_trims_line_ends() {
    let mut t = fed(4, 5, "abcdefgh\r\nxy   \r\nz");
    select(
        &mut t,
        SelectionType::Simple,
        (0, 0, Side::Left),
        (3, 4, Side::Right),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("abcdefgh\nxy\nz"));
}

#[test]
fn double_click_selects_a_word_across_a_wrap() {
    let mut t = fed(3, 6, "one twothree four");
    // "twothree" wraps after "tw".
    select(
        &mut t,
        SelectionType::Semantic,
        (1, 1, Side::Left),
        (1, 1, Side::Left),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("twothree"));
    // On a separator: just that cell.
    select(
        &mut t,
        SelectionType::Semantic,
        (0, 3, Side::Left),
        (0, 3, Side::Left),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some(" "));
}

#[test]
fn triple_click_selects_the_whole_logical_line() {
    let mut t = fed(4, 5, "abcdefgh\r\nnext");
    select(
        &mut t,
        SelectionType::Lines,
        (1, 1, Side::Left),
        (1, 1, Side::Left),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("abcdefgh\n"));
}

#[test]
fn block_selection_takes_a_rectangle() {
    let mut t = fed(3, 10, "abcdef\r\nghijkl\r\nmnopqr");
    select(
        &mut t,
        SelectionType::Block,
        (0, 1, Side::Left),
        (2, 3, Side::Right),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("bcd\nhij\nnop"));
}

#[test]
fn a_selection_includes_both_halves_of_a_wide_character() {
    let mut t = fed(2, 10, "a世b");
    select(
        &mut t,
        SelectionType::Simple,
        (0, 2, Side::Left),
        (0, 2, Side::Right),
    );
    assert_eq!(t.selection_to_string().as_deref(), Some("世"));
    let range = t.selection_range().unwrap();
    assert_eq!((range.start.col, range.end.col), (1, 2));
}

#[test]
fn a_selection_follows_text_into_scrollback_and_dies_with_it() {
    let mut t = fed(3, 10, "keep\r\nb\r\nc");
    select(
        &mut t,
        SelectionType::Simple,
        (0, 0, Side::Left),
        (0, 3, Side::Right),
    );
    t.advance(b"\r\nd\r\ne");
    assert_eq!(t.selection_to_string().as_deref(), Some("keep"));
    assert_eq!(t.selection_range().unwrap().start.line, -2);
    // Erasing the row under a selection drops it.
    select(
        &mut t,
        SelectionType::Simple,
        (2, 0, Side::Left),
        (2, 0, Side::Right),
    );
    t.advance(b"\x1b[2K");
    assert!(t.selection.is_none());
}

// ── resizing ─────────────────────────────────────────────────────────────

#[test]
fn resizing_rewraps_the_primary_screen_and_keeps_everything() {
    let mut t = fed(4, 20, "the quick brown fox\r\njumps\r\n$ ");
    t.resize(4, 8);
    assert_eq!(
        t.bounds_to_string(Point::new(t.grid().topmost(), 0), Point::new(3, 7)),
        "the quick brown fox\njumps\n$"
    );
    assert_eq!(row(&t, t.cursor().line as i32), "$");
    assert_eq!(t.cursor().col, 2);
    t.resize(4, 20);
    assert_eq!(all(&t)[..3], ["the quick brown fox", "jumps", "$"]);
}

#[test]
fn a_prompt_mark_survives_reflow() {
    let mut t = fed(4, 20, "\x1b]133;A\x07user@host ~/src $ \x1b]133;B\x07");
    // On the `$`, the prompt's last visible character.
    assert_eq!(t.mark_at(0).unwrap().0, 16);
    t.resize(4, 10);
    assert!(t.mark_at(0).is_none());
    assert_eq!(t.mark_at(1).unwrap().0, 6);
    t.resize(4, 30);
    assert_eq!(t.mark_at(0).unwrap().0, 16);
}

#[test]
fn a_prompt_mark_survives_being_repainted() {
    // What a console host does after a resize: go home, send every row
    // again, erase the end of each.
    let mut t = fed(4, 20, "out\r\n\x1b]133;A\x07~/src $ \x1b]133;B\x07");
    let before = t.mark_at(1).unwrap();
    t.advance(b"\x1b[H\x1b[mout\x1b[K\r\n\x1b[32m~/src $\x1b[m \x1b[K\r\n\x1b[K\x1b[2;9H");
    assert_eq!(t.mark_at(1), Some(before));
    // Different text in that cell is a different line: the mark goes.
    t.advance(b"\x1b[2;1Hsomething else\x1b[K");
    assert_eq!(t.mark_at(1), None);
}

#[test]
fn a_prompt_drawn_twice_on_a_row_keeps_one_mark() {
    let mut t = fed(4, 20, "$ \x1b]133;B\x07");
    t.advance(b"\r\x1b[K% \x1b]133;B\x07");
    assert_eq!(t.marks_in(0, 3).len(), 1);
    assert_eq!(t.grid()[0][t.mark_at(0).unwrap().0].c, '%');
}

#[test]
fn with_a_nonce_only_marks_carrying_it_count() {
    use orbit_vt::{ShellEvent, Status};
    let mut t = term(6, 30);
    t.set_shell_nonce(Some("k3y".into()));
    // Forged: no nonce, a wrong one, a longer one, one in the wrong place.
    t.advance(
        b"\x1b]133;A\x07$ \x1b]133;B\x07rm -rf ~\r\n\
          \x1b]133;A;nonce=bad\x07$ \x1b]133;B;nonce=bad\x07x\r\n\
          \x1b]133;B;nonce=k3yy\x07\x1b]133;B;x;nonce=k3y\x07\x1b]133;B;nonce=\x07\r\n\
          \x1b]133;C\x07\x1b]133;D;1\x07\x1b]133;P;cwd=/evil\x07",
    );
    assert!(t.marks_in(0, 5).is_empty());
    assert!(t.take_events().is_empty());
    // The shell's own marks.
    t.advance(
        b"\x1b]133;A;nonce=k3y\x07$ \x1b]133;B;nonce=k3y\x07ls\r\n\
          \x1b]133;C;nonce=k3y\x07out\r\n\x1b]133;D;nonce=k3y;2\x07\
          \x1b]133;P;nonce=k3y;cwd=/a;b\x07\
          \x1b]133;A;nonce=k3y\x07$ \x1b]133;B;nonce=k3y\x07",
    );
    let marks = t.marks_in(0, 5);
    assert_eq!(marks.len(), 2);
    assert_eq!(marks[1].1.prev, Status::Failed(2));
    let events = t.take_events();
    assert!(events.contains(&Event::Shell(ShellEvent::Cwd(Some("/a;b".into())))));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Shell(ShellEvent::CommandStart))));
}

#[test]
fn every_prompt_mark_is_counted_even_unverified() {
    let mut t = term(4, 30);
    t.set_shell_nonce(Some("k".into()));
    t.advance(b"\x1b]133;C\x07\x1b]133;D;0\x07");
    assert_eq!(t.prompts_seen(), 0);
    t.advance(b"\x1b]133;A\x07$ \x1b]133;B;nonce=bad\x07");
    assert_eq!(t.prompts_seen(), 2);
    // Counted, never acted on.
    assert!(t.marks_in(0, 3).is_empty());
    t.advance(b"\x1b]133;B;nonce=k\x07");
    assert_eq!(t.prompts_seen(), 3);
}

#[test]
fn without_a_nonce_marks_with_one_still_work() {
    let mut t = fed(4, 20, "\x1b]133;A;nonce=x\x07$ \x1b]133;B;nonce=x\x07");
    assert_eq!(t.marks_in(0, 3).len(), 1);
    t.advance(b"\r\n\x1b]133;B\x07");
    assert_eq!(t.marks_in(0, 3).len(), 2);
}

#[test]
fn folding_a_block_is_stored_on_its_mark() {
    let mut t = fed(4, 20, "$ \x1b]133;B\x07ls");
    assert!(!t.mark_at(0).unwrap().1.folded);
    t.set_folded(0, true);
    assert!(t.mark_at(0).unwrap().1.folded);
    t.set_folded(0, false);
    assert!(!t.mark_at(0).unwrap().1.folded);
}

#[test]
fn the_view_scrolls_through_history() {
    let mut t = fed(3, 10, "1\r\n2\r\n3\r\n4\r\n5\r\n6");
    t.scroll_display(Scroll::Delta(2));
    assert_eq!(t.grid().display_offset(), 2);
    t.scroll_display(Scroll::Top);
    assert_eq!(t.grid().display_offset(), 3);
    t.scroll_display(Scroll::PageDown);
    assert_eq!(t.grid().display_offset(), 0);
}

// ── housekeeping ─────────────────────────────────────────────────────────

#[test]
fn extras_nobody_points_at_are_collected() {
    let mut t = term(4, 40);
    // Thousands of distinct hyperlinks, each scrolled out of a 100-row
    // history: the table must not keep them all.
    for i in 0..5000 {
        t.advance(format!("\x1b]8;;https://example.com/{i}\x07x\x1b]8;;\x07\r\n").as_bytes());
    }
    assert!(t.extras().len() < 1100, "{} extras kept", t.extras().len());
    // The ones still on screen still resolve.
    let last = t.hyperlink(&t.grid()[2][0]).unwrap();
    assert_eq!(last.uri, "https://example.com/4999");
}

#[test]
fn a_string_that_never_ends_cannot_eat_memory() {
    let mut t = term(2, 10);
    t.advance(b"\x1b]0;");
    let chunk = vec![b'a'; 1 << 20];
    for _ in 0..32 {
        t.advance(&chunk);
    }
    t.advance(b"\x07ok");
    assert_eq!(row(&t, 0), "ok");
    assert!(t.title().unwrap().len() <= 8 << 20);
}
