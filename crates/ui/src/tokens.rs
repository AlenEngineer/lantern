//! Design tokens, control sizing, semantic tones, and centralized iced style
//! resolvers for Lantern.

use std::time::Duration;

use iced::widget::{button, container, scrollable};
use iced::{Background, Border, Color, Font, Padding, font};

use crate::animate::blend;
use crate::palette::Palette;

/// Primary UI font family.
pub const UI: Font = Font::with_name("Inter");

/// Medium weight of [`UI`].
pub const MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..UI
};

/// Bold weight of [`UI`].
pub const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..UI
};

/// Page title text size.
pub const TITLE: f32 = 22.0;
/// Section heading text size.
pub const HEADING: f32 = 16.0;
/// Standard body text size.
pub const BODY: f32 = 13.0;
/// Secondary / metadata / tooltip text size.
pub const META: f32 = 12.0;
/// Compact badge text size.
pub const BADGE: f32 = 10.5;

/// Row and panel corner radius.
pub const ROW_RADIUS: f32 = 12.0;
/// Thumbnail corner radius.
pub const THUMB_RADIUS: f32 = 6.0;
/// Pill corner radius (iced caps at half the height).
pub const PILL_RADIUS: f32 = 999.0;
/// Floating card corner radius.
pub const CARD_RADIUS: f32 = 22.0;

/// Standard pill height.
pub const PILL: f32 = 36.0;
/// Compact pill height.
pub const PILL_SMALL: f32 = 30.0;
/// Primary call-to-action height.
pub const CTA: f32 = 44.0;
/// Compact icon/stepper/close control square size.
pub const COMPACT: f32 = 24.0;

/// Keyboard focus ring width.
pub const FOCUS: f32 = 2.0;

/// Scrollbar thumb width.
pub const SCROLLBAR: f32 = 5.0;
/// Permanent clearance reserved beside scrolled content so overflow never
/// shifts layout width.
pub const SCROLLBAR_GAP: f32 = 6.0;
/// Total permanent gutter reserved by [`crate::widgets::scroll_area`].
pub const SCROLLBAR_GUTTER: f32 = SCROLLBAR + SCROLLBAR_GAP;

/// Pointer rest delay before a tooltip appears.
pub const TIP_DELAY: Duration = Duration::from_millis(350);
/// Consistent separation between a control and its tooltip.
pub const TIP_GAP: f32 = 8.0;
/// Maximum tooltip width before wrapping.
pub const TIP_MAX_WIDTH: f32 = 260.0;
/// Corner radius of a hint.
pub const TIP_RADIUS: f32 = 8.0;

/// Hover veil strength: `on_surface` at 12%.
pub const VEIL: f32 = 0.12;
/// Press veil strength: `on_surface` at 20%.
pub const PRESS_VEIL: f32 = 0.20;
/// Selected/current tint alpha.
pub const SELECTED: f32 = 0.22;
/// Disabled text alpha.
pub const DISABLED: f32 = 0.6;

/// Standard control size tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlSize {
    /// Compact inline control (24 px tall, metadata text).
    Sm,
    /// Standard control (30 px tall, body text).
    #[default]
    Md,
    /// Prominent pill (36 px tall, body text).
    Lg,
    /// Primary call-to-action (44 px tall, heading text).
    Cta,
}

impl ControlSize {
    /// Height in logical pixels.
    pub const fn height(self) -> f32 {
        match self {
            ControlSize::Sm => COMPACT,
            ControlSize::Md => PILL_SMALL,
            ControlSize::Lg => PILL,
            ControlSize::Cta => CTA,
        }
    }

    /// Horizontal padding for text buttons of this size.
    pub const fn padding(self) -> Padding {
        match self {
            ControlSize::Sm => Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: 8.0,
            },
            ControlSize::Md => Padding {
                top: 0.0,
                right: 12.0,
                bottom: 0.0,
                left: 12.0,
            },
            ControlSize::Lg => Padding {
                top: 0.0,
                right: 16.0,
                bottom: 0.0,
                left: 16.0,
            },
            ControlSize::Cta => Padding {
                top: 0.0,
                right: 24.0,
                bottom: 0.0,
                left: 24.0,
            },
        }
    }

    /// Text size for labels inside this control.
    pub const fn text_size(self) -> f32 {
        match self {
            ControlSize::Sm => META,
            ControlSize::Md | ControlSize::Lg => BODY,
            ControlSize::Cta => HEADING,
        }
    }
}

/// Semantic tone deciding a control's rest, hover, press, and disabled colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Routine control: subtle ground with outline on pills, transparent on rows/ghosts.
    #[default]
    Plain,
    /// Selected or next-up item: `primary` tint.
    Selected,
    /// Live / on stage: `tertiary` tint.
    Live,
    /// Destructive or cautionary action: `error` tint.
    Danger,
    /// Primary solid action: `primary` ground with `on_primary` ink.
    Solid,
    /// High-visibility alarm: solid `error` ground with `surface` ink.
    Alarm,
}

