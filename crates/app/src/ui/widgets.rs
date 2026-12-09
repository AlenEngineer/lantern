//! The dashboard's small parts, backed by [`lantern_ui`].
//!
//! Generic controls live in `lantern_ui`; this module keeps the app-specific
//! wrappers that reference [`crate::Message`] or [`crate::ui::look::Icon`].

use iced::widget::{Space, button, container, row, scrollable, text, tooltip};
use iced::{Color, Element, Fill, Length};

pub(crate) use lantern_ui::{StepDir, stepper_button};

use crate::Message;
use crate::ui::look::{self, BODY, BOLD, HEADING, Icon, MEDIUM, META, Tone};
use crate::ui::palette::Palette;

/// A list that scrolls, with a permanently reserved scrollbar gutter so
/// right-aligned controls never jump when overflow toggles.
pub(crate) fn scrolling<'a>(
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    lantern_ui::scroll_area(content)
}

/// One line of text; what doesn't fit is cut at the row's edge.
pub(crate) fn single_line(content: impl Into<String>) -> crate::ui::ellipsis::Cut {
    crate::ui::ellipsis::cut(content)
}

/// A few words on a tinted ground: a state, a count.
pub(crate) fn chip<'a>(p: Palette, label: &str, tone: Tone) -> Element<'a, Message> {
    lantern_ui::chip(p, label, tone)
}

/// A button with rounded ends, `height` tall. With no message it is
/// there but can't be pressed. Its label stays on one line, cut where
/// the pill is too narrow for it: a second line would be sliced by the
/// height.
pub(crate) fn pill<'a>(
    p: Palette,
    label: &str,
    tone: Tone,
    height: f32,
    message: Option<Message>,
) -> button::Button<'a, Message> {
    let weight = if tone == Tone::Plain { MEDIUM } else { BOLD };
    button(
        container(single_line(label).size(BODY).font(weight))
            .center_x(Length::Shrink)
            .center_y(Fill),
    )
    .height(height)
    .padding([0, 16])
    .on_press_maybe(message)
    .style(look::pill(p, tone))
}

/// `control`, saying what it does and its key once the pointer rests on
/// it. The control keeps its size: the key is beside it, not in it.
pub(crate) fn hinted<'a>(
    p: Palette,
    control: impl Into<Element<'a, Message>>,
    words: String,
    position: tooltip::Position,
) -> Element<'a, Message> {
    lantern_ui::hinted(p, control, words, position)
}

/// The one call to action on a screen, such as Run mode's next step:
/// solid `primary`, [`look::CTA`] tall, its `icon` and `label` bold in
/// `on_primary`. With no message it is there but can't be pressed.
pub(crate) fn primary_cta<'a>(
    p: Palette,
    icon: Option<Icon>,
    label: &str,
    message: Option<Message>,
) -> button::Button<'a, Message> {
    let mut inside = row![].spacing(8).align_y(iced::Alignment::Center);
    if let Some(icon) = icon {
        inside = inside.push(look::icon(icon, 20.0, p.on_primary));
    }
    inside = inside.push(text(label.to_string()).size(HEADING).font(BOLD));
    button(container(inside).center_x(Length::Shrink).center_y(Fill))
        .height(look::CTA)
        .padding([0, 24])
        .on_press_maybe(message)
        .style(look::pill(p, Tone::Solid))
}

/// A warning: a ⚠ and its `words` in neutral colours, never on stage's
/// amber or blackout's red.
pub(crate) fn warning<'a>(p: Palette, words: impl Into<String>) -> Element<'a, Message> {
    row![
        look::icon(Icon::Warning, 13.0, p.on_surface),
        text(words.into()).size(META).color(p.on_surface_variant),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

pub(crate) fn wide(button: button::Button<'_, Message>) -> button::Button<'_, Message> {
    button.width(Fill)
}

/// A [`switch`] that flips when pressed, sending `message`: how a
/// setting that is on or off is set.
pub(crate) fn toggle<'a>(p: Palette, on: bool, message: Message) -> button::Button<'a, Message> {
    lantern_ui::toggle(p, on, message)
}

/// A line across, between two parts of a panel.
pub(crate) fn rule<'a>(p: Palette) -> Element<'a, Message> {
    lantern_ui::rule(p)
}

/// The name over a group of things, small, in capitals and spaced out.
pub(crate) fn caption<'a>(p: Palette, words: &'a str) -> iced::widget::Text<'a> {
    lantern_ui::caption(p, words)
}

/// A colour shown beside the field that sets it: `size` across, its
/// corners rounded by `radius`, with an `edge` so a dark one still shows.
pub(crate) fn swatch<'a>(
    colour: Color,
    size: f32,
    radius: f32,
    edge: Color,
) -> Element<'a, Message> {
    lantern_ui::swatch(colour, size, radius, edge)
}

