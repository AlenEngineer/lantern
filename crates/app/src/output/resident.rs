//! Pictures put on the stage window's graphics card before they are cut
//! to, and the stage's still, drawn only once it is there.
//!
//! iced uploads a picture bigger than 2 MB on a thread of its own the
//! first time it is drawn, and draws nothing there until it has
//! (`MAX_SYNC_SIZE` in `iced_wgpu` 0.14's `image/cache.rs`): a frame or two
//! of black on the projector at the cut, seen going from a PDF to a photo.
//! Uploading it on the app's own thread instead (`Renderer::load_image`)
//! freezes every window while it runs: 12 to 600 ms a page, measured
//! paging through a 120-page PDF (#412).
//!
//! So nothing is uploaded on the app's thread. A [`Resident`] hands what
//! may be cut to next to iced's upload thread, and keeps it on the card
//! while it stays in the view. A [`Still`] draws the stage's picture or
//! page once it is on the card, and, until then, the one it drew before:
//! at once for one put there ahead, never black in between, and in the
//! frame it lands for one that wasn't. Each window
//! has its own card cache, so iced's `image::allocate`, which goes to the
//! first window, can't do this.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iced::advanced::image::{Allocation, Error, Id};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::image::{FilterMethod, Handle};
use iced::{ContentFit, Element, Event, Length, Rectangle, Rotation, Size, mouse, window};
use lantern_engine::SceneId;

/// Draws nothing; keeps its pictures on the window's graphics card.
pub struct Resident {
    ahead: Vec<Handle>,
}

/// `ahead` put on the window's graphics card as soon as iced can, and kept
/// there while this is in the view. Only decoded pictures: uploading one
/// takes milliseconds, while decoding one from its file here would stall
/// every window.
pub fn resident<'a, Message: 'a>(ahead: impl IntoIterator<Item = Handle>) -> Element<'a, Message> {
    let decoded = |picture: &Handle| matches!(picture, Handle::Rgba { .. });
    Element::new(Resident {
        ahead: ahead.into_iter().filter(decoded).collect(),
    })
}

/// What holds the pictures on the card: the renderer may drop a picture
/// only once its last allocation is gone. They land from iced's upload
/// thread, hence the locks.
#[derive(Default)]
struct Held {
    ahead: Arc<Mutex<HashMap<Id, Allocation>>>,
    /// Those asked for and not landed yet.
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
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        let held = tree.state.downcast_mut::<Held>();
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
        // Asked for here, since `allocate_image` needs the renderer
        // mutably, which only drawing has.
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

/// The longest a still that was on stays on while the one after it goes
/// onto the card. iced's upload thread always answers, but should it
/// not, the new still is drawn as iced draws any picture.
const HOLD_AT_MOST: Duration = Duration::from_millis(500);

/// The stage's still, fit inside its box: a picture, or a page.
pub struct Still {
    picture: Handle,
    scene: SceneId,
    alone: bool,
}

/// `picture`, the still of `scene`, drawn once it is on the window's
/// graphics card. Until then the still drawn before stays: of the same
/// scene, or of any for one laid out `alone`, filling the stage; in a
/// layout, it would stand beside the wrong thing, so nothing is drawn.
pub fn still<'a, Message: 'a>(
    picture: Handle,
    scene: SceneId,
    alone: bool,
) -> Element<'a, Message> {
    Element::new(Still {
        picture,
        scene,
        alone,
    })
}

/// The still drawn, and the one asked for.
#[derive(Default)]
struct Drawn {
    on: Option<On>,
    asked: Option<Asked>,
}

/// A still on the card, and the scene it was drawn for.
struct On {
    picture: Handle,
    /// Never read: holding it keeps the still on the card. None for one
    /// iced couldn't put there, which it draws as it can.
    _on_card: Option<Allocation>,
    scene: SceneId,
}

/// A still asked of iced's upload thread, and its allocation once landed.
struct Asked {
    id: Id,
    since: Instant,
    landed: Arc<Mutex<Option<Result<Allocation, Error>>>>,
}

impl Still {
    /// What to draw: this still once it is on the card, until then the
    /// one drawn before, where that may stand in for it. Asks for this
    /// one first, which lands at once if it is on the card already.
    fn follow<Renderer>(&self, drawn: &mut Drawn, renderer: &mut Renderer)
    where
        Renderer: iced::advanced::image::Renderer<Handle = Handle>,
    {
        let id = self.picture.id();
        if drawn.on.as_ref().is_some_and(|on| on.picture.id() == id) {
            drawn.asked = None;
            return;
        }
        if drawn.asked.as_ref().is_none_or(|asked| asked.id != id) {
            let landed = Arc::new(Mutex::new(None));
            let slot = landed.clone();
            drawn.asked = Some(Asked {
                id,
                since: Instant::now(),
                landed,
            });
            renderer.allocate_image(&self.picture, move |allocation| {
                *lock(&slot) = Some(allocation);
            });
        }
        let Some(asked) = &drawn.asked else {
            return;
        };
        let landed = lock(&asked.landed).take();
        let given_up = asked.since.elapsed() >= HOLD_AT_MOST;
        if landed.is_some() || given_up {
            drawn.on = Some(On {
                picture: self.picture.clone(),
                _on_card: landed.and_then(Result::ok),
                scene: self.scene,
            });
            drawn.asked = None;
        } else if drawn
            .on
            .as_ref()
            .is_some_and(|on| on.scene != self.scene && !self.alone)
        {
            drawn.on = None;
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Still
where
    Renderer: iced::advanced::image::Renderer<Handle = Handle>,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RefCell<Drawn>>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RefCell::new(Drawn::default()))
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        // Frames keep coming until the still is drawn: it is asked for
        // while drawing one, and iced hands it over while drawing another,
        // with no frame asked for after either.
        let id = self.picture.id();
        let waiting = tree
            .state
            .downcast_ref::<RefCell<Drawn>>()
            .borrow()
            .on
            .as_ref()
            .is_none_or(|on| on.picture.id() != id);
        if waiting && let Event::Window(window::Event::RedrawRequested(_)) = event {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let mut drawn = tree.state.downcast_ref::<RefCell<Drawn>>().borrow_mut();
        self.follow(&mut drawn, renderer);
        let fit = |renderer: &mut Renderer, picture: &Handle| {
            iced::widget::image::draw(
                renderer,
                layout,
                picture,
                None,
                iced::border::Radius::default(),
                ContentFit::Contain,
                FilterMethod::default(),
                Rotation::default(),
                1.0,
                1.0,
            );
        };
        if let Some(on) = &drawn.on {
            fit(renderer, &on.picture);
        }
        // Still on its way, it is drawn too, over what stands in for it:
        // iced draws it in the frame it lands, and nothing until then. Not
        // over a still of another size, which would show around it.
        let covers = drawn.on.as_ref().is_none_or(|on| {
            size(&self.picture)
                .is_some_and(|size| renderer.measure_image(&on.picture) == Some(size))
        });
        if drawn.asked.is_some() && covers {
            fit(renderer, &self.picture);
        }
    }
}

/// The size of a decoded picture, known without reading it.
fn size(picture: &Handle) -> Option<Size<u32>> {
    match picture {
        Handle::Rgba { width, height, .. } => Some(Size::new(*width, *height)),
        Handle::Path(..) | Handle::Bytes(..) => None,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