impl Tone {
    /// Returns `(fill, text)` at rest for a filled control of this tone.
    pub fn colors(self, p: Palette) -> (Color, Color) {
        match self {
            Tone::Plain => (Palette::tint(p.on_surface, 0.08), p.on_surface),
            Tone::Selected => (Palette::tint(p.primary, SELECTED), p.primary),
            Tone::Live => (Palette::tint(p.tertiary, SELECTED), p.tertiary),
            Tone::Danger => (Palette::tint(p.error, 0.14), p.error),
            Tone::Solid => (p.primary, p.on_primary),
            Tone::Alarm => (p.error, p.surface),
        }
    }

    /// Foreground ink colour for this tone.
    pub fn text(self, p: Palette) -> Color {
        self.colors(p).1
    }
}

/// Composites `on_surface` at `strength` over `under`.
pub fn veil_at(under: Color, p: Palette, strength: f32) -> Color {
    if under.a == 0.0 {
        return Palette::tint(p.on_surface, strength);
    }
    blend(under, p.on_surface, strength)
}

/// Composites the standard 12% hover veil over `under`.
pub fn veil(under: Color, p: Palette) -> Color {
    veil_at(under, p, VEIL)
}

/// Resolves a button style from rest `fill`, `text`, corner `radius`, and
/// iced's interaction `status`.
pub fn styled(
    p: Palette,
    fill: Color,
    text: Color,
    radius: f32,
    status: button::Status,
) -> button::Style {
    let (background, text) = match status {
        button::Status::Hovered => (veil_at(fill, p, VEIL), text),
        button::Status::Pressed => (veil_at(fill, p, PRESS_VEIL), text),
        button::Status::Disabled => (
            Palette::tint(fill, fill.a * 0.5),
            Palette::tint(text, DISABLED),
        ),
        button::Status::Active => (fill, text),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: text,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Resolves an animated button background given continuous `hover_t` and
/// `press_t` values in `0.0..=1.0`.
pub fn animated_fill(p: Palette, fill: Color, hover_t: f32, press_t: f32, disabled: bool) -> Color {
    if disabled {
        return Palette::tint(fill, fill.a * 0.5);
    }
    let strength = (VEIL * hover_t + (PRESS_VEIL - VEIL) * press_t).clamp(0.0, PRESS_VEIL);
    if strength <= 0.001 {
        fill
    } else {
        veil_at(fill, p, strength)
    }
}

/// Pill button style for `tone`. `Tone::Plain` adds a 1 px outline.
pub fn pill(p: Palette, tone: Tone) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let (fill, text) = tone.colors(p);
        let mut style = styled(p, fill, text, PILL_RADIUS, status);
        if tone == Tone::Plain {
            style.border = Border {
                color: match status {
                    button::Status::Hovered | button::Status::Pressed => p.on_surface_variant,
                    button::Status::Disabled => Palette::tint(p.outline, DISABLED),
                    button::Status::Active => p.outline,
                },
                width: 1.0,
                ..style.border
            };
        }
        style
    }
}

/// Ghost/flat control style: transparent at rest, subtle veil on hover/press.
pub fn ghost(
    p: Palette,
    tone: Tone,
    radius: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let (fill, text) = match tone {
            Tone::Plain => (Color::TRANSPARENT, p.on_surface_variant),
            tone => (Color::TRANSPARENT, tone.text(p)),
        };
        let mut style = styled(p, fill, text, radius, status);
        if tone == Tone::Plain
            && matches!(status, button::Status::Hovered | button::Status::Pressed)
        {
            style.text_color = p.on_surface;
        }
        style
    }
}

/// List row style: transparent when `Tone::Plain`, tinted otherwise.
pub fn row(p: Palette, tone: Tone) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = match tone {
            Tone::Plain => Color::TRANSPARENT,
            tone => tone.colors(p).0,
        };
        styled(p, fill, p.on_surface, ROW_RADIUS, status)
    }
}

/// Wraps a button style with the keyboard focus ring when `focused`.
pub fn ringed(
    p: Palette,
    focused: bool,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = style(theme, status);
        if focused {
            style.border = focus_ring(p, style.border.radius);
        }
        style
    }
}

/// Keyboard focus ring border.
pub fn focus_ring(p: Palette, radius: impl Into<iced::border::Radius>) -> Border {
    Border {
        color: p.primary,
        width: FOCUS,
        radius: radius.into(),
    }
}

/// Non-interactive chip container style.
pub fn chip(p: Palette, tone: Tone) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let (fill, text) = tone.colors(p);
        container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(text),
            border: Border {
                radius: PILL_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    }
}

