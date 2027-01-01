//! The herdr panel: a floating card on the right with server status,
//! start / stop / update / reload, live agent states and sessions. Opened
//! from the "h" in the title bar, which glows while the server runs.

use super::{dialog_ui::chip, Workspace};
use crate::{
    herdr::{self, Agent, Herdr, Session},
    terminal::session::short_path,
    ui::{self, icon, Icon},
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Hsla, MouseButton, SharedString, Window,
};
use std::time::Duration;
use univrs_core::hosts::{Host, Protocol};

const W: f32 = 300.0;

fn quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:@=".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub fn status_color(status: &str, cx: &App) -> Hsla {
    let p = ui::palette(cx);
    match status {
        "working" => p.accent,
        "blocked" => p.warn,
        "done" => p.ok,
        _ => p.fg_faint,
    }
}

impl Workspace {
    pub fn toggle_herdr(&mut self, cx: &mut Context<Self>) {
        self.herdr_open = !self.herdr_open;
        cx.global_mut::<Herdr>().panel_open = self.herdr_open;
        if self.herdr_open {
            herdr::refresh(cx);
        }
        cx.notify();
    }

    /// Open a tab running herdr with `args` (it's a full-screen app, so
    /// it gets the whole pane).
    fn herdr_tab(
        &mut self,
        label: &str,
        args: &[&str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bin) = cx
            .global::<Herdr>()
            .state
            .as_ref()
            .and_then(|s| s.binary.clone())
        else {
            return;
        };
        let mut command = quote(&bin.to_string_lossy());
        for a in args {
            command.push(' ');
            command.push_str(&quote(a));
        }
        let host = Host {
            name: label.to_string(),
            protocol: Protocol::Command,
            command,
            ..Host::new()
        };
        self.open_host(host, window, cx);
    }

