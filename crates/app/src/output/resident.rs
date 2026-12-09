//! Pictures put on the stage window's graphics card before they are cut
//! to. iced uploads a picture bigger than 2 MB on a thread of its own the
//! first time it is drawn, and draws nothing there until it has
//! (`MAX_SYNC_SIZE` in `iced_wgpu` 0.14's `image/cache.rs`): a frame or two
//! of black on the projector at the cut, seen going from a PDF to a photo.
//!
//! A [`Resident`] keeps two kinds of picture on the card while it stays in
//! the view. What the stage shows now is uploaded while the view is laid
//! out, before the frame is drawn, so it is drawn in that frame: at once
//! for one put there ahead. What may be cut to next is handed to iced's
//! own upload thread, so it never holds up the frame of a cut. Each window
//! has its own card cache, so iced's `image::allocate`, which goes to the
//! first window, can't do this.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iced::advanced::image::{Allocation, Id};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::widget::image::Handle;
use iced::{Element, Length, Rectangle, Size, mouse};

/// Draws nothing; keeps its pictures on the window's graphics card.
pub struct Resident {
    now: Vec<Handle>,
    ahead: Vec<Handle>,
}

/// `now` put on the window's graphics card before this frame is drawn,
/// and `ahead` put there as soon as iced can, both kept there while this
/// is in the view. Only decoded pictures: uploading one takes
/// milliseconds, while decoding one from its file here would stall every
/// window.
pub fn resident<'a, Message: 'a>(
    now: impl IntoIterator<Item = Handle>,
    ahead: impl IntoIterator<Item = Handle>,
) -> Element<'a, Message> {
    let decoded = |picture: &Handle| matches!(picture, Handle::Rgba { .. });
    Element::new(Resident {
        now: now.into_iter().filter(decoded).collect(),
        ahead: ahead.into_iter().filter(decoded).collect(),
    })
}

/// What holds the pictures on the card: the renderer may drop a picture
/// only once its last allocation is gone. Those ahead land from iced's
/// upload thread, hence the locks.
#[derive(Default)]
struct Held {
    now: Vec<Allocation>,
    ahead: Arc<Mutex<HashMap<Id, Allocation>>>,
    /// Those ahead asked for and not landed yet.
    asked: Arc<Mutex<HashSet<Id>>>,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Resident
where
    Renderer: iced::advanced::image::Renderer<Handle = Handle>,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Held>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Held::default())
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
        let held = tree.state.downcast_mut::<Held>();
        // Blocks until each is on the card: at once for one there already.
        held.now = self
            .now
            .iter()
            .filter_map(|picture| renderer.load_image(picture).ok())
            .collect();
        // Those no longer ahead are let go, and dropped if they land.
        let ahead: HashSet<Id> = self.ahead.iter().map(Handle::id).collect();
        lock(&held.ahead).retain(|id, _| ahead.contains(id));
        lock(&held.asked).retain(|id| ahead.contains(id));
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let held = tree.state.downcast_ref::<Held>();
        for picture in &self.ahead {
            let id = picture.id();
            if lock(&held.ahead).contains_key(&id) || !lock(&held.asked).insert(id) {
                continue;
            }
            let (ahead, asked) = (held.ahead.clone(), held.asked.clone());
            renderer.allocate_image(picture, move |allocation| {
                let wanted = lock(&asked).remove(&id);
                if let (true, Ok(allocation)) = (wanted, allocation) {
                    lock(&ahead).insert(id, allocation);
                }
            });
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
