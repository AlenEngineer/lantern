//! What the stage window shows: the look's background, the program laid
//! out as its step says, and slides of text.

use iced::widget::{Space, container, image, stack};
use iced::{Color, ContentFit, Element, Fill};
use lantern_engine::{Look, Media};

use crate::handlers::FeedMsg;
use crate::output::fit;
use crate::output::resident::resident;
use crate::output::still::{self, still};
use crate::stage::Content;
use crate::ui::length;
use crate::{App, Message, stage};

impl App {
    /// Follows the look in hand, whatever changed it: another step going
    /// on, opening a plan, editing its look, saving the settings. Text is
    /// split again only when the look changed.
    pub(crate) fn sync_look(&mut self) {
        // With something on the projector, the stage's own: the engine
        // keeps it with the step that is on. With nothing on, the look of
        // the step picked in the plan, to see it before it goes up: its
        // sections and the step itself each change what the plan gives.
        let look = match &self.stage.program {
            Some(_) => self.stage.look.clone(),
            None => {
                let plan = self.engine.0.plan();
                match self.selected.and_then(|id| plan.position(id)) {
                    Some(at) => plan.look_at(at, &self.config.stage),
                    None => plan
                        .look
                        .clone()
                        .unwrap_or_else(|| self.config.stage.clone()),
                }
            }
        };
        if look != self.look {
            self.look = look;
            if self.slides.set_look(&self.look) {
                self.report_slides();
            }
        }
    }

