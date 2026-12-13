//! A text field that keeps the keys it edits with while they are typed in
//! it.
//!
//! iced's text field has no undo: it leaves Ctrl+Z and Ctrl+Shift+Z to the
//! app's key listener, which would take back an edit of the plan under what
//! is being typed. The search box has typing even without the caret, so
//! the app holds those keys back while a search is typed
//! ([`SearchState::typed`](crate::library::search::SearchState::typed)).
//! Any other field has them only while it has the caret, which only the
//! field knows: wrapped in [`keeps_its_keys`] it claims them
//! ([`lantern_ui::claim`]), as an open menu claims its own, and the
//! listener leaves them be.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Vector, keyboard, mouse};

use crate::keys;

/// `field`, keeping the keys a text box edits with ([`keys::edits_typing`])
/// while it has the caret and `typed`, text in it.
pub(crate) fn keeps_its_keys<'a, Message, Theme, Renderer>(
    typed: bool,
    field: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    Element::new(KeepsItsKeys {
        typed,
        field: field.into(),
    })
}

struct KeepsItsKeys<'a, Message, Theme, Renderer> {
    typed: bool,
    field: Element<'a, Message, Theme, Renderer>,
}

/// Whether a field inside has the caret.
struct Caret(bool);

impl Operation for Caret {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for KeepsItsKeys<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.field.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.field.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.field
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
        self.field.as_widget().draw(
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
        vec![Tree::new(&self.field)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.field));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.field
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
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && self.typed
            && keys::edits_typing(key, *modifiers)
        {
            let mut caret = Caret(false);
            self.field
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, &mut caret);
            if caret.0 {
                lantern_ui::claim::claim(key);
            }
        }
        self.field.as_widget_mut().update(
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
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.field.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.field.as_widget_mut().overlay(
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
    use iced::advanced::clipboard;
    use iced::advanced::layout::Limits;
    use iced::advanced::widget::operation::focusable;
    use iced::keyboard::{Key, Modifiers};
    use iced::widget::text_input;
    use iced::{Point, Theme};

    use super::*;

    /// Whether a field with "photo" in it, `typed` as its view says, keeps
    /// `c` with Ctrl from the app's key listener, with the caret in it or
    /// not.
    fn keeps(typed: bool, caret: bool, c: &str) -> bool {
        let id = Id::new("field");
        let field = text_input("", "photo").id(id.clone()).on_input(|_| ());
        let mut element: Element<'_, (), Theme, ()> = keeps_its_keys(typed, field);
        let mut tree = Tree::new(&element);
        let limits = Limits::new(Size::ZERO, Size::new(800.0, 600.0));
        let node = element.as_widget_mut().layout(&mut tree, &(), &limits);
        if caret {
            let mut focus = focusable::focus(id);
            element
                .as_widget_mut()
                .operate(&mut tree, Layout::new(&node), &(), &mut focus);
        }
        let key = Key::Character(c.into());
        let press = Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        });
        let mut published = Vec::new();
        let viewport = Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0));
        element.as_widget_mut().update(
            &mut tree,
            &press,
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &(),
            &mut clipboard::Null,
            &mut Shell::new(&mut published),
            &viewport,
        );
        lantern_ui::claim::take(&key)
    }

    #[test]
    fn a_field_keeps_the_keys_it_edits_with_while_they_are_typed_in_it() {
        // Ctrl+X stands for them all: claims are one queue for every test,
        // and other tests press Ctrl+Z.
        assert!(keeps(true, true, "x"), "typed in, it keeps them");
        assert!(!keeps(true, false, "x"), "with the caret elsewhere");
        assert!(!keeps(false, true, "x"), "empty, it has nothing to edit");
        assert!(!keeps(true, true, "q"), "nor a key it doesn't edit with");
    }
}
