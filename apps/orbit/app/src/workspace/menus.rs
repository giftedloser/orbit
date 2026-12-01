//! What the right-click menus contain.

use super::{
    context_menu::{item, Entry},
    panes::Axis,
    DialogKind, Workspace,
};
use crate::{
    actions::*,
    state::AppState,
    terminal::{
        hints::{Kind as HintKind, Target},
        marks::{fmt_duration, Status},
        view::open_link,
        SessionKind, TerminalView,
    },
    ui::Icon,
};

/// Where a pane was right-clicked and what was there.
pub struct PaneClick {
    pub position: Point<Pixels>,
    pub link: Option<String>,
    /// Grid line clicked.
    pub line: i32,
    /// A path, address or hash under the pointer.
    pub target: Option<Target>,
}

/// "Reveal in Finder" / "Show in Explorer".
pub const REVEAL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in Files"
};
use gpui::{ClipboardItem, Context, Entity, Pixels, Point, Window};
use univrs_core::{hosts::Host, scripts::Script};

/// Run an action on whatever has focus once the menu has closed (focus
/// returns to the pane first).
fn dispatch<A: gpui::Action + Clone>(
    a: A,
) -> impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) {
    move |_, window, cx| {
        let a = a.clone();
        window.defer(cx, move |w, cx| w.dispatch_action(Box::new(a), cx));
    }
}