    /// The look's background, with the program on top unless it failed.
    /// Blackout covers the program instead of removing it, so a video
    /// keeps playing and still reports its end; it's black whatever the
    /// look.
    pub(crate) fn stage_view(&self) -> Element<'_, Message> {
        // What may be cut to next is on the graphics card already, so it
        // shows the frame it's cut to.
        stack![self.stage_shown(), resident(self.media.resident())].into()
    }

    /// The stage as the audience sees it.
    fn stage_shown(&self) -> Element<'_, Message> {
        let look = &self.look;
        // Under a sound, the picture it was started over.
        let Some(scene) = self.stage.picture() else {
            // Blackout is black even with nothing on: not the look's image.
            if self.stage.blackout {
                return black(Space::new());
            }
            return backdrop(look, Space::new(), Over::Nothing);
        };
        let (content, over) = self.stage_content(scene);
        let shown = backdrop(look, content, over);
        // Fading, the stage with nothing on shows through what is on.
        let through = 1.0 - self.media.levels(&self.stage).picture;
        let shown = match through > 0.0 {
            true => stack![shown, veil(look, through)].into(),
            false => shown,
        };
        if self.stage.blackout {
            stack![shown, black(Space::new())].into()
        } else {
            shown
        }
    }

    /// What the stage shows of `scene`, laid out as it says, and what it
    /// stands over.
    pub(crate) fn stage_content<'a>(
        &'a self,
        scene: &'a lantern_engine::Scene,
    ) -> (Element<'a, Message>, Over) {
        let look = &self.look;
        let kind = self.slide_kind(&scene.resource, scene.frame());
        let nothing = || (Space::new().into(), Over::Nothing);
        let (content, over): (Element<'_, Message>, Over) =
            match (&scene.media, self.scene_text(scene)) {
                (Media::Failed { .. }, _) => nothing(),
                (_, Some(body)) => (slide(look, body, &kind), Over::Text),
                // A picture, or the page the stage is at once it's decoded
                // and on the card: until then, what was on stays on where it
                // may stand in, never black between; else nothing. `still`
                // keeps what was on only while this view keeps its shape
                // (see its doc).
                (_, None) => match self.media.content(scene.id) {
                    Some(Content::Image(_) | Content::Pages(_)) => {
                        match self.media.face(scene.id) {
                            Some(face) => (
                                still(face.clone(), scene.id, scene.layout.is_one()),
                                Over::Media,
                            ),
                            None => nothing(),
                        }
                    }
                    None | Some(Content::Sound(_)) => nothing(),
                    // YouTube's player covers the stage in a window of its
                    // own; under it, for the phone and the dashboard, its
                    // still.
                    Some(Content::Official { .. }) => match self.thumbs.get(&scene.resource) {
                        Some(handle) => (fit(image(handle)), Over::Media),
                        None => nothing(),
                    },
                    Some(Content::Video { player, .. }) => (
                        {
                            let id = scene.id;
                            stage::picture(player, Message::Feed(FeedMsg::Ended(id)), move |why| {
                                Message::Feed(FeedMsg::Broke(id, why))
                            })
                        },
                        Over::Media,
                    ),
                },
            };
        // YouTube's player can't be laid out with something else yet: it
        // fills the stage.
        let official = self.media.official() == Some(scene.id);
        match official {
            true => (content, over),
            false => self.laid_out(look, content, over, &scene.layout),
        }
    }

    /// `content` laid out with the second thing `layout` says: beside
    /// it, or in a band across its foot. A text is drawn as it would be on
    /// its own, its reference too; a picture, as kept with the plan.
    pub(crate) fn laid_out<'a>(
        &'a self,
        look: &Look,
        content: Element<'a, Message>,
        over: Over,
        layout: &lantern_engine::Layout,
    ) -> (Element<'a, Message>, Over) {
        use iced::Length::FillPortion;
        use lantern_engine::Layout;
        let Some(second) = layout.second() else {
            return (content, over);
        };
        let text = second.location.as_text().map(str::to_string);
        let picture = || -> Element<'a, Message> {
            match self.media.still(&second.id) {
                Some(Content::Image(handle)) => fit(image(handle.clone())),
                Some(Content::Pages(pages)) if !pages.is_empty() => fit(image(pages[0].clone())),
                _ => Space::new().into(),
            }
        };
        match layout {
            Layout::One => (content, over),
            Layout::Beside(_) => {
                let second: Element<'a, Message> = match &text {
                    Some(body) => slide(look, body.clone(), &self.slide_kind(second, usize::MAX)),
                    None => picture(),
                };
                let half = |part: Element<'a, Message>| {
                    container(part)
                        .center(Fill)
                        .width(FillPortion(1))
                        .padding(12)
                };
                // Text beside text reads over the look's image; beside a
                // picture, both stand on its colour.
                let over = match (over, &text) {
                    (Over::Text, Some(_)) => Over::Text,
                    _ => Over::Media,
                };
                (iced::widget::row![half(content), half(second)].into(), over)
            }
            Layout::LowerThird(_) => {
                let band: Element<'a, Message> = match &text {
                    Some(body) => {
                        let small = Look {
                            min_size: 240,
                            max_size: 900,
                            ..look.clone()
                        };
                        let words = match self.slide_kind(second, usize::MAX) {
                            Slide::Passage(reference) => format!("{reference}\n{body}"),
                            _ => body.clone(),
                        };
                        fit::fit_text(words, &small).into()
                    }
                    None => picture(),
                };
                let band = container(band)
                    .width(Fill)
                    .height(FillPortion(1))
                    .padding([8, 24])
                    .style(|_| {
                        container::Style::default()
                            .background(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.65))
                    });
                let laid = stack![
                    container(content).center(Fill),
                    iced::widget::column![Space::new().height(FillPortion(3)), band],
                ];
                (laid.into(), over)
            }
        }
    }

    /// Notes when what's on stage (scene or slide) changed.
    /// The text of `scene` now: its current slide, or for a clock, timer
    /// or countdown what it reads this second. A countdown counts from
    /// when it went on stage; lined up, it shows where it would start.
    pub(crate) fn scene_text(&self, scene: &lantern_engine::Scene) -> Option<String> {
        let Some(clock) = lantern_source_clock::Clock::of(&scene.resource) else {
            return self.slides.slide(scene);
        };
        let on_stage = match (&self.stage.program, self.service.shown_since) {
            (Some(program), Some((Some(shown), _, since)))
                if program.id == scene.id && shown == scene.id =>
            {
                Some(since.elapsed())
            }
            _ => None,
        };
        Some(clock.text(on_stage, length::now_of_day()))
    }

    /// How `resource`'s slide `frame` is set: a clock large, a passage
    /// with its verse in the corner (unless the look leaves it out).
    pub(crate) fn slide_kind(&self, resource: &lantern_engine::Resource, frame: usize) -> Slide {
        if lantern_source_clock::Clock::of(resource).is_some() {
            return Slide::Clock;
        }
        let passage = resource.meta.get("provider").map(String::as_str) == Some("bible");
        if !passage || self.look.no_reference {
            return Slide::Plain;
        }
        let verses: Vec<String> = resource
            .meta
            .get("verses")
            .map(|list| list.split(',').map(|v| v.trim().to_string()).collect())
            .unwrap_or_default();
        let labels = match resource.location.as_text() {
            Some(body) => self.slides.labels(body, &verses),
            None => Vec::new(),
        };
        Slide::Passage(reference(
            &resource.title,
            labels.get(frame).map(String::as_str),
            resource.meta.get("translation").map(String::as_str),
        ))
    }
}

/// What a backdrop is behind, which decides how much of it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// Nothing that needs reading: the image as it is.
    Nothing,
    /// Slide text: the image dimmed by the look's `dim`, so it reads.
    Text,
    /// A picture, page or video: only the colour, so what its shape leaves
    /// uncovered is plain bars, not strips of the look's image.
    Media,
}