    /// Run a short herdr command in the background, then toast + refresh.
    fn herdr_run(
        &mut self,
        busy: &'static str,
        args: &'static [&'static str],
        ok: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(bin) = cx
            .global::<Herdr>()
            .state
            .as_ref()
            .and_then(|s| s.binary.clone())
        else {
            return;
        };
        cx.global_mut::<Herdr>().busy = Some(busy);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if args == ["server"] {
                        herdr::start_server(&bin).map(|_| String::new())
                    } else {
                        herdr::run(&bin, args)
                    }
                })
                .await;
            // Give the server a moment before re-reading its state.
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            let _ = this.update(cx, |w, cx| {
                cx.global_mut::<Herdr>().busy = None;
                match res {
                    Ok(_) => w.toast(ok, false, cx),
                    Err(e) => w.toast(format!("herdr: {e}"), true, cx),
                }
                herdr::refresh(cx);
            });
        })
        .detach();
    }

    pub fn render_herdr_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.herdr_open {
            return None;
        }
        let p = ui::palette(cx);
        let a = cx
            .global::<crate::state::AppState>()
            .settings
            .appearance
            .clone();
        let margin = if a.pane_gap >= 0.5 {
            ui::chrome::Spacing::of(a.pane_gap).gap
        } else {
            8.0
        };
        let h = cx.global::<Herdr>();
        let busy = h.busy;
        let state = h.state.clone();
        let installed = state.as_ref().is_some_and(|s| s.binary.is_some());
        let running = state.as_ref().is_some_and(|s| s.server_running);

        // ── header: one line ──
        let (status_text, status_color) = match &state {
            None => ("checking", p.fg_faint),
            Some(_) if !installed => ("not installed", p.fg_faint),
            Some(_) if running => ("running", p.ok),
            Some(_) => ("stopped", p.fg_dim),
        };
        let version = state.as_ref().and_then(|s| s.version.clone());
        let header = div()
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(p.line)
            .child(div().size(px(6.)).rounded(px(3.)).bg(status_color))
            .child(
                div()
                    .font_family(ui::mono_font(cx))
                    .text_size(px(12.5))
                    .text_color(p.fg)
                    .child("herdr"),
            )
            .when_some(version, |d, v| {
                d.child(
                    div()
                        .font_family(ui::mono_font(cx))
                        .text_size(px(11.))
                        .text_color(p.fg_faint)
                        .child(v),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(status_color)
                    .child(status_text),
            )
            .child(
                div()
                    .id("hd-close")
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .child(icon(Icon::Close, 11., p.fg_dim))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_herdr(cx))),
            );

        // Quiet text buttons; the first is the one you'll usually want.
        let tb = |id: &'static str, label: &'static str, enabled: bool, strong: bool| {
            let shown = if busy == Some(label) { "…" } else { label };
            div()
                .id(id)
                .h(px(24.))
                .px(px(9.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .text_size(px(12.))
                .text_color(if !enabled {
                    p.fg_faint
                } else if strong {
                    p.fg
                } else {
                    p.fg_muted
                })
                .when(strong && enabled, |d| d.bg(p.panel_2))
                .when(enabled, |d| {
                    d.cursor_pointer().hover(|s| s.bg(p.hover).text_color(p.fg))
                })
                .child(shown)
        };

        let mut body = div().flex().flex_col();
        match &state {
            None => {
                body = body.child(
                    div()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .text_color(p.fg_dim)
                        .child(ui::dot_matrix(
                            "herdr-check",
                            ui::DotPattern::Ripple,
                            4,
                            13.,
                            p.accent,
                        ))
                        .child("Checking herdr…"),
                );
            }
            Some(_) if !installed => {
                let brew = std::path::Path::new("/opt/homebrew/bin/brew").exists()
                    || std::path::Path::new("/usr/local/bin/brew").exists();
                body = body
                    .child(
                        div()
                            .px(px(12.))
                            .pt(px(10.))
                            .pb(px(8.))
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(p.fg_dim)
                            .child("Runs coding agents side by side and keeps them alive after you close the window."),
                    )
                    .child(
                        div().px(px(8.)).pb(px(10.)).flex().child(
                            tb("hd-install", if cfg!(windows) { "Get herdr" } else if brew { "Install with Homebrew" } else { "Install" }, true, true)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    if cfg!(windows) {
                                        cx.open_url("https://herdr.dev");
                                        return;
                                    }
                                    let command = if brew {
                                        "brew install herdr".to_string()
                                    } else {
                                        "sh -c 'curl -fsSL https://herdr.dev/install.sh | sh'".to_string()
                                    };
                                    let host = Host {
                                        name: "Install herdr".into(),
                                        protocol: Protocol::Command,
                                        command,
                                        ..Host::new()
                                    };
                                    this.open_host(host, w, cx);
                                })),
                        ),
                    );
            }
            Some(s) => {
                let via_brew = s.via_brew;
                let toolbar = div()
                    .px(px(6.))
                    .py(px(6.))
                    .flex()
                    .gap(px(2.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(tb("hd-open", "Open", true, true).on_click(
                        cx.listener(|this, _, w, cx| this.herdr_tab("herdr", &[], w, cx)),
                    ))
                    .child(if s.server_running {
                        tb("hd-stop", "Stop", true, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.herdr_run(
                                    "Stop",
                                    &["server", "stop"],
                                    "herdr server stopped",
                                    cx,
                                )
                            },
                        ))
                    } else {
                        tb("hd-start", "Start", true, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.herdr_run("Start", &["server"], "herdr server started", cx)
                            },
                        ))
                    })
                    .child(tb("hd-reload", "Reload", s.server_running, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            if cx
                                .global::<Herdr>()
                                .state
                                .as_ref()
                                .is_some_and(|s| s.server_running)
                            {
                                this.herdr_run(
                                    "Reload",
                                    &["server", "reload-config"],
                                    "herdr config reloaded",
                                    cx,
                                )
                            }
                        }),
                    ))
                    .child(div().flex_1())
                    .child(tb("hd-update", "Update", true, false).on_click(cx.listener(
                        move |this, _, w, cx| {
                            if via_brew {
                                let host = Host {
                                    name: "Update herdr".into(),
                                    protocol: Protocol::Command,
                                    command: "brew upgrade herdr".into(),
                                    ..Host::new()
                                };
                                this.open_host(host, w, cx);
                            } else {
                                this.herdr_tab("Update herdr", &["update"], w, cx);
                            }
                        },
                    )));
                body = body.child(toolbar);

                let mut list = div().px(px(6.)).py(px(6.)).flex().flex_col();
                list = list.child(section("Agents", s.agents.len(), cx));
                if !s.server_running {
                    list = list.child(empty_line("Start the server to see agents.", cx));
                } else if s.agents.is_empty() {
                    list = list.child(empty_line("No agents running.", cx));
                } else {
                    for ag in &s.agents {
                        list = list.child(agent_row(ag, cx));
                    }
                }
                if !s.sessions.is_empty() {
                    list = list.child(div().h(px(6.)));
                    list = list.child(section("Sessions", s.sessions.len(), cx));
                    for se in &s.sessions {
                        list = list.child(session_row(se, cx));
                    }
                }
                if let Some(e) = &s.error {
                    list = list.child(
                        div()
                            .px(px(6.))
                            .pt(px(6.))
                            .text_size(px(11.))
                            .text_color(p.err)
                            .child(e.clone()),
                    );
                }
                body = body.child(list);
            }
        }

        let card = div()
            .id("herdr-panel")
            .absolute()
            .top(px(2.))
            .right(px(margin))
            .w(px(W))
            .max_h(gpui::relative(0.92))
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(p.panel)
            .border_1()
            .border_color(p.line_strong)
            .shadow(vec![gpui::BoxShadow {
                color: p.shadow.opacity(0.6),
                offset: gpui::point(px(0.), px(10.)),
                blur_radius: px(26.),
                spread_radius: px(0.),
            }])
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(
                div()
                    .id("herdr-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .when(installed, |d| {
                d.child(
                    div()
                        .h(px(26.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .border_t_1()
                        .border_color(p.line)
                        .text_size(px(10.5))
                        .font_family(ui::mono_font(cx))
                        .text_color(p.fg_faint)
                        .child("detach  ctrl-b q")
                        .child(
                            div()
                                .id("hd-config")
                                .cursor_pointer()
                                .hover(|s| s.text_color(p.fg))
                                .child("config.toml")
                                .on_click(|_, _, cx| {
                                    if let Some(h) = dirs::home_dir() {
                                        cx.open_with_system(&h.join(".config/herdr/config.toml"));
                                    }
                                }),
                        ),
                )
            });
        Some(ui::animate_in(card, "herdr-in", 160, |d, t| {
            d.opacity(t).mt(px(-6.0 * (1.0 - t)))
        }))
    }
}

