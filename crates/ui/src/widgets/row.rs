//! Layout-stable list row with fixed-width trailing slots so hover actions or
//! inline editors never shift sibling icons or badges.

use iced::widget::{Space, container, row};
use iced::{Alignment, Element, Fill, Length};

/// Builds a horizontal row whose primary content fills remaining space while
/// `trailing` occupies a fixed `trailing_width` column on the right.
///
/// Even when `trailing` swaps between a duration label, an inline editor, or
/// hover-revealed controls, everything to the left stays anchored to the pixel.
pub fn list_row<'a, Message: 'a>(
    leading: Option<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    trailing: Option<Element<'a, Message>>,
    trailing_width: f32,
) -> Element<'a, Message> {
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(lead) = leading {
        line = line.push(lead);
    }
    line = line.push(container(body).width(Fill));
    let slot: Element<'a, Message> = match trailing {
        Some(widget) => container(widget)
            .width(Length::Fixed(trailing_width))
            .align_x(iced::alignment::Horizontal::Right)
            .into(),
        None => Space::new().width(Length::Fixed(trailing_width)).into(),
    };
    line.push(slot).into()
}
