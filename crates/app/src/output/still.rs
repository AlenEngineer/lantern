//! The stage's still: its picture or page, drawn only once it is on the
//! window's graphics card.
//!
//! Drawing a picture iced hasn't uploaded yet draws nothing there until
//! iced's upload thread has put it on the card. Uploading it on the app's
//! own thread instead (`Renderer::load_image`) freezes every window while
//! it runs: 12 to 600 ms a page, measured paging through a 120-page PDF
//! (#412). So nothing is uploaded on the app's thread: a [`Still`] asks
//! iced's upload thread for its picture and, until it is on the card,
//! draws the still it drew before. One put there ahead
//! ([`crate::output::resident`]) is drawn at once, one that wasn't in the
//! frame it lands, and nothing is black in between where what was on may
//! stand in for it.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::advanced::image::{Allocation, Error, Id};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::image::{FilterMethod, Handle};
use iced::{ContentFit, Element, Event, Length, Rectangle, Rotation, Size, mouse, window};
use lantern_engine::SceneId;

use crate::output::pages::may_stand_in;
use crate::output::resident::lock;

/// How a still fits its box: whole, as large as it goes.
pub const FIT: ContentFit = ContentFit::Contain;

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
///
/// The dashboard's miniature of a layout draws its still this way too;
/// nothing is put on that window's card ahead, so there each still goes
/// through iced's upload thread and the hold.
///
/// What was drawn is kept in the widget's state, which iced keeps only
/// while the view keeps its shape: a fade, a blackout or a change of
/// layout around the still starts it again, with nothing drawn before.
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

impl Drawn {
    /// Whether `id`, the still asked for, is the one drawn.
    fn shows(&self, id: Id) -> bool {
        self.on.as_ref().is_some_and(|on| on.picture.id() == id)
    }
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
        if drawn.shows(id) {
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
            .is_some_and(|on| !may_stand_in(on.scene, self.scene, self.alone))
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
        let waiting = !tree
            .state
            .downcast_ref::<RefCell<Drawn>>()
            .borrow()
            .shows(self.picture.id());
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
                FIT,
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
