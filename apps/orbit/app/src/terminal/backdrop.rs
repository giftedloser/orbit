//! A single print per window. Splitting, switching tabs and moving dividers
//! only change the clipping rectangle, never the image or the motion clock.
use crate::{
    state::AppState,
    ui::backdrop::{self, Look, Slice},
};
use gpui::{
    canvas, point, prelude::*, px, AnyElement, App, Bounds, ContentMask, RenderImage, Window,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(crate) struct WindowBackdrop(Rc<RefCell<State>>);
type Key = (Look, (u32, u32));

#[derive(Default)]
struct State {
    print: Option<(Key, Arc<RenderImage>)>,
    wanted: Option<Key>,
    rendering: bool,
    fade: BackdropFade,
    clock: Clock,
    phase: f32,
}

#[derive(Default)]
struct Clock {
    last: Option<Instant>,
    elapsed: Duration,
}

impl Clock {
    fn step(&mut self, now: Instant, running: bool) -> f32 {
        if running {
            if let Some(last) = self.last.replace(now) {
                // Never catch up a long UI stall or a sleeping machine.
                self.elapsed += now
                    .saturating_duration_since(last)
                    .min(Duration::from_millis(100));
            }
        } else {
            self.last = None;
        }
        (self.elapsed.as_secs_f64() / 24.).fract() as f32
    }
}

impl WindowBackdrop {
    pub fn pause(&self) {
        self.0.borrow_mut().clock.last = None;
    }

    pub fn prepare(&self, window: &mut Window, cx: &App) {
        let state = cx.global::<AppState>();
        let a = &state.settings.appearance;
        let mut scene = self.0.borrow_mut();
        let Some(look) = Look::new(&a.backdrop, &state.theme) else {
            scene.wanted = None;
            scene.fade = BackdropFade::Still;
            scene.clock = Clock::default();
            if let Some((_, image)) = scene.print.take() {
                let _ = window.drop_image(image);
            }
            return;
        };
        let still = super::fx::still();
        // Only the ring prints differently when live; `live` also checks the
        // host's still flag, which Orbit wires to `fx::still`.
        let look = look.live(a.backdrop_motion);
        let view = window.viewport_size();
        let scale = window.scale_factor();
        let size = (
            (f32::from(view.width) * scale).round() as u32,
            (f32::from(view.height) * scale).round() as u32,
        );
        let key = (look, size);
        scene.wanted = Some(key);
        let current = scene.print.as_ref().map(|(k, _)| *k);
        let changed = current.is_some_and(|(l, _)| l != look);
        if changed && !matches!(scene.fade, BackdropFade::Dimming(_)) {
            scene.fade = BackdropFade::Dimming(Instant::now());
        } else if !changed && matches!(scene.fade, BackdropFade::Dimming(_)) {
            scene.fade = BackdropFade::Rising(Instant::now(), scene.fade.level());
        }
        let running = current.is_some_and(|(l, _)| l.moving_ring) && window.is_window_active();
        scene.phase = scene.clock.step(Instant::now(), running);
        if scene.fade.moving() && !still {
            window.request_animation_frame();
        }
        if current == Some(key) || size.0 == 0 || size.1 == 0 {
            return;
        }
        let slice = Slice {
            window: size,
            origin: (0, 0),
            size,
        };
        if still {
            if let Some(image) = backdrop::image(look, slice) {
                scene.install(key, image, window);
            }
            return;
        }
        if scene.rendering {
            return;
        }
        scene.rendering = true;
        let weak = Rc::downgrade(&self.0);
        let delay = if changed {
            150
        } else if current.is_some() {
            55
        } else {
            0
        };
        window
            .spawn(cx, async move |cx| {
                if delay > 0 {
                    cx.background_executor()
                        .timer(Duration::from_millis(delay))
                        .await;
                }
                let Some(shared) = weak.upgrade() else { return };
                // Only one job can run. If a resize overtakes it, service the
                // latest request on the next frame instead of queuing old sizes.
                let image = if shared.borrow().wanted == Some(key) {
                    cx.background_executor()
                        .spawn(async move { backdrop::image(look, slice) })
                        .await
                } else {
                    None
                };
                let _ = cx.update(|w, _| {
                    let mut scene = shared.borrow_mut();
                    scene.rendering = false;
                    if scene.wanted == Some(key) {
                        if let Some(image) = image {
                            scene.install(key, image, w);
                        } else {
                            return;
                        }
                    }
                    w.refresh();
                });
            })
            .detach();
    }

    pub fn layer(&self, cx: &App) -> Option<AnyElement> {
        let scene = self.0.borrow();
        let ((look, made), image) = scene.print.as_ref()?.clone();
        let state = cx.global::<AppState>();
        let hidden = if super::fx::still() {
            0.
        } else {
            scene.fade.level()
        };
        let motion = state.settings.appearance.backdrop_motion;
        let strength = state.settings.appearance.backdrop_strength * (1. - hidden);
        let cover = state.palette.terminal.alpha(1. - strength);
        let phase = scene.phase;
        Some(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| {
                    let viewport = Bounds::new(point(px(0.), px(0.)), w.viewport_size());
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        let _ = w.paint_image(
                            viewport,
                            gpui::Corners::default(),
                            image.clone(),
                            0,
                            false,
                        );
                        if look.moving_ring {
                            backdrop::paint_satellite(bounds, w, cx, image, phase, made);
                        } else if motion {
                            // The Moon, Comet, Eclipse and Parallax scenes.
                            backdrop::paint_live(look, &image, viewport, bounds, made, w, cx);
                        }
                        w.paint_quad(gpui::fill(bounds, cover));
                    });
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }
}

impl State {
    fn install(&mut self, key: Key, image: Arc<RenderImage>, window: &mut Window) {
        if let Some(((previous, _), old)) = self.print.replace((key, image)) {
            if previous != key.0 {
                self.fade = BackdropFade::Rising(Instant::now(), self.fade.level());
            }
            let _ = window.drop_image(old);
        }
    }
}

/// How hidden the window's backdrop is while its picture changes.
#[derive(Clone, Copy, Default)]
enum BackdropFade {
    #[default]
    Still,
    /// The old picture going (since when).
    Dimming(Instant),
    /// The new one arriving (since when, and how hidden it started).
    Rising(Instant, f32),
}

impl BackdropFade {
    const DIM_MS: f32 = 160.0;
    const RISE_MS: f32 = 360.0;

    /// 0 shows the picture fully, 1 hides it.
    fn level(self) -> f32 {
        match self {
            BackdropFade::Still => 0.0,
            BackdropFade::Dimming(at) => {
                (at.elapsed().as_secs_f32() * 1000.0 / Self::DIM_MS).min(1.0)
            }
            BackdropFade::Rising(at, from) => {
                let t = (at.elapsed().as_secs_f32() * 1000.0 / Self::RISE_MS).min(1.0);
                from * (1.0 - t * t * (3.0 - 2.0 * t))
            }
        }
    }

    fn moving(self) -> bool {
        match self {
            BackdropFade::Still => false,
            BackdropFade::Dimming(at) => at.elapsed().as_secs_f32() * 1000.0 < Self::DIM_MS,
            BackdropFade::Rising(at, _) => at.elapsed().as_secs_f32() * 1000.0 < Self::RISE_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_holds_the_exact_light_position_until_resume() {
        let mut clock = Clock::default();
        let t = Instant::now();
        assert_eq!(clock.step(t, true), 0.);
        let p = clock.step(t + Duration::from_millis(50), true);
        assert!(p > 0.);
        assert_eq!(clock.step(t + Duration::from_secs(10), false), p);
        assert_eq!(clock.step(t + Duration::from_secs(60), true), p);
        assert!(clock.step(t + Duration::from_millis(60050), true) > p);
    }
}
