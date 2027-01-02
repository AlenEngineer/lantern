use std::fmt;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use lantern_resource::{Kind, Location, Resource};
use serde::{Deserialize, Serialize};

use crate::fade::FadeTime;
use crate::fit::text_slides;
use crate::layout::Layout;
use crate::look::Look;

/// Names one scene for its whole life.
///
/// The [`Showman`](crate::Showman) is the only code that makes ids, and it
/// keeps two rules:
/// - an id is never reused, even after the stage is cleared;
/// - an id never changes slot. [`take`](crate::Showman::take) gives the new
///   program scene a fresh id, so a report meant for the preview can never
///   land on program.
///
/// So a report tagged with an id reaches the scene it was made for, or
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SceneId(u64);

impl SceneId {
    pub(crate) fn new(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Display for SceneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "scene #{}", self.0)
    }
}

/// A resource as it is being presented, in program or in preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// Which scene this is. Renderers tag their reports with it.
    pub id: SceneId,
    /// What is presented.
    pub resource: Arc<Resource>,
    /// How it is presented right now.
    pub media: Media,
    /// It comes up from nothing over this long, from when the stage has
    /// it ready: its picture, and its sound. `None` comes up at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<FadeTime>,
    /// How it is laid out with a second thing, while it is what the
    /// audience sees.
    #[serde(default, skip_serializing_if = "Layout::is_one")]
    pub layout: Layout,
    /// Inline text's slides, a list for each stanza ([`text_slides`]): split
    /// as it goes on stage, for the look and layout it goes on in, and kept
    /// while it is there. So its frame's number stays a place in its words,
    /// however the stage comes to look. Empty for anything else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slides: Vec<Vec<String>>,
}

/// How a scene is presented. Exactly one shape at a time, so "playing, on
/// frame 3 of 5" can't be represented.
///
/// The engine guesses the shape when the scene is made. The renderer is the
/// authority, and its [`MediaReport`]s replace the guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Media {
    /// Stanzas, pages or slides. A still image, a web page, or a page
    /// opened out of its file is one frame.
    Frames(Frames),
    /// Audio or video on a timeline.
    Timed(Timed),
    /// The stage, or the app for it, reported that it can't present the
    /// scene. There are no frames to step through and nothing to play. A
    /// later `Frames` or `Timeline` report (a retry that worked) replaces it.
    Failed {
        /// What was reported, for the operator.
        reason: String,
    },
}

/// Which frame a scene is on, and of how many.
///
/// The current frame is below the count whenever the count is known. The
/// fields are private to keep it so, and so that what an unknown count
/// means is decided here and not by each reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "FramesOnWire")]
pub struct Frames {
    frame: usize,
    count: Option<NonZeroUsize>,
}

/// [`Frames`] as sent, before its frame is brought within its count.
#[derive(Deserialize)]
struct FramesOnWire {
    frame: usize,
    count: Option<NonZeroUsize>,
}

impl From<FramesOnWire> for Frames {
    fn from(sent: FramesOnWire) -> Self {
        Frames::new(sent.count).at(sent.frame)
    }
}

impl Frames {
    /// The first of `count` frames; `None` when the stage has yet to count
    /// them.
    pub fn new(count: Option<NonZeroUsize>) -> Self {
        Self { frame: 0, count }
    }

    /// The same frames, turned to `frame`: past the last is the last, once
    /// the count is known.
    pub(crate) fn at(self, frame: usize) -> Self {
        Self {
            frame: self.count.map_or(frame, |count| frame.min(count.get() - 1)),
            ..self
        }
    }

    /// The current frame, from 0.
    pub fn current(self) -> usize {
        self.frame
    }

    /// How many there are. `None` until the stage reports it (documents,
    /// decks).
    pub fn count(self) -> Option<NonZeroUsize> {
        self.count
    }

    /// Whether frame `n`, from 0, can be turned to. While the count isn't
    /// known any can: a document still being counted is not taken for one
    /// page, and a frame past its end is brought back to the last when the
    /// count comes.
    pub fn has_frame(self, n: usize) -> bool {
        self.count.is_none_or(|count| n < count.get())
    }

    /// Where it is, as every screen writes it: "2 / 5", or "2 / …" while the
    /// count isn't known. `None` for a single frame, which has nothing to say.
    pub fn label(self) -> Option<String> {
        let of = self
            .count
            .map_or_else(|| "…".to_owned(), |count| count.to_string());
        self.has_frame(1)
            .then(|| format!("{} / {of}", frame_number(self.frame)))
    }
}

/// What people call frame `n`, counted from 0: the first is 1.
pub fn frame_number(n: usize) -> usize {
    n + 1
}

/// The timeline of a timed scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timed {
    /// Starts `Paused`, because pressing play is always a deliberate act.
    pub playback: Playback,
    /// The last position the stage reported, or the target of the last seek,
    /// whichever came later. While playing it moves only when the stage
    /// reports, so a dashboard may extrapolate between reports.
    #[serde(rename = "position_ms", with = "millis")]
    pub position: Duration,
    /// `None` until the stage reports it, and for streams without an end.
    #[serde(rename = "duration_ms", with = "millis_opt")]
    pub duration: Option<Duration>,
}

