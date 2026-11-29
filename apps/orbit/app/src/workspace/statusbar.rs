//! Status bar and the broadcast banner.

use super::Workspace;
use crate::{
    actions::*,
    state::AppState,
    terminal::SessionKind,
    ui::{self, icon, Icon},
};
use gpui::{div, prelude::*, px, App, Context, Window};

fn sep(cx: &App) -> impl IntoElement {
    let p = ui::palette(cx);
    div().px(px(10.)).text_color(p.fg_faint).child("│")
}

pub fn render(
    ws: &mut Workspace,
    _window: &mut Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    let state = cx.global::<AppState>();
    let theme_name = state.theme.name.clone();
    let mono = ui::mono_font(cx);
    let dir = ws.focused_pane().and_then(|pane| {
        let t = pane.read(cx).terminal.read(cx);
        matches!(t.kind, SessionKind::Local)
            .then(|| t.current_dir())
            .flatten()
    });
    let crumb = dir.map(|d| super::repo::breadcrumb(&d, cx).into_any_element());
    let repo = ws.repo.clone();
    let chip = repo
        .as_ref()
        .map(|r| super::repo::chip(r, cx).into_any_element());

    let mut left = div().flex().items_center().min_w_0().overflow_hidden();
    let mut right = div().flex().items_center().flex_none();

    if let Some(pane) = ws.focused_pane() {
        let view = pane.read(cx);
        let t = view.terminal.read(cx);
        match &t.kind {
            SessionKind::Host(h) => {
                let (c, label) = if t.exited {
                    (p.err, "closed")
                } else {
                    (p.ok, h.protocol.label())
                };
                left = left
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(ui::status_dot(c))
                            .child(label.to_uppercase()),
                    )
                    .child(sep(cx))
                    .child(div().text_color(p.fg_muted).child(h.subtitle()));
            }
            SessionKind::Local => {
                let proc_name = t
                    .foreground_process_name()
                    .unwrap_or_else(|| "shell".into());
                left = left
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(icon(Icon::Terminal, 12., p.fg_dim))
                            .child(proc_name.trim_start_matches('-').to_string()),
                    )
                    .child(sep(cx));
                left = left.children(crumb);
                if let Some(chip) = chip {
                    left = left.child(sep(cx)).child(chip);
                }
            }
        }
        if t.exited {
            left = left
                .child(sep(cx))
                .child(div().text_color(p.err).child(format!(
                    "exited {}",
                    t.exit_code.map(|c| c.to_string()).unwrap_or_default()
                )));
        }
        let offset = t.display_offset();
        if offset > 0 {
            right = right
                .child(
                    div()
                        .id("scrolled")
                        .text_color(p.warn)
                        .cursor_pointer()
                        .child(format!("↑ {offset} lines"))
                        .on_click(|_, w, cx| w.dispatch_action(Box::new(ScrollToBottom), cx)),
                )
                .child(sep(cx));
        }
        right = right
            .child(div().child(format!("{}×{}", t.dims.cols, t.dims.lines)))
            .child(sep(cx));
    }

    if let Some(tab) = ws.active_tab() {
        let n = tab.root.leaves().len();
        if n > 1 {
            right = right
                .child(div().child(format!("{n} panes")))
                .child(sep(cx));
        }
    }

    right = right
        .child(
            div()
                .id("status-theme")
                .flex()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .hover(|s| s.text_color(p.fg))
                .child(icon(Icon::Palette, 12., p.fg_dim))
                .child(theme_name)
                .on_click(|_, w, cx| w.dispatch_action(Box::new(PickTheme), cx)),
        )
        .child(sep(cx))
        .child(div().text_color(p.fg_faint).child("UTF-8"));

    div()
        .id("statusbar")
        .h(px(24.))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .bg(p.bg)
        .text_size(px(11.))
        .font_family(mono)
        .text_color(p.fg_dim)
        .child(left)
        .child(right)
}

pub fn broadcast_banner(
    targets: Vec<String>,
    card: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let p = ui::palette(cx);
    let accent = p.accent;
    let keys = shortcut_for(
        "toggle_broadcast",
        &cx.global::<AppState>().settings.keybindings,
    );
    div()
        .h(px(28.))
        .flex_none()
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(p.accent_soft)
        .when(card, |d| d.rounded(px(8.)).border_1())
        .when(!card, |d| d.border_b_1())
        .border_color(p.accent_line)
        .text_size(px(11.5))
        .text_color(p.accent)
        .child(ui::dot_matrix(
            "broadcast-pip",
            ui::DotPattern::Scan,
            3,
            10.,
            accent,
        ))
        .child("Typing into")
        .children(targets.into_iter().map(|t| {
            div()
                .flex_none()
                .max_w(px(160.))
                .truncate()
                .px(px(6.))
                .h(px(18.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .bg(p.accent.opacity(0.14))
                .font_family(ui::mono_font(cx))
                .text_size(px(10.5))
                .child(t)
        }))
        .child(div().flex_1())
        .when_some(keys, |d, k| {
            d.child(
                div()
                    .text_size(px(10.5))
                    .font_family(ui::mono_font(cx))
                    .text_color(p.accent.opacity(0.7))
                    .child(k),
            )
        })
        .child(
            div()
                .id("stop-broadcast")
                .px(px(8.))
                .h(px(20.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(p.accent_soft))
                .child("Stop")
                .on_click(|_, w, cx| w.dispatch_action(Box::new(ToggleBroadcast), cx)),
        )
}