fn section(title: &str, n: usize, cx: &App) -> impl IntoElement {
    let p = ui::palette(cx);
    div()
        .px(px(6.))
        .pt(px(2.))
        .pb(px(4.))
        .flex()
        .gap(px(6.))
        .text_size(px(11.))
        .text_color(p.fg_faint)
        .child(title.to_string())
        .child(div().font_family(ui::mono_font(cx)).child(n.to_string()))
}

fn empty_line(text: &'static str, cx: &App) -> impl IntoElement {
    let p = ui::palette(cx);
    div()
        .px(px(6.))
        .pb(px(4.))
        .text_size(px(12.))
        .text_color(p.fg_dim)
        .child(text)
}

fn agent_row(ag: &Agent, cx: &mut Context<Workspace>) -> AnyElement {
    let p = ui::palette(cx);
    let color = status_color(&ag.agent_status, cx);
    let target = ag.target();
    let working = ag.agent_status == "working";
    // A working agent gets a little equaliser; the rest a steady dot.
    let dot: AnyElement = if working {
        ui::dot_matrix(
            SharedString::from(format!("hd-busy-{}", ag.pane_id)),
            ui::DotPattern::Wave,
            3,
            11.,
            color,
        )
        .into_any_element()
    } else {
        div()
            .size(px(7.))
            .mx(px(2.))
            .rounded(px(3.5))
            .bg(color)
            .into_any_element()
    };
    let place = ag
        .cwd
        .as_deref()
        .map(|c| short_path(std::path::Path::new(c)))
        .or_else(|| ag.title.clone())
        .unwrap_or_default();
    div()
        .id(SharedString::from(format!("hd-agent-{}", ag.pane_id)))
        .px(px(7.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(p.hover))
        .child(dot)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(p.fg)
                        .child(ag.label()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(10.5))
                        .font_family(ui::mono_font(cx))
                        .text_color(p.fg_faint)
                        .child(place),
                ),
        )
        .child(
            div()
                .text_size(px(10.5))
                .font_family(ui::mono_font(cx))
                .text_color(color)
                .child(ag.agent_status.clone()),
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            let label = format!("herdr · {target}");
            this.herdr_tab(&label, &["agent", "attach", &target], w, cx)
        }))
        .into_any_element()
}