/// Where a timed scene is in its life.
///
/// The operator moves between `Paused` and `Playing`. Only the stage's
/// [`MediaReport::Ended`] reaches `Ended`. From `Ended`, `play` replays from
/// the start and a seek returns to `Paused`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Playback {
    /// Paused, or not started. A scene still loading is paused.
    Paused,
    /// Playing.
    Playing,
    /// Reached the end.
    Ended,
}

/// What a renderer learned about one scene's media, sent with the scene's id.
///
/// Every report states an absolute fact, so sending one twice changes
/// nothing and a lost report is fixed by the next one. A report for a scene
/// that has left the stage is ignored.
///
/// Serializable so a webview stage can send reports across a process
/// boundary. Externally tagged, because two variants wrap a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaReport {
    /// The stage presents the scene as this many frames: the pages of a PDF
    /// or the slides of a deck. The current frame is clamped to the count.
    /// Ignored for inline text, whose slides are counted by
    /// [`text_slides`], and for timed scenes (a stage that can't play one
    /// reports `Failed`).
    Frames(NonZeroUsize),
    /// The stage plays the scene on a timeline of this length. A frames
    /// scene becomes timed and starts paused, so the stage must hold it
    /// paused until a `Playback` event says otherwise. Ignored for inline
    /// text.
    Timeline {
        /// `None` for a stream without an end.
        #[serde(rename = "duration_ms", with = "millis_opt")]
        duration: Option<Duration>,
    },
    /// Where playback is now. Send it about four times a second while
    /// playing, and once after a seek or a pause settles. Ignored once the
    /// scene has ended, so a report already in flight at the end of the
    /// video can't pull it back.
    Position(#[serde(with = "millis")] Duration),
    /// Playback reached the end.
    Ended,
    /// The stage can't present the scene. It draws the look's backdrop in the
    /// scene's place (a sound that failed leaves the picture under it), and
    /// the reason goes to the operator. Play, pause and seek are refused
    /// from then on.
    Failed {
        /// Shown to the operator.
        reason: String,
    },
}

impl Scene {
    pub(crate) fn new(id: SceneId, resource: Arc<Resource>) -> Self {
        let media = Media::guess(&resource);
        Self {
            id,
            resource,
            media,
            fade_in: None,
            layout: Layout::One,
            slides: Vec::new(),
        }
    }

    /// A scene laid out as `layout` says on a stage that looks as `look`
    /// does, starting at `frame`, for a resource shown in frames: one gone
    /// back to where it was left. Past its last frame is its last, as soon
    /// as the count is known.
    pub(crate) fn new_at(
        id: SceneId,
        resource: Arc<Resource>,
        frame: usize,
        layout: Layout,
        look: &Look,
    ) -> Self {
        let mut scene = Self {
            layout,
            ..Self::new(id, resource)
        }
        .split_for(look);
        if let Media::Frames(frames) = &mut scene.media {
            *frames = frames.at(frame);
        }
        scene
    }

    /// The scene as it goes on a stage that looks as `look` does: inline
    /// text split into its slides; anything else as it is.
    pub fn split_for(self, look: &Look) -> Self {
        let Some(slides) = text_slides(&self.resource, &self.layout, look) else {
            return self;
        };
        let count = NonZeroUsize::new(slides.iter().map(Vec::len).sum());
        Self {
            media: Media::Frames(Frames::new(count.or(Some(NonZeroUsize::MIN))).at(self.frame())),
            slides,
            ..self
        }
    }

    /// Whether it is a sound: something heard, with nothing to show.
    pub fn sounds_only(&self) -> bool {
        self.resource.kind == Kind::Audio && self.resource.location.as_text().is_none()
    }

    /// Which frame it is on, and of how many. `None` for timed and failed
    /// scenes.
    pub fn position(&self) -> Option<Frames> {
        match self.media {
            Media::Frames(frames) => Some(frames),
            Media::Timed(_) | Media::Failed { .. } => None,
        }
    }

    /// The current frame. 0 for timed and failed scenes.
    pub fn frame(&self) -> usize {
        self.position().map_or(0, Frames::current)
    }

    /// Whether frame `n`, from 0, can be turned to, as
    /// [`Frames::has_frame`] says. Never for timed and failed scenes.
    pub fn has_frame(&self, n: usize) -> bool {
        self.position().is_some_and(|frames| frames.has_frame(n))
    }

    /// Whether there is a frame after the current one, or may be while the
    /// count isn't known.
    pub fn has_next_frame(&self) -> bool {
        self.has_frame(self.frame() + 1)
    }

    /// Whether it is in frames the stage hasn't counted yet: a document
    /// still being read.
    pub fn uncounted(&self) -> bool {
        self.position()
            .is_some_and(|frames| frames.count().is_none())
    }

