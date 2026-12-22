//! Interface animation: timing helpers and the state of the effects drawn on the spectrogram.
//!
//! "Reduce motion" is stored as an egui animation time of zero, so it also covers egui's own
//! animations. Every effect here asks for repaints only while something is still moving.
use eframe::egui::{self, Context, Id};
use std::time::Duration;

/// Repaint interval of slow effects (LED pulse, progress bar): cheap next to running analysis.
const SLOW_FRAME: Duration = Duration::from_millis(40);
/// Repaint interval of effects the eye follows across the screen.
const FAST_FRAME: Duration = Duration::from_millis(16);
const FADE_SECONDS: f64 = 0.35;
const SCROLL_SECONDS: f64 = 0.35;
const FLASH_SECONDS: f64 = 1.1;

pub fn set_reduced(ctx: &Context, reduced: bool) {
    let wanted = if reduced {
        0.
    } else {
        egui::Style::default().animation_time
    };
    if ctx.global_style().animation_time != wanted {
        ctx.all_styles_mut(|style| style.animation_time = wanted);
    }
}

pub fn enabled(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.
}

pub fn fast_repaint(ctx: &Context) {
    ctx.request_repaint_after(FAST_FRAME);
}

/// A slow 0..1 wave for "working" lights; steady at 1 when motion is reduced.
pub fn pulse(ctx: &Context) -> f32 {
    if !enabled(ctx) {
        return 1.;
    }
    ctx.request_repaint_after(SLOW_FRAME);
    let phase = ctx.input(|i| i.time) / 1.5 * std::f64::consts::TAU;
    (0.5 + 0.5 * phase.cos()) as f32
}

/// Moves `shown` towards `target`. Going back (another file, a new job) is immediate.
fn approach(shown: f32, target: f32, dt: f32) -> f32 {
    if target <= shown {
        return target;
    }
    let next = shown + (target - shown) * (1. - (-9. * dt).exp());
    if target - next < 0.002 { target } else { next }
}

/// A growing 0..1 value that glides instead of jumping.
pub fn eased_progress(ctx: &Context, id: Id, target: f32) -> f32 {
    if !enabled(ctx) {
        return target;
    }
    let now = ctx.input(|i| i.time);
    let (shown, at) = ctx
        .data(|d| d.get_temp::<(f32, f64)>(id))
        .unwrap_or((target, now));
    let shown = approach(shown, target, (now - at).clamp(0., 0.1) as f32);
    ctx.data_mut(|d| d.insert_temp(id, (shown, now)));
    if shown < target {
        ctx.request_repaint_after(SLOW_FRAME);
    }
    shown
}

/// The played position, advanced by the clock between the steps in which the sound card
/// takes audio, so that the playhead does not move in jerks.
#[derive(Default)]
struct Glide {
    last: Option<GlideStep>,
}
#[derive(Clone, Copy)]
struct GlideStep {
    shown: f64,
    raw: f64,
    raw_at: f64,
    at: f64,
}
impl Glide {
    fn step(&mut self, raw: f64, now: f64) -> f64 {
        let fresh = GlideStep {
            shown: raw,
            raw,
            // Nothing heard yet from here: wait for the first block.
            raw_at: f64::NEG_INFINITY,
            at: now,
        };
        let step = match self.last {
            Some(last) if (raw - last.shown).abs() < 0.25 && now - last.at < 0.25 => {
                let raw_at = if raw != last.raw { now } else { last.raw_at };
                // Audio still arriving? Before the first sound and after the last it is not.
                let running = now - raw_at < 0.12;
                let predicted = last.shown + if running { now - last.at } else { 0. };
                GlideStep {
                    // Never backwards; the error left over is worked off gradually.
                    shown: (predicted + (raw - predicted) * 0.1).max(last.shown),
                    raw,
                    raw_at,
                    at: now,
                }
            }
            _ => fresh,
        };
        self.last = Some(step);
        step.shown
    }
}

struct Scroll {
    from: [f32; 2],
    to: [f32; 2],
    /// What this animation last wrote: anything else means the user changed the view.
    written: [f32; 2],
    start: f64,
}

/// The overview image that is fading out under a freshly rendered detail image.
pub struct Fade {
    pub texture: egui::TextureHandle,
    /// Part of the image that was on screen (fractions of its width).
    pub window: [f32; 2],
    start: f64,
}

