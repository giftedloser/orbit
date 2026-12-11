//! Tooltips: a title, optional detail lines, optional shortcut chip. They
//! open at the pointer, or beside their control for an app that asks with
//! `Tipped`.

use super::{kbd, mono_font, palette, ui_font};
use gpui::{
    canvas, div, point, prelude::*, px, AnyElement, AnyView, App, AvailableSpace, Bounds, Context,
    Global, Pixels, Point, SharedString, Size, StatefulInteractiveElement, Window,
};
use std::{cell::Cell, rc::Rc};

pub struct Tip {
    pub title: SharedString,
    /// Quieter lines under the title; `true` sets them in the mono face
    /// (paths, commands).
    pub detail: Vec<(SharedString, bool)>,
    pub keys: Option<String>,
    /// Widest it grows; long code lines are cut short to fit. A narrow
    /// window (a dock) sets this below its own width so nothing is clipped.
    pub max_width: f32,
    /// The control it's beside; without one it opens at the pointer.
    at: Option<Anchor>,
}

/// Where a tooltip opens from its control, when there's room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipSide {
    Above,
    /// Far enough down to clear the pointer, which hangs below its point.
    Below,
    /// This far from the control's right side.
    Right(f32),
}

#[derive(Clone, Copy)]
struct Anchor {
    control: Bounds<Pixels>,
    side: TipSide,
}

/// The control whose tooltip is being made.
#[derive(Default)]
struct Opening(Option<Anchor>);

impl Global for Opening {}

/// Between a tooltip and its control.
const NEAR: f32 = 6.;
/// The same under a control, past the pointer.
const CLEAR: f32 = 18.;

/// Where a tooltip of `size` goes in a window of `view`: on the side asked
/// for, across from it when that's cut off, else wherever it fits.
fn place(at: Anchor, size: Size<Pixels>, view: Size<Pixels>) -> Point<Pixels> {
    let f = f32::from;
    let (x0, y0) = (f(at.control.left()), f(at.control.top()));
    let (x1, y1) = (f(at.control.right()), f(at.control.bottom()));
    let (w, h) = (f(size.width), f(size.height));
    let (vw, vh) = (f(view.width), f(view.height));
    let out = match at.side {
        TipSide::Right(out) => out,
        _ => NEAR,
    };
    let above = ((x0 + x1 - w) / 2., y0 - NEAR - h);
    let below = ((x0 + x1 - w) / 2., y1 + CLEAR);
    let right = (x1 + out, (y0 + y1 - h) / 2.);
    let left = (x0 - out - w, (y0 + y1 - h) / 2.);
    let order = match at.side {
        TipSide::Above => [above, below, right, left],
        TipSide::Below => [below, above, right, left],
        TipSide::Right(_) => [right, left, below, above],
    };
    // Along its control it only slides to stay in; away from it, it must fit.
    let fits = |&(x, y): &(f32, f32)| {
        if (x, y) == right || (x, y) == left {
            x >= 0. && x + w <= vw
        } else {
            y >= 0. && y + h <= vh
        }
    };
    let (x, y) = order.into_iter().find(fits).unwrap_or(order[0]);
    let keep = |v: f32, size: f32, room: f32| v.min(room - size - 4.).max(4.);
    point(px(keep(x, w, vw)), px(keep(y, h, vh)))
}

/// A control whose tooltip opens beside it and stays there, wherever on it
/// the pointer is.
pub trait Tipped: Sized {
    fn tip_at(
        self,
        side: TipSide,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self;

    fn tip_above(self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.tip_at(TipSide::Above, build)
    }

    fn tip_below(self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.tip_at(TipSide::Below, build)
    }
}

impl<T: StatefulInteractiveElement + ParentElement> Tipped for T {
    fn tip_at(
        self,
        side: TipSide,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        let place: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let seen = place.clone();
        self.child(
            canvas(move |b, _, _| seen.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .tooltip(move |window, cx| {
            let control = place.get();
            cx.set_global(Opening(Some(Anchor { control, side })));
            build(window, cx)
        })
    }
}

impl Tip {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Tip {
            title: title.into(),
            detail: Vec::new(),
            keys: None,
            max_width: 360.,
            at: None,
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
            let at = match cx.has_global::<Opening>() {
                true => cx.global_mut::<Opening>().0.take(),
                false => None,
            };
            let tip = Tip {
                title: title.clone(),
                detail: detail.clone(),
                keys: keys.clone(),
                max_width,
                at,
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
        let bubble = div()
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
            }));
        let Some(at) = self.at else {
            return bubble.into_any_element();
        };
        // GPUI puts its tooltips at the pointer, so this one takes no room
        // there and draws itself where it belongs.
        canvas(
            move |_, window, cx| {
                let mut bubble: AnyElement = bubble.into_any_element();
                let size = bubble.layout_as_root(AvailableSpace::min_size(), window, cx);
                let to = place(at, size, window.viewport_size());
                bubble.prepaint_at(to, window, cx);
                bubble
            },
            |_, mut bubble, window, cx| bubble.paint(window, cx),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    /// Where a 60 by 24 tip goes for a 24-point control at `x`, `y`, in a
    /// 400 by 300 window.
    fn put(side: TipSide, x: f32, y: f32) -> (f32, f32) {
        let control = Bounds::new(point(px(x), px(y)), size(px(24.), px(24.)));
        let to = place(
            Anchor { control, side },
            size(px(60.), px(24.)),
            size(px(400.), px(300.)),
        );
        (to.x.into(), to.y.into())
    }

    #[test]
    fn a_tip_sits_centred_beside_its_control() {
        assert_eq!(put(TipSide::Above, 200., 100.), (182., 70.));
        assert_eq!(put(TipSide::Below, 200., 100.), (182., 142.));
        assert_eq!(put(TipSide::Right(10.), 200., 100.), (234., 100.));
    }

    #[test]
    fn a_tip_with_no_room_goes_to_the_other_side() {
        assert_eq!(put(TipSide::Above, 200., 10.), (182., 52.));
        assert_eq!(put(TipSide::Below, 200., 270.), (182., 240.));
        assert_eq!(put(TipSide::Right(10.), 370., 100.), (300., 100.));
        // Near a side it slides along its control.
        assert_eq!(put(TipSide::Above, 0., 100.).0, 4.);
        assert_eq!(put(TipSide::Above, 376., 100.).0, 336.);
    }

    #[test]
    fn a_window_with_no_room_over_or_under_has_it_at_the_side() {
        let control = Bounds::new(point(px(40.), px(12.)), size(px(24.), px(24.)));
        let side = TipSide::Above;
        let to = place(
            Anchor { control, side },
            size(px(60.), px(24.)),
            size(px(400.), px(48.)),
        );
        assert_eq!((f32::from(to.x), f32::from(to.y)), (70., 12.));
    }
}