    /// How many frames it goes through by itself, on a step's time: those
    /// counted. One not counted yet is one frame, as is one with no frames.
    pub fn timed_frames(&self) -> usize {
        self.position()
            .and_then(Frames::count)
            .map_or(1, NonZeroUsize::get)
    }

    /// Whether it is on the last of its [`timed_frames`](Self::timed_frames):
    /// a step whose time is up goes on, rather than turn to a frame that may
    /// not be there.
    pub fn on_last_timed(&self) -> bool {
        self.frame() + 1 >= self.timed_frames()
    }

    /// The text of the current frame, for inline text.
    pub fn text(&self) -> Option<&str> {
        let slide = self.slides.iter().flatten().nth(self.frame())?;
        Some(slide)
    }

    /// For each of its [`slides`](Self::slides), whether a layout with a title
    /// sets its first line as one: those that start inside their stanza's
    /// first line. So a heading is a title on its first slide alone, and a
    /// paragraph or verse that takes several slides looks the same on each,
    /// whatever closing line is under it.
    pub fn titled(&self) -> impl Iterator<Item = bool> {
        let body = self.resource.location.as_text().unwrap_or_default();
        let stanzas = text_frames(body).into_iter().zip(&self.slides);
        stanzas.flat_map(|(stanza, slides)| {
            let titled = titled(&stanza);
            slides.iter().scan(0_usize, move |before, slide| {
                let start = *before;
                *before += letters(slide);
                Some(titled.contains(&start))
            })
        })
    }

    /// The timeline, for timed scenes.
    pub fn timed(&self) -> Option<&Timed> {
        match &self.media {
            Media::Timed(timed) => Some(timed),
            Media::Frames(_) | Media::Failed { .. } => None,
        }
    }
}

impl Media {
    /// The engine's guess before any renderer has spoken. The one place that
    /// decides frames versus timeline from a resource.
    pub fn guess(resource: &Resource) -> Media {
        let one = Media::Frames(Frames::new(Some(NonZeroUsize::MIN)));
        match (&resource.location, &resource.kind) {
            // Its slides take a look to count ([`Scene::split_for`]).
            (Location::Inline(_), _) => one,
            (_, Kind::Video | Kind::Audio) => Media::Timed(Timed::start(None)),
            (_, Kind::Image | Kind::Web) => one,
            (_, Kind::Document | Kind::Presentation) if resource.page_of().is_some() => one,
            (_, Kind::Document | Kind::Presentation | Kind::Text | Kind::Other(_)) => {
                Media::Frames(Frames::new(None))
            }
        }
    }

    /// What `report` turns this media into, or `None` if the report doesn't
    /// apply to it. The `Showman` broadcasts the result, so mirrors never
    /// re-run this policy.
    pub(crate) fn after(&self, resource: &Resource, report: &MediaReport) -> Option<Media> {
        use MediaReport as R;
        match (self, report) {
            (_, R::Frames(_)) if resource.location.as_text().is_some() => None,
            (Media::Frames(frames), R::Frames(count)) => Some(Media::Frames(
                Frames::new(Some(*count)).at(frames.current()),
            )),
            (Media::Failed { .. }, R::Frames(count)) => {
                Some(Media::Frames(Frames::new(Some(*count))))
            }
            (Media::Timed(_), R::Frames(_)) => None,

            (Media::Timed(timed), R::Timeline { duration }) => {
                Timed::reported(resource, Some(*timed), *duration).map(Media::Timed)
            }
            (Media::Frames(_) | Media::Failed { .. }, R::Timeline { duration }) => {
                Timed::reported(resource, None, *duration).map(Media::Timed)
            }

            (Media::Timed(timed), R::Position(position)) if timed.playback != Playback::Ended => {
                Some(Media::Timed(Timed {
                    position: *position,
                    ..*timed
                }))
            }
            (Media::Timed(timed), R::Ended) => {
                let mut timed = *timed;
                timed.end();
                Some(Media::Timed(timed))
            }

            (_, R::Failed { reason }) => Some(Media::Failed {
                reason: reason.clone(),
            }),

            (_, R::Position(_) | R::Ended) => None,
        }
    }
}

impl Timed {
    fn start(duration: Option<Duration>) -> Self {
        Self {
            playback: Playback::Paused,
            position: Duration::ZERO,
            duration,
        }
    }

    /// The timeline `resource` is made with, paused at the start, if the
    /// engine's guess for it is one. [`Showman::show`] then plays it.
    ///
    /// [`Showman::show`]: crate::Showman::show
    pub fn guessed(resource: &Resource) -> Option<Timed> {
        match Media::guess(resource) {
            Media::Timed(timed) => Some(timed),
            Media::Frames(_) | Media::Failed { .. } => None,
        }
    }

