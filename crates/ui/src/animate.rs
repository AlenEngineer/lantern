//! Domain-free animation curves, colour blending, and widget micro-interaction
//! helpers shared by `lantern-ui` controls and the app's domain motion layer.
//!
//! Every animation here is short and one-shot: nothing loops, and widgets ask
//! for frames only while a transition is in progress.

use std::time::{Duration, Instant};

use iced::Color;

/// Default duration of a hover veil fade-in / fade-out.
pub const HOVER_DURATION: Duration = Duration::from_millis(110);
/// Default duration of a press tint settle.
pub const PRESS_DURATION: Duration = Duration::from_millis(70);

/// Global motion preferences shared by widget micro-interactions and domain
/// animations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionConfig {
    /// When `true`, every transition snaps immediately to its end state.
    pub still: bool,
    /// Time multiplier (1.0 = normal speed; >1.0 slows animations for inspection).
    pub slow: f32,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            still: false,
            slow: 1.0,
        }
    }
}

impl MotionConfig {
    /// Reads `LANTERN_MOTION_SLOW` from the environment, falling back to `1.0`.
    pub fn from_env() -> Self {
        let slow = std::env::var("LANTERN_MOTION_SLOW")
            .ok()
            .and_then(|times| times.parse::<f32>().ok())
            .filter(|times| times.is_finite() && *times > 0.0)
            .unwrap_or(1.0);
        Self { still: false, slow }
    }

    /// Scales `duration` by `slow`, or returns `Duration::ZERO` when `still`.
    pub fn scale(self, duration: Duration) -> Duration {
        if self.still {
            Duration::ZERO
        } else {
            Duration::from_secs_f32(duration.as_secs_f32() * self.slow)
        }
    }
}

/// Linearly interpolates between `from` and `to` at `t` (0.0..=1.0).
pub fn between(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// Blends `from` toward `to` by `t`, channel by channel.
pub fn blend(from: Color, to: Color, t: f32) -> Color {
    Color {
        r: between(from.r, to.r, t),
        g: between(from.g, to.g, t),
        b: between(from.b, to.b, t),
        a: between(from.a, to.a, t),
    }
}

/// Cubic ease-out: fast at first, settling smoothly to rest.
pub fn ease(far: f32) -> f32 {
    1.0 - (1.0 - far.clamp(0.0, 1.0)).powi(3)
}

/// A shake of the head over `t` from 0 to 1: five pixels one way, back,
/// fewer the other way, and still at the end.
pub fn shake(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    -5.0 * (t * std::f32::consts::TAU).sin() * (1.0 - t)
}

/// Staggered overshoot curve for radial/pop-out items (`n` of `of` at `t`).
/// Returns 0 before the item starts, overshoots briefly, and settles at 1.
pub fn bubble(t: f32, n: usize, of: usize) -> f32 {
    const POP: f32 = 0.6;
    let late = match of {
        0 | 1 => 0.0,
        of => (1.0 - POP) * n as f32 / (of - 1) as f32,
    };
    let x = ((t - late) / POP).clamp(0.0, 1.0);
    const BACK: f32 = 1.9;
    let x = x - 1.0;
    1.0 + (BACK + 1.0) * x * x * x + BACK * x * x
}

/// A number on its way from where it was to where it should be: evenly,
/// or fast at first and settling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: f32,
    /// The target value this glide is moving toward.
    pub to: f32,
    since: Instant,
    length: Duration,
    eased: bool,
}

impl Glide {
    /// Already settled at `to`.
    pub fn at(to: f32, now: Instant) -> Glide {
        Glide {
            from: to,
            to,
            since: now,
            length: Duration::ZERO,
            eased: false,
        }
    }

    /// Starts gliding from `from` to `to` over `length`, beginning at `now`.
    pub fn new(from: f32, to: f32, now: Instant, length: Duration, eased: bool) -> Glide {
        Glide {
            from,
            to,
            since: now,
            length,
            eased,
        }
    }

    /// Redirects the glide from its current value at `now` toward `to`.
    pub fn towards(self, to: f32, now: Instant, length: Duration, eased: bool) -> Glide {
        Glide::new(self.shown(now), to, now, length, eased)
    }

    fn far(&self, now: Instant) -> f32 {
        match self.length.is_zero() {
            true => 1.0,
            false => (now.saturating_duration_since(self.since).as_secs_f32()
                / self.length.as_secs_f32())
            .clamp(0.0, 1.0),
        }
    }

