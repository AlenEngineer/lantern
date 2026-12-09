//! Pictures put on the stage window's graphics card before they are cut
//! to. iced uploads a picture bigger than 2 MB on a thread of its own the
//! first time it is drawn, and draws nothing there until it has
//! (`MAX_SYNC_SIZE` in `iced_wgpu` 0.14's `image/cache.rs`): a frame or two
//! of black on the projector at the cut, seen going from a PDF to a photo.
//! A [`Resident`] uploads its pictures while the view is laid out, before
//! the frame is drawn, and keeps them on the card while it stays in the
//! view. Each window has its own card cache, so iced's own
//! `image::allocate`, which goes to the first window, can't do this.

use iced::advanced::image::{self as advanced, Allocation};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::widget::image::Handle;
use iced::{Element, Length, Rectangle, Size, mouse};

/// Draws nothing; keeps its pictures on the window's graphics card.
pub struct Resident {
    pictures: Vec<Handle>,
}

/// `pictures`, kept on the window's graphics card while this is in the
/// view. Only decoded pictures: uploading one takes milliseconds, while
/// decoding one from its file here would stall every window.
pub fn resident<'a, Message: 'a>(
    pictures: impl IntoIterator<Item = Handle>,
) -> Element<'a, Message> {
    Element::new(Resident {
        pictures: pictures
            .into_iter()
            .filter(|picture| matches!(picture, Handle::Rgba { .. }))
            .collect(),
    })
}

/// What holds the pictures on the card: the renderer may drop a picture
/// only once its last allocation is gone.
struct Held(Vec<Allocation>);

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Resident
where
    Renderer: advanced::Renderer<Handle = Handle>,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Held>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Held(Vec::new()))
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        // Blocks until each is on the card: at once for one there already.
        let held = self
            .pictures
            .iter()
            .filter_map(|picture| renderer.load_image(picture).ok())
            .collect();
        tree.state.downcast_mut::<Held>().0 = held;
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}