    /// The timeline of `resource` after the stage reports one `duration`
    /// long, as [`MediaReport::Timeline`] does: `was`, with that length and
    /// its playhead within it, or, where there was none, a new one paused
    /// at the start. `None` for inline text, which is slides and never
    /// plays.
    pub fn reported(
        resource: &Resource,
        was: Option<Timed>,
        duration: Option<Duration>,
    ) -> Option<Timed> {
        if resource.location.as_text().is_some() {
            return None;
        }
        Some(match was {
            Some(was) => {
                let now = Timed { duration, ..was };
                Timed {
                    position: now.within(was.position),
                    ..now
                }
            }
            None => Timed::start(duration),
        })
    }

    /// `at`, kept within the length where it is known.
    pub fn within(&self, at: Duration) -> Duration {
        self.duration.map_or(at, |end| at.min(end))
    }

    /// Moves the playhead, clamped to the length when known. A timeline
    /// moved off its end is no longer ended.
    pub fn seek(&mut self, position: Duration) {
        self.position = self.within(position);
        if self.playback == Playback::Ended {
            self.playback = Playback::Paused;
        }
    }

    /// Plays, as [`Showman::play`] does: from the start once ended.
    ///
    /// [`Showman::play`]: crate::Showman::play
    pub fn play(&mut self) {
        if self.playback == Playback::Ended {
            self.position = Duration::ZERO;
        }
        self.playback = Playback::Playing;
    }

    /// Pauses, as [`Showman::pause`] does: changes nothing once ended.
    ///
    /// [`Showman::pause`]: crate::Showman::pause
    pub fn pause(&mut self) {
        if self.playback == Playback::Playing {
            self.playback = Playback::Paused;
        }
    }

    /// Reaches the end, as the stage's [`MediaReport::Ended`] does: the
    /// playhead goes to the end, where its length is known.
    pub fn end(&mut self) {
        self.playback = Playback::Ended;
        self.position = self.duration.unwrap_or(self.position);
    }
}

/// [`Scene::titled`]'s rule: where in `stanza` a titled slide starts, in
/// [`letters`] before it.
fn titled(stanza: &str) -> Range<usize> {
    0..letters(stanza.lines().next().unwrap_or_default())
}

/// How many characters of `text` aren't spaces or line ends. A split drops or
/// changes only those, so this finds a slide's place in its stanza.
fn letters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// Splits text into slides that each `fits` the stage: first at blank
/// lines (stanzas, verses), then a stanza that doesn't fit at its lines,
/// a line that doesn't at its sentences, and a sentence that doesn't at
/// its words. Each slide takes as many pieces as fit, in order. A single
/// word that doesn't fit goes on on the next slide. Short lines beside a
/// long one share a slide with part of it: a heading with the paragraph under
/// it, a closing line with the one over it.
///
/// `fits` must say yes to every piece of something it says yes to.
pub fn fit_frames(body: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    fit_stanzas(body, |slide, _| fits(slide))
        .into_iter()
        .flatten()
        .collect()
}

/// [`fit_frames`], kept per stanza: each stanza's slides, so a slide can
/// be named after the verse or stanza it came from. `fits` is also told
/// whether the slide is [titled](Scene::titled).
pub fn fit_stanzas(body: &str, fits: impl Fn(&str, bool) -> bool) -> Vec<Vec<String>> {
    text_frames(body)
        .into_iter()
        .map(|stanza| {
            let titled = titled(&stanza);
            let fits = |text: &str, before: usize| fits(text, titled.contains(&before));
            if fits(&stanza, 0) {
                vec![stanza]
            } else {
                pack(&stanza, &fits)
            }
        })
        .collect()
}

/// A name for each slide, given how many slides each stanza became and
/// the stanzas' own names (a passage's verse numbers; numbered from 1 when
/// there are none, or too few): `16`, or `16a`, `16b` for a verse that took
/// two slides.
pub fn slide_labels(pieces: &[usize], names: &[String]) -> Vec<String> {
    let mut labels = Vec::new();
    for (stanza, &count) in pieces.iter().enumerate() {
        let name = names
            .get(stanza)
            .filter(|_| names.len() == pieces.len())
            .cloned()
            .unwrap_or_else(|| (stanza + 1).to_string());
        if count == 1 {
            labels.push(name);
        } else {
            labels.extend((0..count).map(|part| format!("{name}{}", letter(part))));
        }
    }
    labels
}

/// `a`, `b`, … `z`, then `aa`, `ab`, … for a stanza split very finely.
fn letter(part: usize) -> String {
    let alphabet = |n: usize| char::from(b'a' + u8::try_from(n % 26).unwrap_or(0));
    if part < 26 {
        alphabet(part).to_string()
    } else {
        format!("{}{}", alphabet(part / 26 - 1), alphabet(part))
    }
}

/// How a text that doesn't fit is cut, coarsest first.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Lines,
    Sentences,
    Words,
    /// Only a run with no space in it that is longer than a whole slide.
    Letters,
}

impl Cut {
    fn finer(self) -> Option<Cut> {
        match self {
            Cut::Lines => Some(Cut::Sentences),
            Cut::Sentences => Some(Cut::Words),
            Cut::Words => Some(Cut::Letters),
            Cut::Letters => None,
        }
    }

