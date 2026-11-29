//! `orbit demo <scene>`: made-up but realistic output for the tour, so it
//! can show how Orbit reacts (blocks, progress, highlighting, folds) in any
//! shell without running anything real. Addresses are from the ranges set
//! aside for documentation (192.0.2.0/24, 198.51.100.0/24).

use crate::ui::Ui;
use std::{io::Write, thread::sleep, time::Duration};

fn line(text: &str, ms: u64) {
    println!("{text}");
    let _ = std::io::stdout().flush();
    sleep(Duration::from_millis(ms));
}

/// Runs a scene; false (exit 1) when the scene is one that fails.
pub fn run(ui: &Ui, rest: &[String]) -> bool {
    match rest.first().map(String::as_str) {
        Some("build") => build(ui),
        Some("test") => test(),
        Some("deploy") => deploy(),
        _ => {
            println!("orbit demo build | test | deploy");
            true
        }
    }
}

fn build(ui: &Ui) -> bool {
    let crates = [
        "serde v1.0.228",
        "tokio v1.48.0",
        "hyper v1.7.0",
        "tower v0.5.2",
        "axum v0.8.6",
        "sqlx v0.8.6",
        "tracing v0.1.41",
        "orbit-demo v2.4.1",
    ];
    line("   Compiling 148 crates", 250);
    for (i, c) in crates.iter().enumerate() {
        ui.progress(Some(((i + 1) * 100 / crates.len()) as u8));
        line(&format!("   Compiling {c}"), 260);
    }
    ui.progress(None);
    line("    Finished `release` profile [optimized] in 2.41s", 0);
    true
}

fn test() -> bool {
    let tests = [
        ("api::auth::rejects_expired_tokens", true),
        ("api::rate_limit::allows_burst", true),
        ("db::migrations::apply_cleanly", true),
        ("queue::retry::backs_off", true),
        ("queue::retry::gives_up_after_5", false),
        ("ws::fanout::delivers_in_order", true),
    ];
    line("running 6 tests", 200);
    for (name, ok) in tests {
        let result = if ok { "ok" } else { "FAILED" };
        line(&format!("test {name} ... {result}"), 180);
    }
    line("", 0);
    line("failures:", 0);
    line(
        "    queue::retry::gives_up_after_5: expected 5 attempts, got 6",
        0,
    );
    line("", 0);
    line(
        "test result: FAILED. 5 passed; 1 failed; finished in 0.84s",
        0,
    );
    false
}

fn deploy() -> bool {
    line("→ deploying orbit-demo v2.4.1 to production", 300);
    line("  192.0.2.21    edge-1   healthy   38ms", 250);
    line("  192.0.2.22    edge-2   healthy   41ms", 250);
    line("  192.0.2.23    edge-3   timeout after 3000ms", 400);
    line("  retrying edge-3 ... ok   44ms", 300);
    line("  198.51.100.7  db-1     up        2ms", 200);
    line(
        "✓ deployed 3/3 nodes in 41.2s · p95 latency 44ms · 99.98% success",
        0,
    );
    true
}