/// `content` over the look's background: its colour, and its image
/// covering the stage, dimmed toward the colour under text.
pub(crate) fn backdrop<'a>(
    look: &Look,
    content: impl Into<Element<'a, Message>>,
    over: Over,
) -> Element<'a, Message> {
    let colour = fit::color(look.background);
    let content = container(content).center(Fill);
    let layers: Element<'a, Message> = match look.image.as_ref().filter(|_| over != Over::Media) {
        Some(path) => {
            let dimming = match over {
                Over::Nothing | Over::Media => 0.0,
                Over::Text => look.dimming(),
            };
            let dim = container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(move |_| {
                    container::Style::default().background(colour.scale_alpha(dimming))
                });
            stack![
                image(image::Handle::from_path(path))
                    .width(Fill)
                    .height(Fill)
                    .content_fit(ContentFit::Cover),
                dim,
                content,
            ]
            .into()
        }
        None => content.into(),
    };
    container(layers)
        .center(Fill)
        .clip(true)
        .style(move |_| container::Style::default().background(colour))
        .into()
}

/// The stage with nothing on, `amount` of the way over what is on: the
/// look's image, else its colour. A crossfade from or to it, laid over.
pub(crate) fn veil<'a>(look: &Look, amount: f32) -> Element<'a, Message> {
    let Some(path) = &look.image else {
        let colour = fit::color(look.background).scale_alpha(amount);
        return container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style::default().background(colour))
            .into();
    };
    container(
        image(image::Handle::from_path(path))
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .opacity(amount),
    )
    .width(Fill)
    .height(Fill)
    .clip(true)
    .into()
}

pub(crate) fn black<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .center(Fill)
        .style(|_| container::Style::default().background(Color::BLACK))
        .into()
}

pub(crate) fn fit(image: image::Image<image::Handle>) -> Element<'static, Message> {
    image
        .width(Fill)
        .height(Fill)
        .content_fit(still::FIT)
        .into()
}

/// Resolves after `delay`, timed on its own thread.
/// How a slide of text is set.
pub(crate) enum Slide {
    Plain,
    /// A clock, timer or countdown: a few figures, set large.
    Clock,
    /// A Bible passage, with this in the stage's lower corner: the verse
    /// it's at and the translation.
    Passage(String),
}

/// What the corner says of a passage: `Juan 3:17 · RVG`. `title` is the
/// passage's (`Juan 3:16-18`), `verse` the slide's (`17`, or `17a` for
/// the first part of a long one). Without a verse, or for a passage over
/// more than one chapter, the title as it is.
pub(crate) fn reference(title: &str, verse: Option<&str>, translation: Option<&str>) -> String {
    let verse = verse.map(|v| v.trim_end_matches(|c: char| c.is_ascii_lowercase()));
    let chapter = title.split(':').next().unwrap_or(title);
    let at = match verse.filter(|v| !v.is_empty() && title.matches(':').count() <= 1) {
        Some(verse) => format!("{chapter}:{verse}"),
        None => title.to_string(),
    };
    match translation {
        Some(translation) => format!("{at} · {translation}"),
        None => at,
    }
}

/// `body` as the stage sets it: as large as fits, and for a passage its
/// reference small in the lower right corner, inside the margin the text
/// leaves free.
pub(crate) fn slide<'a>(look: &Look, body: String, kind: &Slide) -> Element<'a, Message> {
    use iced::Length::FillPortion;
    match kind {
        Slide::Plain => fit::fit_text(body, look).into(),
        Slide::Clock => fit::fit_text(body, &clock_look(look)).into(),
        Slide::Passage(corner) => {
            // A box a twelfth of the stage tall; its text fills it.
            let small = Look {
                min_size: 240,
                max_size: 600,
                ..look.clone()
            };
            let corner = iced::widget::column![
                Space::new().height(FillPortion(11)),
                iced::widget::row![
                    Space::new().width(FillPortion(5)),
                    container(fit::fit_text(corner.clone(), &small)).width(FillPortion(4)),
                ]
                .height(FillPortion(1)),
            ];
            stack![fit::fit_text(body, look), corner].into()
        }
    }
}

/// `look` for a clock, timer or countdown: the same, but with its few
/// figures allowed several times the size a passage's text gets.
pub(crate) fn clock_look(look: &Look) -> Look {
    let (least, most) = look.sizes();
    Look {
        min_size: least,
        max_size: most.saturating_mul(4).max(360),
        ..look.clone()
    }
}

/// How many frames a scene shows: its pages or slides, 1 when not known.
pub(crate) fn frame_count(scene: &lantern_engine::Scene) -> usize {
    match &scene.media {
        Media::Frames {
            count: Some(count), ..
        } => count.get(),
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::reference;

    #[test]
    fn the_corner_says_the_verse_the_passage_is_at() {
        assert_eq!(
            reference("Juan 3:16-18", Some("17"), Some("RVG")),
            "Juan 3:17 · RVG"
        );
        assert_eq!(
            reference("Juan 3:16", Some("16a"), Some("RVG")),
            "Juan 3:16 · RVG"
        );
        assert_eq!(reference("Salmos 23", Some("4"), None), "Salmos 23:4");
        assert_eq!(reference("Juan 3:16", None, Some("RVG")), "Juan 3:16 · RVG");
        // Over two chapters the verse alone wouldn't say which.
        assert_eq!(
            reference("Juan 3:36-4:2", Some("1"), Some("RVG")),
            "Juan 3:36-4:2 · RVG"
        );
    }
}
