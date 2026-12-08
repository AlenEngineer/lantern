//! Layout-stable scroll area that always reserves its scrollbar gutter so
//! content never shifts horizontally when overflow toggles on or off.

use iced::widget::{container, scrollable};
use iced::{Element, Fill, Padding};

use crate::tokens::{SCROLLBAR, SCROLLBAR_GUTTER, scrollbar};

/// Wraps `content` in a vertical scrollable whose scrollbar sits inside a
/// permanently reserved [`SCROLLBAR_GUTTER`] (11 px) on the right edge.
///
/// Because iced's overlay scrollbar (`spacing` unset) does not alter content
/// width on overflow and the inner container always reserves `SCROLLBAR_GUTTER`,
/// the scrollbar stays beside the content and right-aligned controls never jump.
pub fn scroll_area<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    let gutter = Padding {
        top: 0.0,
        right: SCROLLBAR_GUTTER,
        bottom: 0.0,
        left: 0.0,
    };
    let bar = scrollable::Scrollbar::new()
        .width(SCROLLBAR)
        .scroller_width(SCROLLBAR)
        .margin(0);
    scrollable(container(content).width(Fill).padding(gutter))
        .direction(scrollable::Direction::Vertical(bar))
        .style(scrollbar)
        .height(Fill)
}