/// One place of a switch with several: `content` in the middle, lit
/// while it is the place in use, `tall` its padding above and below.
/// It says what it is for once the pointer rests on it.
pub(crate) fn place<'a>(
    p: Palette,
    content: impl Into<Element<'a, Message>>,
    on: bool,
    tall: u16,
    about: &str,
    message: Message,
) -> Element<'a, Message> {
    lantern_ui::place(p, content, on, tall, about, message)
}

/// The ink of what is in a [`place`]: dark on the lit one.
pub(crate) fn place_ink(p: Palette, on: bool) -> Color {
    lantern_ui::place_ink(p, on)
}

/// The ground a switch's places sit on, its corners rounded by `radius`:
/// one switch with several places, not several buttons.
pub(crate) fn places<'a>(
    p: Palette,
    places: impl IntoIterator<Item = Element<'a, Message>>,
    radius: f32,
) -> iced::widget::Container<'a, Message> {
    container(row(places).spacing(2))
        .padding(3)
        .style(move |_| container::Style {
            background: Some(p.surface_container_highest.into()),
            border: iced::Border {
                radius: radius.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
}

/// One choice among three or more, each a word, the one in use lit:
/// `choices` are a label, whether it is the one in use, and what
/// picking it sends. For on or off, use [`toggle`].
pub(crate) fn segmented<'a>(
    p: Palette,
    choices: impl IntoIterator<Item = (&'a str, bool, Message)>,
) -> iced::widget::Container<'a, Message> {
    let segments = choices.into_iter().map(|(label, on, message)| {
        let tone = if on { Tone::Solid } else { Tone::Plain };
        button(
            container(
                text(label)
                    .size(BODY)
                    .font(if on { BOLD } else { MEDIUM })
                    .color(place_ink(p, on)),
            )
            .center_x(Length::Shrink)
            .center_y(Fill),
        )
        .height(look::PILL_SMALL)
        .padding([0, 14])
        .on_press(message)
        .style(look::strip_item(p, tone))
        .into()
    });
    places(p, segments, look::PILL_RADIUS)
}

/// What a part of a [`bar`] is filled with.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Filled {
    Solid(Color),
    /// Slanted stripes of two colours: there, but not yet.
    Hatched(Color, Color),
}

/// A bar `tall` high in parts, each as wide as its share: how full
/// something is, and with what. A share is out of 1; the parts fill the
/// width between them, so they need not add up.
pub(crate) fn bar<'a>(
    parts: impl IntoIterator<Item = (f32, Filled)>,
    tall: f32,
) -> iced::widget::Row<'a, Message> {
    let wide =
        |share: f32| Length::FillPortion((share.clamp(0.0, 1.0) * 1000.0).round().max(1.0) as u16);
    row(parts.into_iter().map(|(share, filled)| match filled {
        Filled::Solid(colour) => container(Space::new())
            .width(wide(share))
            .height(tall)
            .style(move |_| container::Style::default().background(colour))
            .into(),
        Filled::Hatched(light, dark) => crate::ui::drawn::hatched(light, dark)
            .width(wide(share))
            .height(tall)
            .into(),
    }))
}

/// How wide a time such as "12:03" is given at `size`, whatever its
/// figures are: every figure counts as wide as the widest, so what is
/// beside a clock stays where it is as the clock counts.
pub fn steady(words: &str, size: f32) -> f32 {
    words
        .chars()
        .map(|c| match c {
            '0'..='9' => 0.66,
            ':' | '.' | ' ' | '·' => 0.32,
            _ => 0.72,
        })
        .sum::<f32>()
        * size
}