fn session_row(se: &Session, cx: &mut Context<Workspace>) -> AnyElement {
    let p = ui::palette(cx);
    let name = se.name.clone();
    let stop_name = se.name.clone();
    let running = se.running;
    div()
        .id(SharedString::from(format!("hd-session-{}", se.name)))
        .group("hd-session")
        .px(px(7.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(7.))
        .hover(|s| s.bg(p.hover))
        .child(div().size(px(7.)).rounded(px(3.5)).bg(if running {
            p.ok
        } else {
            p.fg_faint.opacity(0.5)
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(p.fg)
                        .child(se.name.clone()),
                )
                .when(se.default, |d| d.child(chip("default", p.fg_faint)))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_family(ui::mono_font(cx))
                        .text_color(p.fg_faint)
                        .child(if running { "running" } else { "stopped" }),
                ),
        )
        .child(
            ui::icon_button(
                SharedString::from(format!("hd-attach-{}", se.name)),
                Icon::Terminal,
                false,
                cx,
            )
            .tooltip(ui::tip("Open in a tab", None))
            .on_click(cx.listener(move |this, _, w, cx| {
                if name == "default" {
                    this.herdr_tab("herdr", &[], w, cx)
                } else {
                    let label = format!("herdr · {name}");
                    this.herdr_tab(&label, &["--session", &name], w, cx)
                }
            })),
        )
        .when(running, |d| {
            d.child(
                ui::icon_button(
                    SharedString::from(format!("hd-stop-{stop_name}")),
                    Icon::Stop,
                    false,
                    cx,
                )
                .tooltip(ui::tip("Stop session", None))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let n = stop_name.clone();
                    this.herdr_stop_session(n, cx)
                })),
            )
        })
        .into_any_element()
}

impl Workspace {
    /// Demo/test hook: press Start or Stop.
    pub fn herdr_toggle_server(&mut self, cx: &mut Context<Self>) {
        let running = cx
            .global::<Herdr>()
            .state
            .as_ref()
            .is_some_and(|s| s.server_running);
        if running {
            self.herdr_run("Stop", &["server", "stop"], "herdr server stopped", cx)
        } else {
            self.herdr_run("Start", &["server"], "herdr server started", cx)
        }
    }

    fn herdr_stop_session(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(bin) = cx
            .global::<Herdr>()
            .state
            .as_ref()
            .and_then(|s| s.binary.clone())
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { herdr::run(&bin, &["session", "stop", &name]) })
                .await;
            let _ = this.update(cx, |w, cx| {
                match res {
                    Ok(_) => w.toast("herdr session stopped", false, cx),
                    Err(e) => w.toast(format!("herdr: {e}"), true, cx),
                }
                herdr::refresh(cx);
            });
        })
        .detach();
    }
}
