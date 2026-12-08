//! Reusable buttons: text pills, icon buttons (with mandatory tooltip labels),
//! close buttons, and `−`/`+` steppers — all generic over `Message`.

use iced::widget::{button, container, row, text, tooltip};
use iced::{Alignment, Element, Fill, Length};

use crate::palette::Palette;
use crate::tokens::{
    BOLD, COMPACT, ControlSize, MEDIUM, PILL_RADIUS, ROW_RADIUS, Tone, ghost, pill, ringed,
};
use crate::widgets::tooltip::hinted;

/// A reusable button with shared sizing, tone, focus ring, and optional tooltip.
pub struct Button<'a, Message> {
    palette: Palette,
    label: String,
    leading: Option<Element<'a, Message>>,
    tone: Tone,
    size: ControlSize,
    ghost_style: bool,
    wide: bool,
    focused: bool,
    on_press: Option<Message>,
    tip: Option<(String, tooltip::Position)>,
}

impl<'a, Message: Clone + 'a> Button<'a, Message> {
    /// Creates a text button with default `Tone::Plain` and `ControlSize::Md`.
    pub fn new(palette: Palette, label: impl Into<String>) -> Self {
        Self {
            palette,
            label: label.into(),
            leading: None,
            tone: Tone::Plain,
            size: ControlSize::Md,
            ghost_style: false,
            wide: false,
            focused: false,
            on_press: None,
            tip: None,
        }
    }

    /// Adds a leading icon or graphic before the label.
    pub fn leading(mut self, icon: impl Into<Element<'a, Message>>) -> Self {
        self.leading = Some(icon.into());
        self
    }

    /// Sets the semantic tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets the control size tier.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Renders as a flat ghost button (transparent at rest, veil on hover).
    pub fn ghost(mut self) -> Self {
        self.ghost_style = true;
        self
    }

    /// Expands to fill available horizontal width.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Draws the keyboard focus ring when `focused` is `true`.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets the message emitted on press.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Sets an optional press message (`None` renders the button disabled).
    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// Attaches a tooltip with Lantern's standard delay and gap.
    pub fn tooltip(mut self, words: impl Into<String>, position: tooltip::Position) -> Self {
        self.tip = Some((words.into(), position));
        self
    }

    /// Builds the iced [`Element`].
    pub fn into_element(self) -> Element<'a, Message> {
        let p = self.palette;
        let weight = if self.tone == Tone::Plain && !self.ghost_style {
            MEDIUM
        } else {
            BOLD
        };
        let label = text(self.label).size(self.size.text_size()).font(weight);
        let content: Element<'a, Message> = match self.leading {
            Some(icon) => row![icon, label]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
            None => label.into(),
        };
        let mut inner = container(content).center_y(Fill);
        inner = if self.wide {
            inner.center_x(Fill)
        } else {
            inner.center_x(Length::Shrink)
        };
        let mut btn = button(inner)
            .height(self.size.height())
            .padding(self.size.padding())
            .on_press_maybe(self.on_press);
        if self.wide {
            btn = btn.width(Fill);
        }
        let btn = if self.ghost_style {
            btn.style(ringed(p, self.focused, ghost(p, self.tone, ROW_RADIUS)))
        } else {
            btn.style(ringed(p, self.focused, pill(p, self.tone)))
        };
        match self.tip {
            Some((words, pos)) => hinted(p, btn, words, pos),
            None => btn.into(),
        }
    }
}

impl<'a, Message: Clone + 'a> From<Button<'a, Message>> for Element<'a, Message> {
    fn from(value: Button<'a, Message>) -> Self {
        value.into_element()
    }
}

/// An icon-only button that requires a descriptive tooltip label at construction,
/// preventing unlabelled icon controls by construction.
pub struct IconButton<'a, Message> {
    palette: Palette,
    content: Element<'a, Message>,
    label: String,
    position: tooltip::Position,
    tone: Tone,
    size: f32,
    radius: f32,
    focused: bool,
    on_press: Option<Message>,
}

impl<'a, Message: Clone + 'a> IconButton<'a, Message> {
    /// Creates an icon-only button. `label` is always shown as a tooltip.
    pub fn new(
        palette: Palette,
        content: impl Into<Element<'a, Message>>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            palette,
            content: content.into(),
            label: label.into(),
            position: tooltip::Position::Bottom,
            tone: Tone::Plain,
            size: COMPACT,
            radius: PILL_RADIUS,
            focused: false,
            on_press: None,
        }
    }

    /// Sets the tooltip placement.
    pub fn position(mut self, position: tooltip::Position) -> Self {
        self.position = position;
        self
    }

    /// Sets the semantic tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets the square hit-target size in logical pixels (default: `24.0`).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Sets the corner radius (default: pill/circle).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Draws the keyboard focus ring when `focused` is `true`.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets the message emitted on press.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Sets an optional press message (`None` renders disabled).
    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// Builds the iced [`Element`].
    pub fn into_element(self) -> Element<'a, Message> {
        let p = self.palette;
        let btn = button(container(self.content).center_x(Fill).center_y(Fill))
            .width(self.size)
            .height(self.size)
            .padding(0)
            .on_press_maybe(self.on_press)
            .style(ringed(p, self.focused, ghost(p, self.tone, self.radius)));
        hinted(p, btn, self.label, self.position)
    }
}

impl<'a, Message: Clone + 'a> From<IconButton<'a, Message>> for Element<'a, Message> {
    fn from(value: IconButton<'a, Message>) -> Self {
        value.into_element()
    }
}

/// The single canonical close (`×`) button used across panels, cards, and rows.
pub fn close_button<'a, Message: Clone + 'a>(
    p: Palette,
    label: impl Into<String>,
    message: Option<Message>,
) -> Element<'a, Message> {
    IconButton::new(p, text("×").size(15.0).font(BOLD), label)
        .on_press_maybe(message)
        .into_element()
}

/// Direction of a [`stepper_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDir {
    /// Decrement (`−`).
    Minus,
    /// Increment (`+`).
    Plus,
}

/// The single canonical `−` / `+` stepper button used for counts, fades, and durations.
pub fn stepper_button<'a, Message: Clone + 'a>(
    p: Palette,
    dir: StepDir,
    label: impl Into<String>,
    message: Option<Message>,
) -> Element<'a, Message> {
    let glyph = match dir {
        StepDir::Minus => "−",
        StepDir::Plus => "+",
    };
    IconButton::new(p, text(glyph).size(14.0).font(BOLD), label)
        .radius(6.0)
        .on_press_maybe(message)
        .into_element()
}
