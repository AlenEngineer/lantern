//! Non-interactive display primitives: indicators, chips, swatches, rules, and
//! section captions.
//!
//! Keeping read-only indicators as distinct types from buttons ensures they
//! never pick up hover veils or pointer cursors by accident.

use iced::widget::{Space, container, row, text, tooltip};
use iced::{Alignment, Border, Color, Element, Fill};

use crate::palette::Palette;
use crate::tokens::{BOLD, META, Tone, chip as chip_style};
use crate::widgets::tooltip::hinted;

/// A few words on a tinted pill ground: a state or count (never clickable).
pub fn chip<'a, Message: 'a>(p: Palette, label: &str, tone: Tone) -> Element<'a, Message> {
    container(text(label.to_string()).size(META).font(BOLD))
        .padding([3, 10])
        .style(chip_style(p, tone))
        .into()
}

/// A read-only icon (with optional text and tooltip) that is visually and
/// structurally non-interactive.
pub fn indicator<'a, Message: 'a>(
    p: Palette,
    icon: impl Into<Element<'a, Message>>,
    label: Option<&str>,
    tip: Option<(&str, tooltip::Position)>,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = match label {
        Some(words) => row![
            icon.into(),
            text(words.to_string())
                .size(META)
                .color(p.on_surface_variant)
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into(),
        None => icon.into(),
    };
    match tip {
        Some((words, pos)) => hinted(p, content, words, pos),
        None => content,
    }
}

/// A horizontal 1 px divider between sections of a panel.
pub fn rule<'a, Message: 'a>(p: Palette) -> Element<'a, Message> {
    container(Space::new().height(1))
        .width(Fill)
        .style(move |_| container::Style::default().background(p.outline_variant))
        .into()
}

/// A small uppercase group heading with hair-spaced letters.
pub fn caption<'a>(p: Palette, words: &'a str) -> iced::widget::Text<'a> {
    let spaced = words.chars().map(String::from).collect::<Vec<_>>();
    text(spaced.join("\u{200A}"))
        .size(11.0)
        .font(BOLD)
        .color(p.on_surface_variant)
}

/// A colour swatch square with an edge border so dark colours stay visible.
pub fn swatch<'a, Message: 'a>(
    colour: Color,
    size: f32,
    radius: f32,
    edge: Color,
) -> Element<'a, Message> {
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: Border {
                color: edge,
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}