    /// Current interpolated value at `now`.
    pub fn shown(&self, now: Instant) -> f32 {
        let far = self.far(now);
        between(self.from, self.to, if self.eased { ease(far) } else { far })
    }

    /// Returns `true` while the glide has not yet reached `to`.
    pub fn moving(&self, now: Instant) -> bool {
        self.far(now) < 1.0
    }

    /// When this glide will have moved at least `least` further from its
    /// position at `now`, or `None` once settled.
    pub fn when_moved(&self, least: f32, now: Instant) -> Option<Instant> {
        self.moving(now).then_some(())?;
        if self.eased {
            return Some(now);
        }
        let speed = (self.to - self.from).abs() / self.length.as_secs_f32();
        let wait = Duration::try_from_secs_f32(least / speed).unwrap_or(self.length);
        Some((now + wait).min(self.since + self.length))
    }
}

/// Widget-local hover and press transition state.
///
/// Designed to live inside an iced widget's `tree::State` so any interactive
/// control gets smooth hover/press micro-interactions with zero app-level
/// fields and zero redraws at rest.
#[derive(Debug, Clone, Copy)]
pub struct HoverPress {
    hover: Glide,
    press: Glide,
    hovered: bool,
    pressed: bool,
}

impl Default for HoverPress {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            hover: Glide::at(0.0, now),
            press: Glide::at(0.0, now),
            hovered: false,
            pressed: false,
        }
    }
}

impl HoverPress {
    /// Updates target hover/press flags, starting a glide only when a flag
    /// changes. Returns `true` if a redraw should be scheduled.
    pub fn set(
        &mut self,
        hovered: bool,
        pressed: bool,
        now: Instant,
        config: MotionConfig,
    ) -> bool {
        let mut changed = false;
        if hovered != self.hovered {
            self.hovered = hovered;
            let target = if hovered { 1.0 } else { 0.0 };
            self.hover = self
                .hover
                .towards(target, now, config.scale(HOVER_DURATION), true);
            changed = true;
        }
        if pressed != self.pressed {
            self.pressed = pressed;
            let target = if pressed { 1.0 } else { 0.0 };
            self.press = self
                .press
                .towards(target, now, config.scale(PRESS_DURATION), true);
            changed = true;
        }
        changed
    }

    /// Current hover progress (`0.0` at rest, `1.0` fully hovered).
    pub fn hover_t(&self, now: Instant) -> f32 {
        self.hover.shown(now)
    }

    /// Current press progress (`0.0` released, `1.0` fully pressed).
    pub fn press_t(&self, now: Instant) -> f32 {
        self.press.shown(now)
    }

    /// Returns `true` while either hover or press is still transitioning.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.hover.moving(now) || self.press.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_press_snaps_when_still_and_glides_when_active() {
        let start = Instant::now();
        let mut hp = HoverPress::default();
        let still = MotionConfig {
            still: true,
            slow: 1.0,
        };
        hp.set(true, false, start, still);
        assert_eq!(hp.hover_t(start), 1.0);
        assert!(!hp.is_animating(start));

        let active = MotionConfig::default();
        hp.set(false, false, start, active);
        assert!(hp.is_animating(start));
        let mid = hp.hover_t(start + Duration::from_millis(40));
        assert!((0.0..1.0).contains(&mid), "mid={mid}");
        assert!(!hp.is_animating(start + Duration::from_millis(200)));
        assert_eq!(hp.hover_t(start + Duration::from_millis(200)), 0.0);
    }

    #[test]
    fn bubble_starts_at_zero_overshoots_and_settles_at_one() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(bubble(0.0, 0, 4), 0.0));
        assert!(near(bubble(1.0, 3, 4), 1.0));
        assert!(bubble(0.3, 0, 4) > 0.5 && near(bubble(0.3, 3, 4), 0.0));
        assert!((0..=100).any(|k| bubble(k as f32 / 100.0, 1, 4) > 1.05));
    }

    #[test]
    fn shake_moves_both_ways_and_settles() {
        assert_eq!(shake(0.0), 0.0);
        assert!(shake(0.25) < -3.0);
        assert!(shake(0.75) > 0.5);
        assert_eq!(shake(1.0), 0.0);
    }
}