impl Workspace {
    pub(super) fn terminal_menu(
        &mut self,
        pane: Entity<TerminalView>,
        click: PaneClick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let PaneClick {
            position,
            link,
            line,
            target,
        } = click;
        // Right-clicking a pane focuses it, like a left click.
        if let Some(tab) = self.tabs.get_mut(self.active) {
            if tab.root.contains(pane.entity_id()) {
                tab.focused = pane.entity_id();
            }
        }
        let has_sel = pane.read(cx).has_selection(cx);
        let block = pane.read(cx).block_at(line, cx);
        let multi = self.active_tab().is_some_and(|t| t.root.leaves().len() > 1);
        let zoomed = self.active_tab().is_some_and(|t| t.zoomed.is_some());
        let mut e = Vec::new();

        // Name the command this menu acts on, with how it went.
        if let Some(b) = &block {
            if let Some(command) = pane.read(cx).block_command(Some(b.prompt), cx) {
                let p = crate::ui::palette(cx);
                let chip = if b.running {
                    Some(("running".into(), p.accent))
                } else {
                    match b.status {
                        Status::Failed(c) => Some((format!("exit {c}").into(), p.err)),
                        Status::Ok => {
                            b.ms.filter(|ms| *ms >= 1000)
                                .map(|ms| (fmt_duration(ms).into(), p.fg_dim))
                        }
                        Status::Unknown => None,
                    }
                };
                if !command.is_empty() {
                    e.push(Entry::Header {
                        title: format!("❯ {command}").into(),
                        chip,
                    });
                }
            }
        }

        // The thing under the pointer: a path, an address or a commit.
        if let Some(t) = target.filter(|_| link.is_none()) {
            let short: String = {
                let s: String = t.text.chars().take(28).collect();
                if t.text.chars().count() > 28 {
                    format!("{s}…")
                } else {
                    s
                }
            };
            let text = t.text.clone();
            match t.kind {
                HintKind::Path => {
                    if let Some(path) = pane.read(cx).resolve_path(&t.text, cx) {
                        let (p1, p2, p3) = (path.clone(), path.clone(), path);
                        let name = p1
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| short.clone());
                        e.push(item(
                            format!("Open “{name}”"),
                            Some(Icon::Folder),
                            None,
                            cx,
                            move |_, _, cx| cx.open_with_system(&p1),
                        ));
                        e.push(item(
                            REVEAL,
                            Some(Icon::Folder),
                            None,
                            cx,
                            move |_, _, cx| cx.reveal_path(&p2),
                        ));
                        if let Some(url) = self.file_on_github(&t.text, &pane, cx) {
                            e.push(item(
                                "Open on GitHub",
                                Some(Icon::External),
                                None,
                                cx,
                                move |_, _, cx| cx.open_url(&url),
                            ));
                        }
                        e.push(item(
                            "Copy Full Path",
                            Some(Icon::Copy),
                            None,
                            cx,
                            move |ws, _, cx| {
                                let s = p3.to_string_lossy().into_owned();
                                cx.write_to_clipboard(ClipboardItem::new_string(s.clone()));
                                ws.toast(format!("Copied {s}"), false, cx);
                            },
                        ));
                    }
                }
                HintKind::Issue => {
                    if let Some(url) = pane.read(cx).github_link(&t, cx) {
                        e.push(item(
                            format!("Open {short} on GitHub"),
                            Some(Icon::External),
                            None,
                            cx,
                            move |_, _, cx| cx.open_url(&url),
                        ));
                    }
                    e.push(item(
                        format!("Copy “{short}”"),
                        Some(Icon::Copy),
                        None,
                        cx,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        },
                    ));
                }
                HintKind::Hash => {
                    if let Some(url) = pane.read(cx).github_link(&t, cx) {
                        e.push(item(
                            "Open commit on GitHub",
                            Some(Icon::Commit),
                            None,
                            cx,
                            move |_, _, cx| cx.open_url(&url),
                        ));
                    }
                    let (h1, h2) = (text.clone(), text.clone());
                    let pc = pane.clone();
                    e.push(item(
                        format!("Copy “{short}”"),
                        Some(Icon::Copy),
                        None,
                        cx,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(h1.clone()))
                        },
                    ));
                    e.push(item(
                        "Show Commit",
                        Some(Icon::Terminal),
                        None,
                        cx,
                        move |_, _, cx| {
                            pc.update(cx, |v, cx| v.run_line(&format!("git show {h2}"), cx))
                        },
                    ));
                }
                HintKind::Addr | HintKind::Url => {
                    e.push(item(
                        format!("Copy “{short}”"),
                        Some(Icon::Copy),
                        None,
                        cx,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        },
                    ));
                }
            }
            e.push(Entry::Separator);
        }

        if let Some(url) = link {
            let open = url.clone();
            let label = match crate::terminal::hints::link_action(&url) {
                crate::terminal::hints::LinkAction::Reveal(_) => REVEAL,
                _ => "Open Link",
            };
            e.push(item(label, Some(Icon::Plug), None, cx, move |_, _, cx| {
                open_link(&open, cx)
            }));
            e.push(item(
                "Copy Link",
                Some(Icon::Copy),
                None,
                cx,
                move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(url.clone())),
            ));
            e.push(Entry::Separator);
        }
        if let Some(b) = block {
            use crate::terminal::view::BlockCopy;
            let (p1, p2, p3, p4) = (pane.clone(), pane.clone(), pane.clone(), pane.clone());
            let prompt = b.prompt;
            e.push(item(
                "Copy Output of This Command",
                Some(Icon::Copy),
                None,
                cx,
                move |_, _, cx| {
                    p1.update(cx, |v, cx| {
                        v.copy_block(Some(prompt), BlockCopy::Output, cx)
                    })
                },
            ));
            e.push(item(
                "Copy Command",
                Some(Icon::Terminal),
                None,
                cx,
                move |_, _, cx| {
                    p2.update(cx, |v, cx| {
                        v.copy_block(Some(prompt), BlockCopy::Command, cx)
                    })
                },
            ));
            e.push(item(
                "Copy as Markdown",
                Some(Icon::Edit),
                None,
                cx,
                move |_, _, cx| {
                    p3.update(cx, |v, cx| {
                        v.copy_block(Some(prompt), BlockCopy::Markdown, cx)
                    })
                },
            ));
            let pi = pane.clone();
            e.push(item(
                "Copy as Image",
                Some(Icon::Copy),
                Some("copy_command_image"),
                cx,
                move |_, _, cx| pi.update(cx, |v, cx| v.copy_block_image(Some(prompt), cx)),
            ));
            if !b.running {
                let pf = pane.clone();
                let folded = pane.read(cx).block_folded(b.input, cx);
                e.push(item(
                    if folded {
                        "Expand Output"
                    } else {
                        "Collapse Output"
                    },
                    Some(if folded {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    }),
                    Some("toggle_fold"),
                    cx,
                    move |_, _, cx| pf.update(cx, |v, cx| v.toggle_fold(Some(prompt), cx)),
                ));
                e.push(item(
                    "Run Again",
                    Some(Icon::Refresh),
                    None,
                    cx,
                    move |_, _, cx| p4.update(cx, |v, cx| v.rerun_block(Some(prompt), cx)),
                ));
            }
            e.push(Entry::Separator);
        }
        let pc = pane.clone();
        e.push(
            item(
                "Copy",
                Some(Icon::Copy),
                Some("copy"),
                cx,
                move |_, _, cx| pc.update(cx, |v, cx| v.copy_selection(cx)),
            )
            .enabled(has_sel),
        );
        e.push(item("Paste", None, Some("paste"), cx, dispatch(Paste)));
        e.push(item(
            "Select All",
            None,
            Some("select_all"),
            cx,
            dispatch(SelectAll),
        ));
        if let Some(sel) = pane.read(cx).short_selection(cx) {
            let shown: String = sel.chars().take(24).collect();
            let more = if sel.chars().count() > 24 { "…" } else { "" };
            e.push(item(
                format!("Find “{shown}{more}”"),
                Some(Icon::Search),
                None,
                cx,
                move |ws, w, cx| ws.find_text(sel.clone(), w, cx),
            ));
        }
        e.push(item(
            "Pick from Screen…",
            Some(Icon::Keyboard),
            Some("show_hints"),
            cx,
            dispatch(ShowHints),
        ));
        e.push(Entry::Separator);
        e.push(item(
            "Split Right",
            Some(Icon::SplitRight),
            Some("split_right"),
            cx,
            |ws, w, cx| ws.split(Axis::Horizontal, w, cx),
        ));
        e.push(item(
            "Split Down",
            Some(Icon::SplitDown),
            Some("split_down"),
            cx,
            |ws, w, cx| ws.split(Axis::Vertical, w, cx),
        ));
        if multi {
            e.push(item(
                if zoomed { "Unzoom Pane" } else { "Zoom Pane" },
                Some(Icon::Zoom),
                Some("toggle_zoom_pane"),
                cx,
                dispatch(ToggleZoomPane),
            ));
        }
        e.push(Entry::Separator);
        e.push(item(
            "Find…",
            Some(Icon::Search),
            Some("find"),
            cx,
            dispatch(Find),
        ));
        e.push(item(
            "Clear Scrollback",
            Some(Icon::Trash),
            Some("clear_scrollback"),
            cx,
            dispatch(ClearScrollback),
        ));
        e.push(Entry::Separator);
        let pid = pane.entity_id();
        e.push(item(
            "Close Pane",
            Some(Icon::Close),
            Some("close_pane"),
            cx,
            move |ws, w, cx| ws.request_close_pane(pid, w, cx),
        ));
        self.open_context_menu(position, e, window, cx);
    }

    pub(super) fn tab_menu(
        &mut self,
        tab_id: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let current = self.tab_title(&self.tabs[ix], cx);
        let cwd = self.tabs[ix]
            .focused_pane()
            .and_then(|p| p.read(cx).terminal.read(cx).current_dir());
        let many = self.tabs.len() > 1;
        let right = ix + 1 < self.tabs.len();
        let dup_cwd = cwd.clone();
        let e = vec![
            item(
                "New Tab",
                Some(Icon::Plus),
                Some("new_tab"),
                cx,
                |ws, w, cx| {
                    let cwd = ws.focused_cwd(cx);
                    ws.new_tab(SessionKind::Local, cwd, w, cx)
                },
            ),
            item(
                "Duplicate Tab",
                Some(Icon::Copy),
                None,
                cx,
                move |ws, w, cx| {
                    // Opens next to the active tab; activate the source first.
                    if let Some(i) = ws.tabs.iter().position(|t| t.id == tab_id) {
                        ws.active = i;
                    }
                    ws.new_tab(SessionKind::Local, dup_cwd.clone(), w, cx)
                },
            ),
            item(
                "Rename Tab…",
                Some(Icon::Edit),
                Some("rename_tab"),
                cx,
                move |ws, w, cx| {
                    ws.open_dialog(
                        DialogKind::RenameTab {
                            tab_id,
                            current: current.clone(),
                        },
                        w,
                        cx,
                    )
                },
            ),
            Entry::Separator,
            item("Copy Path", Some(Icon::Copy), None, cx, {
                let d = cwd.clone();
                move |ws, _, cx| {
                    if let Some(d) = &d {
                        let s = d.to_string_lossy().into_owned();
                        cx.write_to_clipboard(ClipboardItem::new_string(s.clone()));
                        ws.toast(format!("Copied {s}"), false, cx);
                    }
                }
            })
            .enabled(cwd.is_some()),
            item(REVEAL, Some(Icon::Folder), None, cx, {
                let d = cwd.clone();
                move |_, _, cx| {
                    if let Some(d) = &d {
                        cx.open_with_system(d);
                    }
                }
            })
            .enabled(cwd.is_some()),
            Entry::Separator,
            item(
                "Close Tab",
                Some(Icon::Close),
                Some("close_tab"),
                cx,
                move |ws, w, cx| {
                    if let Some(i) = ws.tabs.iter().position(|t| t.id == tab_id) {
                        ws.request_close_tab(i, w, cx)
                    }
                },
            ),
            item(
                "Close Tabs to the Right",
                None,
                None,
                cx,
                move |ws, w, cx| ws.close_tabs_right_of(tab_id, w, cx),
            )
            .enabled(right),
            item("Close Other Tabs", None, None, cx, move |ws, w, cx| {
                ws.close_other_tabs(tab_id, w, cx)
            })
            .enabled(many),
        ];
        self.open_context_menu(position, e, window, cx);
    }

    /// Close the tabs after this one (running ones are kept, as below).
    fn close_tabs_right_of(&mut self, tab_id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let keep: std::collections::HashSet<usize> =
            self.tabs[..=ix].iter().map(|t| t.id).collect();
        self.close_tabs_except(&keep, tab_id, window, cx);
    }

    /// Close every other tab. Tabs with running programs are kept (when
    /// close confirmation is on) so nothing is killed by surprise.
    fn close_other_tabs(&mut self, keep: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tabs_except(&[keep].into_iter().collect(), keep, window, cx);
    }

    fn close_tabs_except(
        &mut self,
        keep_ids: &std::collections::HashSet<usize>,
        keep: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let confirm = cx
            .global::<AppState>()
            .settings
            .terminal
            .confirm_close_running;
        let mut kept = 0;
        let ids: Vec<usize> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .filter(|id| !keep_ids.contains(id))
            .collect();
        for id in ids {
            let Some(ix) = self.tabs.iter().position(|t| t.id == id) else {
                continue;
            };
            if confirm && !self.running_in(&self.tabs[ix].root.leaves(), cx).is_empty() {
                kept += 1;
                continue;
            }
            self.close_tab_at(ix, window, cx);
        }
        if let Some(ix) = self.tabs.iter().position(|t| t.id == keep) {
            self.activate_tab(ix, window, cx);
        }
        if kept > 0 {
            self.toast(
                format!(
                    "Kept {kept} tab{} with running programs",
                    if kept == 1 { "" } else { "s" }
                ),
                false,
                cx,
            );
        }
    }

    pub(super) fn script_menu(
        &mut self,
        script: Script,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (run, edit, dup) = (script.clone(), script.clone(), script.clone());
        let id = script.id.clone();
        let e = vec![
            item("Run", Some(Icon::Play), None, cx, move |ws, w, cx| {
                ws.close_library(w, cx);
                ws.run_script(run.clone(), w, cx)
            }),
            item("Edit…", Some(Icon::Edit), None, cx, move |ws, w, cx| {
                ws.edit_script(Some(edit.clone()), w, cx)
            }),
            item("Duplicate", Some(Icon::Copy), None, cx, move |ws, _, cx| {
                let mut s = dup.clone();
                s.id = univrs_core::scripts::new_id();
                s.name = format!("{} copy", s.name);
                let name = s.name.clone();
                let previous = cx.global::<AppState>().scripts.clone();
                cx.global_mut::<AppState>().scripts.upsert(s);
                if !AppState::save_scripts(cx) {
                    cx.global_mut::<AppState>().scripts = previous;
                    let error = cx
                        .global::<AppState>()
                        .problems
                        .last()
                        .cloned()
                        .unwrap_or_default();
                    ws.toast(error, true, cx);
                    return;
                }
                ws.toast(format!("Added “{name}”"), false, cx);
            }),
            Entry::Separator,
            item("Delete", Some(Icon::Trash), None, cx, move |ws, _, cx| {
                let previous = cx.global::<AppState>().scripts.clone();
                cx.global_mut::<AppState>().scripts.remove(&id);
                if !AppState::save_scripts(cx) {
                    cx.global_mut::<AppState>().scripts = previous;
                    let error = cx
                        .global::<AppState>()
                        .problems
                        .last()
                        .cloned()
                        .unwrap_or_default();
                    ws.toast(error, true, cx);
                    return;
                }
                ws.toast("Script deleted", false, cx);
            })
            .danger(),
        ];
        self.open_context_menu(position, e, window, cx);
    }

    pub(super) fn host_menu(
        &mut self,
        host: Host,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (open, edit) = (host.clone(), host.clone());
        let id = host.id.clone();
        let from_ssh = host.from_ssh_config;
        let mut e = vec![
            item("Connect", Some(Icon::Plug), None, cx, move |ws, w, cx| {
                ws.close_library(w, cx);
                ws.open_host(open.clone(), w, cx)
            }),
            item("Connect in Split", Some(Icon::SplitRight), None, cx, {
                let h = host.clone();
                move |ws, w, cx| {
                    ws.close_library(w, cx);
                    ws.open_host_in_split(h.clone(), w, cx)
                }
            }),
            item(
                if from_ssh {
                    "Copy to Saved Hosts…"
                } else {
                    "Edit…"
                },
                Some(if from_ssh { Icon::Copy } else { Icon::Edit }),
                None,
                cx,
                move |ws, w, cx| {
                    let mut h = edit.clone();
                    if h.from_ssh_config {
                        h.id = univrs_core::scripts::new_id();
                        h.from_ssh_config = false;
                        h.group = String::new();
                        if h.host.is_empty() {
                            h.host = h.name.clone();
                        }
                    }
                    ws.edit_host(Some(h), w, cx)
                },
            ),
        ];
        let address = host.subtitle();
        e.push(item(
            "Copy Address",
            Some(Icon::Copy),
            None,
            cx,
            move |ws, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(address.clone()));
                ws.toast(format!("Copied {address}"), false, cx);
            },
        ));
        if !from_ssh {
            e.push(Entry::Separator);
            e.push(
                item("Delete", Some(Icon::Trash), None, cx, move |ws, _, cx| {
                    let previous = cx.global::<AppState>().hosts.clone();
                    cx.global_mut::<AppState>().hosts.remove(&id);
                    if !AppState::save_hosts(cx) {
                        cx.global_mut::<AppState>().hosts = previous;
                        let error = cx
                            .global::<AppState>()
                            .problems
                            .last()
                            .cloned()
                            .unwrap_or_default();
                        ws.toast(error, true, cx);
                        return;
                    }
                    crate::secrets::forget(&id);
                    ws.toast("Host deleted", false, cx);
                })
                .danger(),
            );
        }
        self.open_context_menu(position, e, window, cx);
    }
}