    /// The pieces of `text`, and what joins two of them on one slide.
    fn pieces(self, text: &str) -> (Vec<&str>, &'static str) {
        match self {
            Cut::Lines => (
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect(),
                "\n",
            ),
            Cut::Sentences => (sentences(text), " "),
            Cut::Words => (text.split_whitespace().collect(), " "),
            Cut::Letters => (text.split_inclusive(|_| true).collect(), ""),
        }
    }
}

/// A piece of a stanza that is kept whole on one slide.
#[derive(Clone, Copy)]
struct Piece<'a> {
    text: &'a str,
    cut: Cut,
    /// What goes between it and the piece before it on a slide.
    join: &'static str,
    /// How long the line it is of is, in characters.
    line: usize,
}

impl<'a> Piece<'a> {
    fn all(text: &'a str, cut: Cut, before: &'static str) -> Vec<Piece<'a>> {
        let (texts, between) = cut.pieces(text);
        let joins = std::iter::once(before).chain(std::iter::repeat(between));
        let piece = |(text, join): (&'a str, _)| Piece {
            text,
            cut,
            join,
            line: text.chars().count(),
        };
        texts.into_iter().zip(joins).map(piece).collect()
    }

    fn starts_line(&self) -> bool {
        self.join == "\n"
    }

    /// Whether it reads as the end of what is above it, as "— Juan 3:16" and
    /// "Amén." do, and not as a heading.
    fn closes(&self) -> bool {
        self.text.starts_with(['—', '–', '-', '(']) || self.text.ends_with('.')
    }
}

