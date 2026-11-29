//! The PTY layer and the terminal engine together, against a real shell.

use orbit_pty::{Command, Size};
use orbit_vt::{Config, Term};
use std::{
    io::{Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

const SIZE: Size = Size {
    rows: 24,
    cols: 80,
    cell_width: 8,
    cell_height: 16,
};

/// A shell that draws a marked prompt, the way Orbit's shell integration
/// does, then waits for a line of input before exiting.
fn prompting_shell() -> Command {
    if cfg!(windows) {
        Command {
            program: Some("powershell.exe".into()),
            args: vec![
                "-NoProfile".into(),
                "-Command".into(),
                "$e=[char]27; $b=[char]7; \
                 [Console]::Write(\"first line`r`nsecond line`r`n\"); \
                 [Console]::Write(\"$e]133;A$b\" + 'demo> ' + \"$e]133;B$b\"); \
                 $null=[Console]::ReadLine()"
                    .into(),
            ],
            ..Default::default()
        }
    } else {
        Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "printf 'first line\\r\\nsecond line\\r\\n\\033]133;A\\007demo> \\033]133;B\\007'; read line"
                    .into(),
            ],
            ..Default::default()
        }
    }
}

/// Feed the terminal whatever arrives until `done` says so, or time runs out.
fn pump(
    term: &mut Term,
    rx: &mpsc::Receiver<Vec<u8>>,
    limit: Duration,
    done: impl Fn(&Term) -> bool,
) {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(50)) {
            term.advance(&bytes);
        } else if done(term) {
            return;
        }
    }
}

fn screen(term: &Term) -> Vec<String> {
    (0..term.lines() as i32)
        .map(|l| {
            term.grid()[l]
                .iter()
                .map(|c| c.c)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn mark_count(term: &Term) -> usize {
    let grid = term.grid();
    term.marks_in(grid.topmost(), grid.bottommost()).len()
}

#[test]
fn a_prompt_mark_survives_the_window_being_resized() {
    let mut pty = orbit_pty::spawn(&prompting_shell(), SIZE).expect("spawn");
    let child = pty.child.clone();
    let waiter = std::thread::spawn(move || child.wait());
    let (tx, rx) = mpsc::channel();
    let mut reader = pty.reader;
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let mut term = Term::new(Config::default(), SIZE.rows as usize, SIZE.cols as usize);
    pump(&mut term, &rx, Duration::from_secs(20), |t| {
        mark_count(t) == 1
    });
    assert_eq!(
        mark_count(&term),
        1,
        "before resizing: {:#?}",
        screen(&term)
    );
    assert!(screen(&term).iter().any(|l| l.contains("demo>")));

    // Narrower, then wider, as dragging a window edge does. On Windows the
    // console host answers each resize by repainting the screen itself.
    for cols in [50u16, 100] {
        term.resize(SIZE.rows as usize, cols as usize);
        pty.child.resize(Size { cols, ..SIZE }).unwrap();
        pump(&mut term, &rx, Duration::from_millis(1500), |_| false);
        assert!(
            screen(&term).iter().any(|l| l.contains("demo>")),
            "at {cols} columns the prompt is gone: {:#?}",
            screen(&term)
        );
        assert_eq!(
            mark_count(&term),
            1,
            "at {cols} columns the prompt's mark is gone: {:#?}",
            screen(&term)
        );
    }

    pty.writer.write_all(b"\r").unwrap();
    waiter.join().unwrap();
}
