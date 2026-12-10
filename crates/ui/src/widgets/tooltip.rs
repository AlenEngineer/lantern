//! Consistent tooltips with shared delay, gap, max-width, and modal suppression.

use iced::Element;
use iced::widget::{container, text, tooltip};

use crate::palette::Palette;
use crate::tokens::{META, TIP_DELAY, TIP_GAP, TIP_MAX_WIDTH, TIP_RADIUS, tip_glass, tip_on_glass};

/// Wraps `control` in a styled tooltip with Lantern's standard delay, gap, and
/// max width.
pub fn hinted<'a, Message: 'a>(
    p: Palette,
    control: impl Into<Element<'a, Message>>,
    words: impl Into<String>,
    position: tooltip::Position,
) -> Element<'a, Message> {
    tooltip(
        control,
        super::glass::behind(
            container(text(words.into()).size(META))
                .padding([4, 8])
                .max_width(TIP_MAX_WIDTH)
                .style(tip_on_glass(p)),
            super::glass::Glass::screen()
                .filling(TIP_RADIUS)
                .style(tip_glass(p)),
        ),
        position,
    )
    .delay(TIP_DELAY)
    .gap(TIP_GAP)
    .into()
}

/// Like [`hinted`], but returns `control` bare when `enabled` is `false` (for
/// example, while a modal overlay is open above the control).
pub fn hinted_if<'a, Message: 'a>(
    p: Palette,
    enabled: bool,
    control: impl Into<Element<'a, Message>>,
    words: impl Into<String>,
    position: tooltip::Position,
) -> Element<'a, Message> {
    if enabled {
        hinted(p, control, words, position)
    } else {
        control.into()
    }
}
