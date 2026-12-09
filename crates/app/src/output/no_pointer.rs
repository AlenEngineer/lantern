//! The audience never sees the pointer: what the stage window shows is
//! wrapped so the window hides it, wherever it is and whatever is under
//! it.
//!
//! A `mouse_area` with a hidden pointer isn't enough: it hides it only
//! once the pointer is seen over it, and a pointer left where the stage
//! opens hasn't moved yet. iced asks the outermost widget what the
//! pointer looks like on every redraw, the first one included, and hides
//! it for the window when told [`mouse::Interaction::Hidden`] (on
//! Wayland, X11 and Windows alike, through winit).

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse};

/// `content`, with the pointer hidden over all of it.
pub(crate) fn no_pointer<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    Element::new(NoPointer {
        content: content.into(),
    })
}

struct NoPointer<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for NoPointer<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::Hidden
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use iced::advanced::layout::Limits;
    use iced::widget::{Space, mouse_area};
    use iced::{Point, Theme};

    use super::*;

    /// What the pointer looks like over `element`, laid out 800 by 600,
    /// with the pointer at `cursor`.
    fn pointer(
        element: &mut Element<'_, (), Theme, ()>,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let mut tree = Tree::new(&*element);
        let limits = Limits::new(Size::ZERO, Size::new(800.0, 600.0));
        let node = element.as_widget_mut().layout(&mut tree, &(), &limits);
        let viewport = Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0));
        element
            .as_widget()
            .mouse_interaction(&tree, Layout::new(&node), cursor, &viewport, &())
    }

    #[test]
    fn the_pointer_is_hidden_wherever_it_is_and_whatever_is_under_it() {
        // Under it, something that asks for a hand.
        let under = || {
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .interaction(mouse::Interaction::Pointer)
        };
        for cursor in [
            // Not yet seen over the window: left where the stage opened.
            mouse::Cursor::Unavailable,
            mouse::Cursor::Available(Point::new(400.0, 300.0)),
            mouse::Cursor::Available(Point::new(-5.0, 900.0)),
        ] {
            let mut element = no_pointer(under());
            assert_eq!(
                pointer(&mut element, cursor),
                mouse::Interaction::Hidden,
                "{cursor:?}"
            );
        }
        // What it wraps would have shown it.
        let mut bare: Element<'_, (), Theme, ()> = under().into();
        let over = mouse::Cursor::Available(Point::new(400.0, 300.0));
        assert_eq!(pointer(&mut bare, over), mouse::Interaction::Pointer);
    }
}
