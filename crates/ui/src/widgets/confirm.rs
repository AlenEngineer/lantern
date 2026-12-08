//! Reusable press-again-to-confirm state and button primitive.
//!
//! Replaces ad-hoc confirm timers (end-service, delete-plan, leave-settings)
//! with one shared arming contract and a visible remaining-time bar.

use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Background, Border, Element, Fill, Length};

use crate::palette::Palette;
use crate::tokens::{BOLD, ControlSize, MEDIUM, Tone, pill};

/// Default confirmation window before an armed action disarms automatically.
pub const DEFAULT_CONFIRM_WINDOW: Duration = Duration::from_secs(4);

/// State for a two-press confirmation control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmState {
    armed_at: Option<Instant>,
    window: Duration,
}

impl Default for ConfirmState {
    fn default() -> Self {
        Self::new(DEFAULT_CONFIRM_WINDOW)
    }
}

impl ConfirmState {
    /// Creates a disarmed confirmation state with the given `window`.
    pub const fn new(window: Duration) -> Self {
        Self {
            armed_at: None,
            window,
        }
    }

    /// Arms (or re-arms) the confirmation at `now`.
    pub fn arm(&mut self, now: Instant) {
        self.armed_at = Some(now);
    }

    /// Disarms the confirmation immediately.
    pub fn disarm(&mut self) {
        self.armed_at = None;
    }

    /// Disarms if the window has elapsed by `now`. Returns `true` if still armed.
    pub fn sync(&mut self, now: Instant) -> bool {
        if self.is_armed(now) {
            true
        } else {
            self.armed_at = None;
            false
        }
    }

    /// Returns `true` if armed and within the confirmation window at `now`.
    pub fn is_armed(&self, now: Instant) -> bool {
        self.remaining(now).is_some()
    }

    /// Remaining time before automatic disarm, or `None` if disarmed/expired.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        let since = self.armed_at?;
        let elapsed = now.saturating_duration_since(since);
        self.window.checked_sub(elapsed).filter(|r| !r.is_zero())
    }

    /// Remaining fraction (`1.0` just armed -> `0.0` expired), or `0.0` when disarmed.
    pub fn fraction(&self, now: Instant) -> f32 {
        match self.remaining(now) {
            Some(rem) if !self.window.is_zero() => {
                (rem.as_secs_f32() / self.window.as_secs_f32()).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// Handles a press at `now`: if already armed, disarms and returns `true`
    /// (confirmed); otherwise arms and returns `false`.
    pub fn press(&mut self, now: Instant) -> bool {
        if self.is_armed(now) {
            self.disarm();
            true
        } else {
            self.arm(now);
            false
        }
    }
}

/// Renders a two-press confirmation button. While armed, switches to
/// `Tone::Alarm` / `armed_label` and draws a subtle countdown bar underneath
/// so expiry is never silent.
#[allow(clippy::too_many_arguments)]
pub fn confirm_button<'a, Message: Clone + 'a>(
    p: Palette,
    state: &ConfirmState,
    now: Instant,
    rest_label: impl Into<String>,
    armed_label: impl Into<String>,
    rest_tone: Tone,
    size: ControlSize,
    on_press: Message,
) -> Element<'a, Message> {
    let armed = state.is_armed(now);
    let tone = if armed { Tone::Alarm } else { rest_tone };
    let label = if armed {
        armed_label.into()
    } else {
        rest_label.into()
    };
    let weight = if tone == Tone::Plain { MEDIUM } else { BOLD };
    let inner = container(text(label).size(size.text_size()).font(weight))
        .center_x(Length::Shrink)
        .center_y(Fill);

    let btn = button(inner)
        .height(size.height())
        .padding(size.padding())
        .on_press(on_press)
        .style(pill(p, tone));

    if !armed {
        return btn.into();
    }

    let frac = state.fraction(now);
    let fill_portion = (frac * 100.0).round().clamp(1.0, 100.0) as u16;
    let empty_portion = 100u16.saturating_sub(fill_portion);
    let mut bar = row![
        container(Space::new().height(2))
            .width(Length::FillPortion(fill_portion))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.error)),
                border: Border {
                    radius: 1.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
    ];
    if empty_portion > 0 {
        bar = bar.push(Space::new().width(Length::FillPortion(empty_portion)));
    }

    column![btn, bar.height(2)]
        .spacing(2)
        .align_x(Alignment::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_state_arms_confirms_and_expires() {
        let t0 = Instant::now();
        let mut state = ConfirmState::new(Duration::from_secs(4));
        assert!(!state.is_armed(t0));
        assert!(!state.press(t0));
        assert!(state.is_armed(t0));
        assert!((state.fraction(t0 + Duration::from_secs(2)) - 0.5).abs() < 0.01);

        // Second press within window confirms and disarms.
        assert!(state.press(t0 + Duration::from_secs(3)));
        assert!(!state.is_armed(t0 + Duration::from_secs(3)));

        // Re-arm and let window expire.
        assert!(!state.press(t0));
        assert!(!state.is_armed(t0 + Duration::from_secs(5)));
        assert!(!state.sync(t0 + Duration::from_secs(5)));
        assert_eq!(state.fraction(t0 + Duration::from_secs(5)), 0.0);
    }
}
