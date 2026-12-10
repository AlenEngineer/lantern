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

/// The longest a still that was on stays on while the one turned to goes
/// onto the card, counted from that turn: through a burst of turns it
/// stays on until one lands, or half a second past the last. iced's
/// upload thread always answers, but should it not, the still turned to
/// is drawn as iced draws any picture.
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
    /// iced couldn't put there, which draws as nothing, and for one the
    /// hold gave up on, which draws once iced's own upload lands.
    _on_card: Option<Allocation>,
    scene: SceneId,
}

/// A still asked of iced's upload thread, and the scene it was asked for.
struct Asked {
    picture: Handle,
    scene: SceneId,
    since: Instant,
    landed: Landing,
}

/// Where iced's upload thread leaves a still's allocation once it lands.
type Landing = Arc<Mutex<Option<Result<Allocation, Error>>>>;

impl Asked {
    /// What iced's upload thread answered, if it has: the still's
    /// allocation on the card, or why it couldn't put it there. Taken.
    fn answer(&self) -> Option<Result<Allocation, Error>> {
        lock(&self.landed).take()
    }

    /// The still, on: on the card, or, without an allocation, drawn as
    /// iced can (see [`On`]).
    fn on(self, on_card: Option<Allocation>) -> On {
        On {
            picture: self.picture,
            _on_card: on_card,
            scene: self.scene,
        }
    }
}

impl Still {
    /// What to draw: this still once it is on the card, until then the
    /// one drawn before, where that may stand in for it. Asks for this
    /// one first, which lands at once if it is on the card already.
    /// `ask` hands a still to iced's upload thread, which leaves it in
    /// the landing once it is on the card.
    fn follow(&self, drawn: &mut Drawn, ask: impl FnOnce(&Handle, Landing)) {
        let id = self.picture.id();
        if drawn.shows(id) {
            drawn.asked = None;
            return;
        }
        if drawn
            .asked
            .as_ref()
            .is_none_or(|asked| asked.picture.id() != id)
        {
            // One asked for before and on the card now is newer than what
            // is on: it stays on instead while this one goes onto the
            // card, as it would have the next frame. One that isn't on
            // the card, whether iced couldn't put it there or it hasn't
            // landed, would draw as nothing, so what is on stays.
            if let Some(before) = drawn.asked.take()
                && let Some(Ok(on_card)) = before.answer()
            {
                drawn.on = Some(before.on(Some(on_card)));
            }
            let landed = Landing::default();
            ask(&self.picture, landed.clone());
            drawn.asked = Some(Asked {
                picture: self.picture.clone(),
                scene: self.scene,
                since: Instant::now(),
                landed,
            });
        }
        let Some(asked) = drawn.asked.take() else {
            return;
        };
        // The one turned to ends the hold once iced answers, even that it
        // couldn't put it on the card, or once the hold gives up: it is
        // what the stage shows now, even as nothing, for one iced
        // couldn't put there.
        let answer = asked.answer();
        if answer.is_some() || asked.since.elapsed() >= HOLD_AT_MOST {
            drawn.on = Some(asked.on(answer.and_then(Result::ok)));
            return;
        }
        drawn.asked = Some(asked);
        if drawn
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
        self.follow(&mut drawn, |picture, landing| {
            renderer.allocate_image(picture, move |allocation| {
                *lock(&landing) = Some(allocation);
            });
        });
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

#[cfg(test)]
mod tests {
    use iced::advanced::image::Renderer as _;

    use super::*;

    fn page(n: u8) -> Handle {
        Handle::from_rgba(1, 1, vec![n, 0, 0, 255])
    }

    /// A scene id, read as showman writes one (a bare number): it has no
    /// constructor outside showman.
    fn scene() -> SceneId {
        serde_json::from_str("7").expect("showman writes a scene id as a bare number")
    }

    /// The still of the scene, laid out alone.
    fn still(picture: &Handle) -> Still {
        Still {
            picture: picture.clone(),
            scene: scene(),
            alone: true,
        }
    }

    /// Follows `picture`, and returns the landing iced was handed, if any.
    fn follow(drawn: &mut Drawn, picture: &Handle) -> Option<Landing> {
        let mut asked = None;
        still(picture).follow(drawn, |_, landing| asked = Some(landing));
        asked
    }

    /// What iced's upload thread does: puts the still on the card.
    fn land(landing: &Landing, picture: &Handle) {
        *lock(landing) = Some(().load_image(picture));
    }

    #[test]
    fn a_still_that_landed_stays_on_while_the_one_after_it_goes_onto_the_card() {
        let (first, second, third) = (page(1), page(2), page(3));
        let mut drawn = Drawn::default();
        land(&follow(&mut drawn, &first).expect("asked"), &first);
        follow(&mut drawn, &first);
        assert!(drawn.shows(first.id()));

        // The second lands, drawn over the first in that frame; the third
        // is asked for before another frame takes the second.
        land(&follow(&mut drawn, &second).expect("asked"), &second);
        follow(&mut drawn, &third).expect("asked");

        assert!(
            drawn.shows(second.id()),
            "the first came back between the second and the third"
        );
    }

    #[test]
    fn a_still_iced_could_not_put_on_the_card_leaves_the_one_before_it_on_at_a_turn() {
        let (first, second, third) = (page(1), page(2), page(3));
        let mut drawn = Drawn::default();
        land(&follow(&mut drawn, &first).expect("asked"), &first);
        follow(&mut drawn, &first);

        let landing = follow(&mut drawn, &second).expect("asked");
        *lock(&landing) = Some(Err(Error::OutOfMemory));
        follow(&mut drawn, &third).expect("asked");

        assert!(drawn.shows(first.id()));
    }

    #[test]
    fn the_still_turned_to_is_on_once_iced_answers_even_that_it_could_not() {
        let (first, second) = (page(1), page(2));
        let mut drawn = Drawn::default();
        land(&follow(&mut drawn, &first).expect("asked"), &first);
        follow(&mut drawn, &first);

        let landing = follow(&mut drawn, &second).expect("asked");
        *lock(&landing) = Some(Err(Error::OutOfMemory));
        follow(&mut drawn, &second);

        assert!(drawn.shows(second.id()));
    }

    #[test]
    fn a_still_that_never_landed_leaves_the_one_before_it_on() {
        let (first, second, third) = (page(1), page(2), page(3));
        let mut drawn = Drawn::default();
        land(&follow(&mut drawn, &first).expect("asked"), &first);
        follow(&mut drawn, &first);

        follow(&mut drawn, &second).expect("asked");
        follow(&mut drawn, &third).expect("asked");

        assert!(drawn.shows(first.id()));
    }
}