/// Tooltip surface style.
pub fn tip(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface_container_highest)),
        text_color: Some(p.on_surface),
        border: Border {
            color: p.outline_variant,
            width: 1.0,
            radius: TIP_RADIUS.into(),
        },
        ..container::Style::default()
    }
}

/// Slim overlay scrollbar style that reads its colours from [`theme`].
pub fn scrollbar(theme: &iced::Theme, status: scrollable::Status) -> scrollable::Style {
    let palette = theme.palette();
    let rail = |lit: bool| scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(match lit {
                true => palette.primary,
                false => Palette::tint(palette.text, 0.5),
            }),
            border: Border {
                radius: (SCROLLBAR / 2.0).into(),
                ..Border::default()
            },
        },
    };
    let (vertical, horizontal) = match status {
        scrollable::Status::Active { .. } => (false, false),
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered,
            is_horizontal_scrollbar_hovered,
            ..
        } => (
            is_vertical_scrollbar_hovered,
            is_horizontal_scrollbar_hovered,
        ),
        scrollable::Status::Dragged {
            is_vertical_scrollbar_dragged,
            is_horizontal_scrollbar_dragged,
            ..
        } => (
            is_vertical_scrollbar_dragged,
            is_horizontal_scrollbar_dragged,
        ),
    };
    scrollable::Style {
        vertical_rail: rail(vertical),
        horizontal_rail: rail(horizontal),
        gap: None,
        ..scrollable::default(theme, status)
    }
}

/// Builds an iced [`iced::Theme`] from [`Palette`] so built-in widgets match.
pub fn theme(p: Palette) -> iced::Theme {
    iced::Theme::custom(
        "lantern",
        iced::theme::Palette {
            background: p.surface,
            text: p.on_surface,
            primary: p.primary,
            success: p.tertiary,
            warning: p.tertiary,
            danger: p.error,
        },
    )
}

/// Glass for a small control floating over content that scrolls under
/// it: the surface's colour, thin enough for what passes under to show,
/// thick enough for the control's words to read. No shadow, since the
/// glass is cut at its own edge and a shadow would be clipped there.
pub fn floating_glass(p: Palette) -> crate::widgets::glass::Style {
    crate::widgets::glass::Style {
        tint: Palette::tint(p.surface, 0.55),
        refraction: 10.0,
        bezel: 10.0,
        dispersion: 0.08,
        frost: 0.85,
        blur: 3,
        highlight: 0.45,
        shadow: 0.0,
        merge: 0.0,
        ..crate::widgets::glass::Style::default()
    }
}

/// Glass for a card that opens over the plan: the container's colour,
/// thick enough that the card reads as one, with the rows under it a
/// blur. The glass is cut at the card's edge, so it has no shadow.
pub fn card_glass(p: Palette) -> crate::widgets::glass::Style {
    crate::widgets::glass::Style {
        tint: Palette::tint(p.surface_container, 0.78),
        refraction: 14.0,
        bezel: 14.0,
        dispersion: 0.06,
        frost: 1.0,
        blur: 4,
        highlight: 0.35,
        ..floating_glass(p)
    }
}

/// Glass for a hint over a control: the hint's colour, a little clearer
/// than a card, since it is gone again in a moment.
pub fn tip_glass(p: Palette) -> crate::widgets::glass::Style {
    crate::widgets::glass::Style {
        tint: Palette::tint(p.surface_container_highest, 0.72),
        refraction: 6.0,
        bezel: 6.0,
        ..card_glass(p)
    }
}

/// Glass for a few white words over a picture: dark enough under them to
/// read on any picture, clear enough that the picture runs on through it.
pub fn mark_glass(p: Palette) -> crate::widgets::glass::Style {
    crate::widgets::glass::Style {
        tint: Color::BLACK.scale_alpha(0.55),
        refraction: 6.0,
        bezel: 6.0,
        dispersion: 0.1,
        frost: 1.0,
        highlight: 0.4,
        ..floating_glass(p)
    }
}

/// [`tip`], with nothing under its words: for a hint on [`tip_glass`].
pub fn tip_on_glass(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |theme| container::Style {
        background: None,
        ..tip(p)(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_fill_interpolates_smoothly_between_rest_hover_and_press() {
        let p = Palette::default();
        let (rest, _) = Tone::Plain.colors(p);
        assert_eq!(animated_fill(p, rest, 0.0, 0.0, false), rest);
        assert_eq!(
            animated_fill(p, rest, 1.0, 0.0, false),
            veil_at(rest, p, VEIL)
        );
        assert_eq!(
            animated_fill(p, rest, 1.0, 1.0, false),
            veil_at(rest, p, PRESS_VEIL)
        );
        let disabled = animated_fill(p, rest, 1.0, 1.0, true);
        assert!((disabled.a - rest.a * 0.5).abs() < 1e-5);
    }
}