/// Effects on the spectrogram of the selected file.
#[derive(Default)]
pub struct SpectrumMotion {
    glide: Glide,
    previous: Option<f64>,
    scroll: Option<Scroll>,
    pub fade: Option<Fade>,
    flash: Option<(f64, f64)>,
    reveal: Option<(f32, f64)>,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl SpectrumMotion {
    /// The playhead to draw. `playing` is false while stopped: then it is exactly `raw`.
    pub fn playhead(&mut self, ctx: &Context, raw: Option<f64>, playing: bool) -> Option<f64> {
        let raw = raw?;
        if !playing || !enabled(ctx) {
            self.glide.last = None;
            return Some(raw);
        }
        Some(self.glide.step(raw, ctx.input(|i| i.time)))
    }

    /// Turns the page of a zoomed view when the sound being played runs out of it. Only a
    /// playhead crossing the right edge does so: a view chosen elsewhere is left alone.
    pub fn follow(
        &mut self,
        ctx: &Context,
        zoom: &mut [f32; 2],
        playhead: Option<f64>,
        total: f64,
        allowed: bool,
    ) {
        let now = ctx.input(|i| i.time);
        let previous = std::mem::replace(&mut self.previous, playhead.filter(|_| allowed));
        if let Some(scroll) = &mut self.scroll {
            if scroll.written != *zoom || !allowed {
                self.scroll = None;
            } else {
                let t = if enabled(ctx) {
                    smooth((now - scroll.start) / SCROLL_SECONDS)
                } else {
                    1.
                };
                *zoom = if t >= 1. {
                    scroll.to
                } else {
                    [0, 1].map(|i| scroll.from[i] + (scroll.to[i] - scroll.from[i]) * t as f32)
                };
                scroll.written = *zoom;
                if t >= 1. {
                    self.scroll = None;
                } else {
                    fast_repaint(ctx);
                }
                return;
            }
        }
        let (Some(previous), Some(playhead)) = (previous, playhead) else {
            return;
        };
        let end = f64::from(zoom[1]) * total;
        let span = zoom[1] - zoom[0];
        if !allowed || zoom[1] >= 1. || total <= 0. || previous > end || playhead <= end {
            return;
        }
        let start = ((playhead / total) as f32 - span * 0.02).clamp(0., (1. - span).max(0.));
        let to = [start, (start + span).min(1.)];
        if enabled(ctx) {
            self.scroll = Some(Scroll {
                from: *zoom,
                to,
                written: *zoom,
                start: now,
            });
            fast_repaint(ctx);
        } else {
            *zoom = to;
        }
    }

    /// Keeps the image on screen to fade it out under the one about to replace it.
    pub fn begin_fade(&mut self, ctx: &Context, texture: egui::TextureHandle, window: [f32; 2]) {
        self.fade = enabled(ctx).then(|| Fade {
            texture,
            window,
            start: ctx.input(|i| i.time),
        });
    }
    /// Opacity of the new image; drops the old one when it is fully covered.
    pub fn fade_in(&mut self, ctx: &Context) -> f32 {
        let Some(fade) = &self.fade else {
            return 1.;
        };
        let t = smooth((ctx.input(|i| i.time) - fade.start) / FADE_SECONDS);
        if t >= 1. {
            self.fade = None;
        } else {
            fast_repaint(ctx);
        }
        t as f32
    }

    /// Lights up the finding that starts at `time`.
    pub fn flash(&mut self, ctx: &Context, time: f64) {
        self.flash = enabled(ctx).then(|| (time, ctx.input(|i| i.time)));
    }
    /// The finding to light up and how strongly (1..0).
    pub fn flash_now(&mut self, ctx: &Context) -> Option<(f64, f32)> {
        let (time, start) = self.flash?;
        let t = (ctx.input(|i| i.time) - start) / FLASH_SECONDS;
        if t >= 1. {
            self.flash = None;
            return None;
        }
        fast_repaint(ctx);
        Some((time, (1. - smooth(t)) as f32))
    }

    /// How much of the image (0..1) to uncover while it is being built; `None` when nothing
    /// is left to do. A file opened complete is shown at once.
    pub fn reveal(&mut self, ctx: &Context, decoded: f32, complete: bool) -> Option<f32> {
        if !enabled(ctx) || (complete && self.reveal.is_none()) {
            self.reveal = None;
            return None;
        }
        let now = ctx.input(|i| i.time);
        let target = if complete { 1. } else { decoded.clamp(0., 1.) };
        let (shown, at) = self.reveal.unwrap_or((0., now));
        let shown = approach(shown, target, (now - at).clamp(0., 0.1) as f32);
        if complete && shown >= 1. {
            self.reveal = None;
            return None;
        }
        self.reveal = Some((shown, now));
        ctx.request_repaint_after(if shown < target {
            FAST_FRAME * 2
        } else {
            SLOW_FRAME
        });
        Some(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `body` in one frame at `time`.
    fn at(ctx: &Context, time: f64, mut body: impl FnMut(&Context)) {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| body(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn the_playhead_moves_evenly_although_the_sound_card_takes_audio_in_blocks() {
        let mut glide = Glide::default();
        let (block, frame) = (0.04, 1. / 60.);
        let mut last = glide.step(0., 0.);
        let mut steps = Vec::new();
        for i in 1..240 {
            let now = i as f64 * frame;
            let raw = (now / block).floor() * block;
            let shown = glide.step(raw, now);
            assert!((shown - raw).abs() < 0.06, "{shown} strays from {raw}");
            steps.push(shown - last);
            last = shown;
        }
        for step in &steps[30..] {
            assert!((0.4 * frame..1.6 * frame).contains(step), "jerk of {step}");
        }
    }

    #[test]
    fn the_playhead_waits_for_the_first_sound_and_jumps_on_a_seek() {
        let mut glide = Glide::default();
        let mut shown = 0.;
        for i in 0..120 {
            shown = glide.step(5., i as f64 / 60.);
        }
        assert!((shown - 5.).abs() < 0.13, "ran ahead to {shown}");
        assert_eq!(glide.step(90., 2.01), 90.);
        assert_eq!(glide.step(10., 2.03), 10.);
    }

    #[test]
    fn a_zoomed_view_turns_the_page_when_playback_leaves_it() {
        let ctx = Context::default();
        let mut motion = SpectrumMotion::default();
        let mut zoom = [0.1, 0.2];
        for i in 0..60 {
            let time = i as f64 / 60.;
            at(&ctx, time, |ctx| {
                motion.follow(ctx, &mut zoom, Some(19.9 + time), 100., true);
            });
        }
        assert!((zoom[1] - zoom[0] - 0.1).abs() < 1e-5, "{zoom:?}");
        assert!(zoom[0] > 0.19 && zoom[0] < 0.2, "{zoom:?}");
    }

    #[test]
    fn a_view_the_user_chose_is_not_scrolled_away() {
        let ctx = Context::default();
        set_reduced(&ctx, true);
        let mut motion = SpectrumMotion::default();
        // Playing at 50 s while looking at 10..20 s.
        let mut zoom = [0.1, 0.2];
        for i in 0..10 {
            at(&ctx, i as f64 / 60., |ctx| {
                motion.follow(ctx, &mut zoom, Some(50. + i as f64), 100., true);
            });
        }
        assert_eq!(zoom, [0.1, 0.2]);
        // Reduced motion still follows, without the animation.
        at(&ctx, 1., |ctx| {
            motion.follow(ctx, &mut zoom, Some(19.9), 100., true);
            motion.follow(ctx, &mut zoom, Some(20.1), 100., true);
        });
        assert!(zoom[0] > 0.19, "{zoom:?}");
        // Zooming by hand during a scroll wins.
        set_reduced(&ctx, false);
        at(&ctx, 2., |ctx| {
            let end = f64::from(zoom[1]) * 100.;
            motion.follow(ctx, &mut zoom, Some(end - 0.1), 100., true);
            motion.follow(ctx, &mut zoom, Some(end + 0.1), 100., true);
        });
        assert!(motion.scroll.is_some());
        zoom = [0.6, 0.7];
        at(&ctx, 2.1, |ctx| {
            motion.follow(ctx, &mut zoom, Some(30.2), 100., true);
        });
        assert_eq!(zoom, [0.6, 0.7]);
    }

    #[test]
    fn progress_glides_forward_and_restarts_at_once() {
        let ctx = Context::default();
        let id = Id::unique("test");
        let mut shown = 0.;
        at(&ctx, 0., |ctx| shown = eased_progress(ctx, id, 0.2));
        assert_eq!(shown, 0.2);
        at(&ctx, 0.04, |ctx| shown = eased_progress(ctx, id, 0.8));
        assert!(shown > 0.2 && shown < 0.8, "{shown}");
        at(&ctx, 0.08, |ctx| shown = eased_progress(ctx, id, 0.1));
        assert_eq!(shown, 0.1);
        set_reduced(&ctx, true);
        at(&ctx, 0.12, |ctx| shown = eased_progress(ctx, id, 0.9));
        assert_eq!(shown, 0.9);
    }

    #[test]
    fn a_cached_spectrum_appears_at_once_and_a_new_one_is_uncovered() {
        let ctx = Context::default();
        let mut motion = SpectrumMotion::default();
        at(&ctx, 0., |ctx| {
            assert_eq!(motion.reveal(ctx, 1., true), None)
        });
        at(&ctx, 0.05, |ctx| {
            assert_eq!(motion.reveal(ctx, 0.4, false), Some(0.));
        });
        for i in 1..60 {
            at(&ctx, 0.05 + i as f64 / 30., |ctx| {
                motion.reveal(ctx, 0.4, false);
            });
        }
        at(&ctx, 2.1, |ctx| {
            assert_eq!(motion.reveal(ctx, 0.4, false), Some(0.4));
        });
        let mut last = Some(0.);
        for i in 1..60 {
            at(&ctx, 2.1 + i as f64 / 30., |ctx| {
                last = motion.reveal(ctx, 1., true)
            });
        }
        assert_eq!(last, None, "the cover must go away");
    }

    #[test]
    fn a_flash_ends_and_reduced_motion_has_none() {
        let ctx = Context::default();
        let mut motion = SpectrumMotion::default();
        at(&ctx, 0., |ctx| motion.flash(ctx, 12.));
        at(&ctx, 0.1, |ctx| {
            let (time, strength) = motion.flash_now(ctx).unwrap();
            assert!(time == 12. && strength > 0.8);
        });
        at(&ctx, 2., |ctx| assert!(motion.flash_now(ctx).is_none()));
        set_reduced(&ctx, true);
        at(&ctx, 3., |ctx| {
            motion.flash(ctx, 12.);
            assert!(motion.flash_now(ctx).is_none());
            assert_eq!(pulse(ctx), 1.);
        });
    }
}
