//! Take the Tour: a short guided run through what Orbit does, in a tab of its
//! own. It types only Orbit's own `orbit` command (the same in every shell)
//! in an empty temporary folder, so nothing of yours is touched. Captions
//! name your actual keys. Any key press, or leaving the tab, stops it.

use super::Workspace;
use crate::{actions::shortcut_for, state::AppState, terminal::SessionKind};
use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use std::time::Duration;

enum Step {
    /// A caption, with `{name}` replaced by that binding's keys.
    Say(&'static str),
    /// Typed at human pace; `\n` presses Enter.
    Type(&'static str),
    /// A workspace demo step (see `Workspace::demo_step`).
    Do(&'static str),
    Wait(u64),
}

use Step::*;

const STEPS: &[Step] = &[
    Say("The Orbit tour: about 50 seconds of made-up output. Press any key to stop."),
    Wait(2400),
    Type("orbit demo build\n"),
    Wait(800),
    Say("Long commands show their progress along the pane and on its tab."),
    Wait(2800),
    Say("Every command is a block, marked green or red by how it ended."),
    Type("orbit demo test\n"),
    Wait(2600),
    Say("{previous_failed_command} jumps to the last failure; {previous_command} and {next_command} step through commands."),
    Do("prevfail!"),
    Wait(1400),
    Do("prevcmd!"),
    Wait(900),
    Do("nextcmd!"),
    Wait(1400),
    Type("orbit demo deploy\n"),
    Wait(800),
    Say("Plain output is coloured by meaning: up, down, addresses, timings."),
    Wait(2800),
    Say("{toggle_all_folds} folds every output to one line, and back."),
    Do("foldall!"),
    Wait(2600),
    Do("foldall!"),
    Wait(900),
    Say("{show_hints} labels every link, path and address on screen."),
    Do("hints!"),
    Wait(2600),
    Do("hintkey:escape"),
    Wait(700),
    Say("{split} splits along the longer side. Keep going for a grid."),
    Do("smartsplit!"),
    Wait(1400),
    Do("smartsplit!"),
    Wait(1400),
    Do("smartsplit!"),
    Wait(1600),
    Say("{pick_theme} previews themes as you move through them."),
    Do("themes!"),
    Wait(900),
    Do("palnext!"),
    Wait(800),
    Do("palnext!"),
    Wait(800),
    Do("palnext!"),
    Wait(1200),
    Do("palclose!"),
    Wait(700),
    Say("That's the tour. {command_palette} finds everything else."),
    Wait(2600),
];

/// `{name}` → that binding's keys, as you have them.
fn caption(text: &str, cx: &gpui::App) -> String {
    let overrides = &cx.global::<AppState>().settings.keybindings;
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else { break };
        let name = &rest[i + 1..i + j];
        out.push_str(&shortcut_for(name, overrides).unwrap_or_else(|| name.to_string()));
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

impl Workspace {
    pub fn start_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tour.is_some() {
            return;
        }
        let dir = std::env::temp_dir().join("orbit-tour");
        let _ = std::fs::create_dir_all(&dir);
        self.new_tab(SessionKind::Local, Some(dir), window, cx);
        let Some(tab) = self.tabs.get(self.active).map(|t| t.id) else {
            return;
        };
        self.tour = Some(cx.spawn_in(window, async move |this, cx| {
            // Let the shell start and print its prompt.
            wait(cx, 1500).await;
            for step in STEPS {
                if !still_touring(&this, tab, cx) {
                    return;
                }
                match step {
                    Wait(ms) => wait(cx, *ms).await,
                    Say(text) => {
                        let _ = this.update(cx, |w, cx| {
                            let text = caption(text, cx);
                            w.toast(text, false, cx);
                        });
                    }
                    Type(text) => {
                        for (i, ch) in text.chars().enumerate() {
                            if !still_touring(&this, tab, cx) {
                                return;
                            }
                            let _ = this.update_in(cx, |w, window, cx| {
                                w.demo_step(&format!("type:{ch}"), window, cx)
                            });
                            let jitter = (i as u64 * 37 + 11) % 40;
                            wait(cx, if ch == '\n' { 250 } else { 35 + jitter }).await;
                        }
                    }
                    Do(name) => {
                        let _ = this.update_in(cx, |w, window, cx| w.demo_step(name, window, cx));
                    }
                }
            }
            let _ = this.update(cx, |w, _| w.tour = None);
        }));
    }

    /// A real key press ends the tour (its own typing doesn't send keys).
    pub fn stop_tour(&mut self, cx: &mut Context<Self>) {
        if self.tour.take().is_some() {
            self.toast("Tour stopped", false, cx);
        }
    }
}

async fn wait(cx: &mut AsyncWindowContext, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

/// Still running, and still on the tour's tab.
fn still_touring(this: &WeakEntity<Workspace>, tab: usize, cx: &mut AsyncWindowContext) -> bool {
    this.update(cx, |w, _| {
        let here = w.tabs.get(w.active).is_some_and(|t| t.id == tab);
        if !here {
            w.tour = None;
        }
        here && w.tour.is_some()
    })
    .unwrap_or(false)
}

/// Keeps the compiler honest about the task type stored on the workspace.
pub type TourTask = Task<()>;
