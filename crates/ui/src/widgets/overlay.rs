//! Modal scrim and overlay helpers.

use iced::widget::{Space, mouse_area, opaque};
use iced::{Element, Fill, mouse};

/// An input-blocking modal backdrop that swallows all pointer hover, scroll,
/// and click events from layers beneath it in an iced `stack!`, dismissing the
/// overlay on left or right press.
pub fn scrim<'a, Message: Clone + 'a>(on_dismiss: Message) -> Element<'a, Message> {
    opaque(
        mouse_area(Space::new().width(Fill).height(Fill))
            .on_press(on_dismiss.clone())
            .on_right_press(on_dismiss)
            .interaction(mouse::Interaction::Idle),
    )
}
