//! Tooltips: a title, optional detail lines, optional shortcut chip.

use super::{kbd, mono_font, palette, ui_font};
use gpui::{div, prelude::*, px, AnyView, App, Context, SharedString, Window};

pub struct Tip {
    pub title: SharedString,
    /// Quieter lines under the title; `true` sets them in the mono face
    /// (paths, commands).
    pub detail: Vec<(SharedString, bool)>,
    pub keys: Option<String>,
    /// Widest it grows; long code lines are cut short to fit. A narrow
    /// window (a dock) sets this below its own width so nothing is clipped.
    pub max_width: f32,
}

impl Tip {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Tip {
            title: title.into(),
            detail: Vec::new(),
            keys: None,
            max_width: 360.,
        }
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.max_width = w;
        self
    }

    pub fn line(mut self, text: impl Into<SharedString>) -> Self {
        self.detail.push((text.into(), false));
        self
    }

    pub fn code(mut self, text: impl Into<SharedString>) -> Self {
        self.detail.push((text.into(), true));
        self
    }

    pub fn keys(mut self, keys: Option<String>) -> Self {
        self.keys = keys;
        self
    }

    /// As a `.tooltip(…)` builder.
    pub fn build(self) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let (title, detail, keys, max_width) = (self.title, self.detail, self.keys, self.max_width);
        move |_, cx| {
            let tip = Tip {
                title: title.clone(),
                detail: detail.clone(),
                keys: keys.clone(),
                max_width,
            };
            cx.new(|_| tip).into()
        }
    }
}

/// A one-line tooltip showing the current shortcut for a named binding.
pub fn tip_for(
    label: impl Into<SharedString>,
    binding: &str,
    cx: &App,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    tip(label, crate::host::shortcut(cx, binding))
}

/// A one-line tooltip with an optional shortcut.
pub fn tip(
    label: impl Into<SharedString>,
    keys: Option<String>,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    Tip::new(label).keys(keys).build()
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mono = mono_font(cx);
        div()
            .max_w(px(self.max_width))
            .px(px(8.))
            .py(px(5.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .rounded(px(6.))
            .bg(p.panel_2)
            .border_1()
            .border_color(p.line_strong)
            .shadow_md()
            .text_size(px(11.5))
            .text_color(p.fg)
            .font_family(ui_font(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().child(self.title.clone()))
                    .when_some(self.keys.clone(), |d, k| d.child(kbd(k, cx))),
            )
            .children(self.detail.iter().map(|(t, code)| {
                div()
                    .text_size(px(if *code { 11. } else { 11.5 }))
                    .text_color(p.fg_dim)
                    .when(*code, |d| d.font_family(mono.clone()).truncate())
                    .child(t.clone())
            }))
    }
}
