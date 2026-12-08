//! Toggles, switches, and segmented controls.

use iced::widget::{Space, button, container, row, text, tooltip};
use iced::{Border, Color, Element, Fill, Length, alignment};

use crate::palette::Palette;
use crate::tokens::{BODY, BOLD, PILL_RADIUS, Tone, pill, row as row_style};
use crate::widgets::tooltip::hinted;

/// A toggle button wrapping [`switch`].
pub fn toggle<'a, Message: Clone + 'a>(
    p: Palette,
    on: bool,
    message: Message,
) -> button::Button<'a, Message> {
    button(switch(p, on))
        .padding(0)
        .on_press(message)
        .style(row_style(p, Tone::Plain))
}

/// Visual switch track and knob (non-interactive on its own).
pub fn switch<'a, Message: 'a>(p: Palette, on: bool) -> Element<'a, Message> {
    let knob = container(Space::new().width(16).height(16)).style(move |_| container::Style {
        background: Some(
            if on {
                p.on_primary
            } else {
                p.on_surface_variant
            }
            .into(),
        ),
        border: Border {
            radius: 8.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    container(knob)
        .width(34)
        .height(20)
        .padding(2)
        .align_x(if on {
            alignment::Horizontal::Right
        } else {
            alignment::Horizontal::Left
        })
        .style(move |_| container::Style {
            background: Some(
                if on {
                    p.primary
                } else {
                    p.surface_container_highest
                }
                .into(),
            ),
            border: Border {
                radius: 10.0.into(),
                color: p.outline,
                width: if on { 0.0 } else { 1.0 },
            },
            ..container::Style::default()
        })
        .into()
}

/// One place of a multi-place switch.
pub fn place<'a, Message: Clone + 'a>(
    p: Palette,
    content: impl Into<Element<'a, Message>>,
    on: bool,
    tall: u16,
    about: &str,
    message: Message,
) -> Element<'a, Message> {
    hinted(
        p,
        button(container(content).center_x(Fill))
            .width(Fill)
            .padding([tall, 0])
            .on_press(message)
            .style(move |theme, status| match on {
                true => pill(p, Tone::Solid)(theme, status),
                false => row_style(p, Tone::Plain)(theme, status),
            }),
        about,
        tooltip::Position::Bottom,
    )
}

/// Ink colour for content inside a [`place`]: dark on the lit option.
pub fn place_ink(p: Palette, on: bool) -> Color {
    if on { p.on_primary } else { p.on_surface }
}

/// Shared track container for a multi-place switch.
pub fn places<'a, Message: 'a>(
    p: Palette,
    items: impl IntoIterator<Item = Element<'a, Message>>,
    radius: f32,
) -> Element<'a, Message> {
    let mut track = row![].spacing(2);
    for item in items {
        track = track.push(item);
    }
    container(track)
        .padding(2)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(p.surface_container_highest.into()),
            border: Border {
                color: p.outline_variant,
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A segmented text pill for choosing one of several options.
pub fn segmented<'a, Message: Clone + 'a>(
    p: Palette,
    options: impl IntoIterator<Item = (&'a str, bool, Message)>,
) -> Element<'a, Message> {
    let mut track = row![].spacing(2);
    for (label, on, message) in options {
        track = track.push(
            button(
                container(text(label).size(BODY).font(BOLD))
                    .center_x(Length::Shrink)
                    .center_y(Fill),
            )
            .height(28)
            .padding([0, 12])
            .on_press(message)
            .style(move |theme, status| match on {
                true => pill(p, Tone::Solid)(theme, status),
                false => row_style(p, Tone::Plain)(theme, status),
            }),
        );
    }
    container(track)
        .padding(2)
        .style(move |_| container::Style {
            background: Some(p.surface_container_highest.into()),
            border: Border {
                color: p.outline_variant,
                width: 1.0,
                radius: PILL_RADIUS.into(),
            },
            ..container::Style::default()
        })
        .into()
}