/// Whether `lines` are whole lines too short to be left without `beside`, a
/// piece of the line next to them: that line is over twice as long as they
/// are together. One that leaves them alone on a slide then fills most of a
/// slide itself, so it is a paragraph, and no item of a list with them.
fn short_beside(lines: &[Piece<'_>], beside: &Piece<'_>) -> bool {
    let length: usize = lines.iter().map(|piece| piece.line).sum();
    lines.iter().all(|piece| piece.cut == Cut::Lines) && beside.line > 2 * length
}

/// Whether `beside` is to be cut so that `lines`, which have a slide to
/// themselves, share one with part of it: where they are
/// [short beside it](short_beside), and it is more than one word.
fn strands(lines: &[Piece<'_>], beside: &Piece<'_>) -> bool {
    beside.text.contains(char::is_whitespace) && short_beside(lines, beside)
}

/// Cuts the piece at `at` in place, no finer than makes several of it.
/// Whether it could be.
fn cut_finer(pieces: &mut Vec<Piece<'_>>, at: usize) -> bool {
    let Piece {
        text,
        cut,
        join,
        line,
    } = pieces[at];
    let finer = std::iter::successors(cut.finer(), |cut| cut.finer())
        .map(|cut| Piece::all(text, cut, join))
        .find(|finer| finer.len() > 1);
    let Some(finer) = finer else { return false };
    let finer = finer.into_iter().map(|piece| Piece { line, ..piece });
    pieces.splice(at..=at, finer);
    true
}

/// `pieces` as the words of one slide.
fn run(pieces: &[Piece<'_>]) -> String {
    let mut slide = String::new();
    for (n, piece) in pieces.iter().enumerate() {
        if n > 0 {
            slide.push_str(piece.join);
        }
        slide.push_str(piece.text);
    }
    slide
}

/// `stanza`, which doesn't fit, as slides that do. Where short lines still
/// have a slide to themselves beside a long piece, as a closing line may, that
/// piece is cut finer and the stanza filled again, so they share its slide.
/// `fits` is told how many [`letters`] of the stanza come before the slide.
fn pack(stanza: &str, fits: &impl Fn(&str, usize) -> bool) -> Vec<String> {
    let mut pieces = Piece::all(stanza, Cut::Lines, "\n");
    loop {
        let filled = fill(&mut pieces, fits);
        let cuts = even(&pieces, filled, fits);
        let long = beside_short_lines(&pieces, &cuts);
        if !long.is_some_and(|at| cut_finer(&mut pieces, at)) {
            let slide = |cut: &[usize]| run(&pieces[cut[0]..cut[1]]);
            return cuts.windows(2).map(slide).collect();
        }
    }
}

/// Fills each slide in turn, cutting a piece finer that doesn't fit, or that
/// would leave a heading over it alone: the slides' boundaries in `pieces`,
/// from 0 to its end. Measuring is the cost, so each slide's run of pieces is
/// found by doubling it until it doesn't fit and then halving back: about
/// 2·log(n) measures a slide rather than one a piece.
fn fill(pieces: &mut Vec<Piece<'_>>, fits: &impl Fn(&str, usize) -> bool) -> Vec<usize> {
    let mut cuts = vec![0];
    let (mut from, mut before) = (0, 0);
    while !fits(pieces[0].text, 0) && cut_finer(pieces, 0) {}
    while from < pieces.len() {
        let fit =
            |pieces: &[Piece<'_>], count: usize| fits(&run(&pieces[from..from + count]), before);
        // `good` pieces fit; `bad` don't, or run past the end.
        let (mut good, mut bad) = (1, 2);
        while from + bad <= pieces.len() && fit(pieces, bad) {
            good = bad;
            bad *= 2;
        }
        bad = bad.min(pieces.len() - from + 1);
        while bad - good > 1 {
            let middle = (good + bad) / 2;
            if fit(pieces, middle) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        let next = from + good;
        let after = before + letters(&run(&pieces[from..next]));
        let mut cut = false;
        while next < pieces.len() && !fits(pieces[next].text, after) && cut_finer(pieces, next) {
            cut = true;
        }
        // The start of a line just cut may go on under the lines before it.
        if cut && pieces[next].starts_line() {
            continue;
        }
        // As may that of one these lines are too short to be left without.
        if next < pieces.len()
            && strands(&pieces[from..next], &pieces[next])
            && cut_finer(pieces, next)
        {
            continue;
        }
        let end = over_heading(pieces, from, next);
        before += letters(&run(&pieces[from..end]));
        from = end;
        cuts.push(from);
    }
    cuts
}

/// Where the slide of `pieces` from `from` up to `to` ends, so that a heading
/// at its foot starts the next slide, over its text: short lines between two
/// long ones. Only in a stanza whose last line is long. In one that ends with
/// a short line, those further up may be sources, each of the quote above it,
/// as well as headings, so they stay where they are.
fn over_heading(pieces: &[Piece<'_>], from: usize, to: usize) -> usize {
    let (Some(below), [.., before_last, last]) = (pieces.get(to), pieces) else {
        return to;
    };
    let short = |line: &Piece<'_>, beside| short_beside(std::slice::from_ref(line), beside);
    // A last line under a source, or under a quote as short as it is, is told
    // by `below`; one under a heading of its own is a paragraph.
    let ends_short = short(last, before_last) || (short(last, below) && !short(before_last, last));
    if ends_short || !below.starts_line() {
        return to;
    }
    let heads = |at: &usize| !pieces[*at].closes() && short_beside(&pieces[*at..to], below);
    let Some(heading) = (from + 1..to).rev().take_while(heads).last() else {
        return to;
    };
    let above = &pieces[heading - 1];
    if above.closes() || short_beside(&pieces[heading..to], above) {
        heading
    } else {
        to
    }
}

/// `cuts` moved so the slides read evenly. Filling each slide in turn
/// leaves the last one short, so its text would be set much larger. The same
/// number of slides cut at even lengths is taken when that shortens the
/// longest slide and they all still fit; else the last two are, by the same
/// rule.
fn even(pieces: &[Piece<'_>], cuts: Vec<usize>, fits: &impl Fn(&str, usize) -> bool) -> Vec<usize> {
    let count = cuts.len() - 1;
    let texts: Vec<&str> = pieces.iter().map(|piece| piece.text).collect();
    let slides = |cuts: &[usize]| -> Vec<String> {
        let slide = |cut: &[usize]| run(&pieces[cut[0]..cut[1]]);
        cuts.windows(2).map(slide).collect()
    };
    let longest = |slides: &[String]| slides.iter().map(|s| s.chars().count()).max();
    for kept in [0, count.saturating_sub(2)] {
        let from = cuts[kept];
        let evened = even_cuts(&texts[from..], count - kept);
        let mut evened: Vec<usize> = evened.iter().map(|cut| from + cut).collect();
        for n in 1..evened.len() {
            evened[n] = over_heading(pieces, evened[n - 1], evened[n]);
        }
        let new = slides(&evened);
        let mut before = letters(&run(&pieces[..from]));
        if longest(&new) < longest(&slides(&cuts[kept..]))
            && new.iter().all(|slide| {
                let start = before;
                before += letters(slide);
                fits(slide, start)
            })
        {
            return [&cuts[..kept], &evened[..]].concat();
        }
    }
    cuts
}

/// The piece to cut where lines [short beside it](short_beside) have a slide
/// to themselves: the one after them, as under a heading, or else the one
/// before.
fn beside_short_lines(pieces: &[Piece<'_>], cuts: &[usize]) -> Option<usize> {
    cuts.windows(2).find_map(|cut| {
        let lines = &pieces[cut[0]..cut[1]];
        let long = |at: &usize| pieces.get(*at).is_some_and(|p| strands(lines, p));
        let beside = [Some(cut[1]), cut[0].checked_sub(1)];
        beside.into_iter().flatten().find(long)
    })
}

/// Where to cut `pieces` into `count` runs of about the same length in
/// characters: the run boundaries, from 0 to `pieces.len()`.
fn even_cuts(pieces: &[&str], count: usize) -> Vec<usize> {
    let lengths: Vec<usize> = pieces.iter().map(|p| p.chars().count() + 1).collect();
    let total: usize = lengths.iter().sum();
    let mut cuts = vec![0];
    let mut so_far: usize = 0;
    for (at, length) in lengths.iter().enumerate() {
        let wanted = total * cuts.len() / count;
        let left = pieces.len() - at;
        let runs_left = count - cuts.len();
        // Cut before this piece if that lands nearer the wanted length,
        // or if every remaining run needs a piece of its own.
        if cuts.len() < count
            && at > *cuts.last().unwrap_or(&0)
            && (so_far.abs_diff(wanted) <= (so_far + length).abs_diff(wanted) || left == runs_left)
        {
            cuts.push(at);
        }
        so_far += length;
    }
    cuts.push(pieces.len());
    cuts
}

/// `text` cut after each `.`, `!`, `?`, `;` or `:` that a space follows,
/// the punctuation kept with its sentence.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let ends = matches!(c, '.' | '!' | '?' | ';' | ':')
            && chars.peek().is_some_and(|(_, next)| next.is_whitespace());
        if ends {
            let end = at + c.len_utf8();
            found.push(text[start..end].trim());
            start = end;
        }
    }
    found.push(text[start..].trim());
    found.retain(|s| !s.is_empty());
    found
}

/// Splits text into slides at blank lines. Lines within a slide are kept;
/// surrounding whitespace is trimmed.
///
/// A line ends wherever Unicode says one must (UAX #14), and with `\n` alone
/// in the slides, so the page breaks a slide at no character that wasn't
/// counted as a line's end here.
pub fn text_frames(body: &str) -> Vec<String> {
    let ends = |c| {
        matches!(
            c,
            '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    };
    let body = body.replace("\r\n", "\n");
    let mut frames = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in body.split(ends) {
        if line.trim().is_empty() {
            if !current.is_empty() {
                frames.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line.trim_end());
        }
    }
    if !current.is_empty() {
        frames.push(current.join("\n"));
    }
    frames
}

/// Durations cross the wire as whole milliseconds.
pub(crate) mod millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        to_millis(*value).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        u64::deserialize(deserializer).map(Duration::from_millis)
    }

    pub(super) fn to_millis(value: Duration) -> u64 {
        u64::try_from(value.as_millis()).unwrap_or(u64::MAX)
    }
}

/// [`millis`] for `Option<Duration>`.
pub(crate) mod millis_opt {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<Duration>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.map(super::millis::to_millis).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Duration>, D::Error> {
        Option::<u64>::deserialize(deserializer).map(|ms| ms.map(Duration::from_millis))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_are_named_after_their_verses() {
        let verses = |list: &[&str]| list.iter().map(|v| (*v).to_string()).collect::<Vec<_>>();
        assert_eq!(
            slide_labels(&[1, 1, 1], &verses(&["16", "17", "18"])),
            ["16", "17", "18"]
        );
        assert_eq!(
            slide_labels(&[1, 2, 1], &verses(&["16", "17", "18"])),
            ["16", "17a", "17b", "18"]
        );
        assert_eq!(slide_labels(&[1, 1], &[]), ["1", "2"], "a hymn's stanzas");
        assert_eq!(
            slide_labels(&[2], &verses(&["1", "2"])),
            ["1a", "1b"],
            "names that don't match"
        );
        let long = slide_labels(&[28], &[]);
        assert_eq!(
            (long[25].as_str(), long[26].as_str(), long[27].as_str()),
            ("1z", "1aa", "1ab")
        );
    }

    #[test]
    fn fit_stanzas_keeps_each_stanzas_slides_together() {
        let fits = |piece: &str| piece.len() <= 12;
        let stanzas = fit_stanzas("short\n\na rather long line here", |piece, _| fits(piece));
        assert_eq!(stanzas.len(), 2);
        assert_eq!(stanzas[0], ["short"]);
        assert!(stanzas[1].len() > 1);
        assert_eq!(
            fit_frames("short\n\na rather long line here", fits),
            stanzas.concat()
        );
    }

    #[test]
    fn splits_on_blank_lines() {
        let body = "Line 1\nLine 2\r\n\r\n   \nChorus\n\n";
        assert_eq!(text_frames(body), ["Line 1\nLine 2", "Chorus"]);
        assert!(text_frames("\n \n").is_empty());
        let body = "z\r\na\u{2028}b\rc\u{b}d\u{c}e\u{85}f\u{2029} \u{2029}g";
        assert_eq!(
            text_frames(body),
            ["z\na\nb\nc\nd\ne\nf", "g"],
            "any line end"
        );
    }

    /// Fits when no line is longer than `width` and there are at most
    /// `lines` lines: a stand-in for a renderer's measure.
    fn fits(width: usize, lines: usize) -> impl Fn(&str) -> bool {
        move |text: &str| {
            text.lines().count() <= lines && text.lines().all(|l| l.chars().count() <= width)
        }
    }

    #[test]
    fn text_that_fits_keeps_its_stanzas() {
        let body = "Line 1\nLine 2\n\nChorus";
        assert_eq!(fit_frames(body, fits(80, 10)), text_frames(body));
    }

    #[test]
    fn a_long_stanza_splits_at_lines_then_sentences_then_words() {
        let stanza = "one\ntwo\nthree\nfour\nfive";
        let counted = std::cell::Cell::new(0);
        let counting = |text: &str| {
            counted.set(counted.get() + 1);
            fits(80, 2)(text)
        };
        fit_frames(stanza, counting);
        // Doubling and halving per slide, then one check per evened slide.
        assert!(counted.get() <= 12, "measured {} times", counted.get());
        assert_eq!(
            fit_frames(stanza, fits(80, 2)),
            ["one\ntwo", "three", "four\nfive"]
        );

        let verse = "Porque de tal manera amó Dios al mundo. Que ha dado á su Hijo. Para que todo aquel crea.";
        assert_eq!(
            fit_frames(verse, fits(42, 1)),
            [
                "Porque de tal manera amó Dios al mundo.",
                "Que ha dado á su Hijo.",
                "Para que todo aquel crea."
            ]
        );
        assert_eq!(
            fit_frames("uno dos tres cuatro", fits(8, 1)),
            ["uno dos", "tres", "cuatro"]
        );
        assert_eq!(
            fit_frames("sí larguísima", fits(5, 1)),
            ["sí", "largu", "ísima"],
            "a word longer than a slide goes on, none of it lost"
        );
        let short = |text: &str| text.chars().count() <= 20;
        assert_eq!(
            fit_frames("Pan para todos hoy\nVino nuevo", short),
            ["Pan para todos hoy", "Vino nuevo"],
            "a list's lines stay whole"
        );
    }

    #[test]
    fn a_heading_or_closing_line_is_never_alone_beside_a_long_line() {
        let short = |text: &str| text.chars().count() <= 100;
        let cut = "Palabra viva. ".repeat(20);
        // Fits a slide by itself, with no room for another line.
        let full = "palabra ".repeat(12);
        for body in [
            format!("Romanos 8\n{cut}"),
            format!("{cut}\nAmén."),
            format!("Romanos 8\n{full}"),
            format!("{full}\nAmén."),
        ] {
            let slides = fit_frames(&body, short);
            let alone = |slide: &String| slide == "Romanos 8" || slide == "Amén.";
            assert!(!slides.iter().any(alone), "{slides:?}");
            let words = |text: &str| {
                text.split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            };
            assert_eq!(words(&slides.join(" ")), words(&body), "none lost");
        }
    }

    #[test]
    fn a_short_line_between_two_long_ones_stays_with_its_own() {
        let short = |text: &str| text.chars().count() <= 100;
        let text = ["Palabra viva."; 5].join(" ");
        let longer = format!("{text} Palabra viva.");
        for (first, second) in [
            // Headings: the second would fit at the first slide's foot.
            (format!("Romanos 8\n{text}"), format!("Salmo 23\n{longer}")),
            // Sources, told by the short line the text ends with.
            (format!("{text}\nRomanos 8"), format!("{text}\nSalmo 23")),
            (
                format!("Promesas de Dios\n{text}\nJuan 3:16"),
                format!("{longer}\nSalmo 119:105"),
            ),
            (
                format!("{text}\nJuan 3:16\nRVR 1960"),
                format!("{text}\nSalmo 23\nRVR 1960"),
            ),
            // Where it ends with a long one, told by their dash.
            (format!("Citas\n{text}\n— Romanos 8"), longer),
        ] {
            let body = format!("{first}\n{second}");
            assert_eq!(fit_frames(&body, short), [first, second]);
        }
    }

    #[test]
    fn slides_come_out_about_even() {
        let short = |text: &str| text.chars().count() <= 20;
        assert_eq!(
            fit_frames("aaaa bbbb cccc dddd eeee ffff", short),
            ["aaaa bbbb cccc", "dddd eeee ffff"],
            "not 4 + 2"
        );
        assert_eq!(
            fit_frames("gracia misericordia este jóvenes en iglesia con", short),
            ["gracia misericordia", "este jóvenes", "en iglesia con"],
            "the last two, where all three can't be"
        );
        assert_eq!(even_cuts(&["a", "b", "c"], 3), [0, 1, 2, 3]);
        assert_eq!(even_cuts(&["long piece", "a", "b"], 2), [0, 1, 3]);
    }

    #[test]
    fn sentences_keep_their_punctuation_and_skip_decimals() {
        assert_eq!(
            sentences("¡Gloria! ¿Quién? Él: sí; 3.14 no."),
            ["¡Gloria!", "¿Quién?", "Él:", "sí;", "3.14 no."]
        );
    }

    #[test]
    fn frames_read_from_the_wire_stay_within_their_count() {
        let frame_9_of = |count: &str| {
            let sent = format!(r#"{{"frame":9,"count":{count}}}"#);
            serde_json::from_str::<Frames>(&sent).unwrap().current()
        };
        assert_eq!(frame_9_of("3"), 2, "past the last is the last");
        assert_eq!(frame_9_of("null"), 9, "kept while the count isn't known");
    }
}
