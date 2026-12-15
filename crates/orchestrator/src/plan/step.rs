use std::fmt;
use std::time::Duration;

use lantern_resource::{Query, Resource};
use lantern_showman::{FadeTime, Layout, LookChange};
use serde::{Deserialize, Serialize};

/// Identifies a step within its plan. Stays the same when steps are reordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StepId(pub(crate) u64);

impl StepId {
    /// The id that is saved as the number `n`: the other way from
    /// [`get`](Self::get).
    pub const fn from_raw(n: u64) -> Self {
        StepId(n)
    }

    /// The id as a number, as it is saved: for a page or a script that
    /// names a step by it.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for StepId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// What a step does when the session reaches it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Put this resource on stage.
    Show {
        /// What to show.
        resource: Resource,
    },
    /// A slot for searching and showing things on the fly. The stage is left
    /// as it is when the slot starts.
    Live {
        /// Optional preset search, e.g. "videos only".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<Query>,
        /// What was shown during this slot, filled in while the session runs.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        shown: Vec<Resource>,
    },
    /// Clear the stage (prayer, sermon without slides...).
    Blank,
    /// A reminder for the operator only. Leaves the stage as it is.
    Note,
    /// Starts a section: the steps after it, up to the next section, are
    /// one part of the service, such as the music or the sermon. Stepping
    /// through the plan passes over it.
    Section {
        /// How long the section should take.
        #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
        budget: Option<Duration>,
        /// Every step in it goes on by itself when done, as if each had
        /// [`Step::goes_on`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        auto_advance: bool,
        /// Whether the walk goes round its steps again past its last one.
        #[serde(default, skip_serializing_if = "SectionLoop::is_once")]
        loop_mode: SectionLoop,
        /// Its steps are walked in a new order each round. Only while it
        /// goes on by itself or loops: a section stepped through by hand
        /// keeps its order.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shuffle: bool,
    },
}

impl Action {
    /// A section lasting `budget`, walked once in its order, by hand.
    pub fn section(budget: Option<Duration>) -> Action {
        Action::Section {
            budget,
            auto_advance: false,
            loop_mode: SectionLoop::Once,
            shuffle: false,
        }
    }
}

/// How many times the walk goes through a section's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionLoop {
    /// Once, then on to what follows.
    #[default]
    Once,
    /// This many times in all, then on. Under 2 is once.
    Count(u32),
    /// Round and round until the operator leaves it.
    Forever,
}

impl SectionLoop {
    /// How many rounds the walk makes: `None` for no end.
    pub fn rounds(self) -> Option<u32> {
        match self {
            SectionLoop::Once => Some(1),
            SectionLoop::Count(n) => Some(n.max(1)),
            SectionLoop::Forever => None,
        }
    }

    fn is_once(&self) -> bool {
        *self == SectionLoop::Once
    }
}

/// A sound that plays with a step, over what the step shows: music under
/// a passage, or under the last slides of a deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSound {
    /// The sound.
    pub resource: Resource,
    /// The slide it starts at, counted from 0: it plays from there on, and
    /// stops when the step goes back before it.
    #[serde(default, skip_serializing_if = "is_first")]
    pub from: usize,
    /// It keeps going under the steps after this one, up to this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<StepId>,
    /// What it does under a step, while it keeps going, that has a sound
    /// of its own.
    #[serde(default, skip_serializing_if = "Meets::is_fade")]
    pub meets: Meets,
}

impl StepSound {
    /// `resource`, from the first slide, for its step alone.
    pub fn new(resource: Resource) -> StepSound {
        StepSound {
            resource,
            from: 0,
            until: None,
            meets: Meets::Fade,
        }
    }

    /// A background track: it keeps going under the steps after its own,
    /// lowered under any with a sound of its own, apart from what they
    /// play.
    pub fn is_background(&self) -> bool {
        self.until.is_some() && self.meets == Meets::Under
    }
}

/// What a sound that keeps going under the steps after its own does under
/// one that has a sound of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Meets {
    /// It fades out as that step comes on.
    #[default]
    Fade,
    /// It stops there at once.
    Cut,
    /// It goes on under that step's sound, lowered.
    Under,
}

impl Meets {
    fn is_fade(&self) -> bool {
        *self == Meets::Fade
    }
}

/// Where what a step shows comes from, when it is not what the step is.
/// The step's own sound, when it has one, plays apart from it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(
    clippy::large_enum_variant,
    reason = "a step holds the resource it shows whole already; one more is no worse, and a box would change every place that names it"
)]
pub enum Picture {
    /// What the step is: as ever.
    #[default]
    Own,
    /// Another picture in its place.
    File(Resource),
    /// What was on stage stays.
    Keep,
    /// Nothing is seen.
    Black,
}

impl Picture {
    /// The step's own, as ever.
    pub fn is_own(&self) -> bool {
        *self == Picture::Own
    }
}

fn is_first(slide: &usize) -> bool {
    *slide == 0
}

/// How what a step shows comes up as it goes on stage, and goes off as
/// the plan goes on from it: at once, or fading. A sound fades how loud
/// it is; a picture, a video or slides fade to the stage with nothing
/// on. Only a step that shows something fades.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedFade", into = "SavedFade")]
pub struct Fade {
    /// It comes up from nothing over this long.
    pub fade_in: Option<FadeTime>,
    /// Going on from it while it is still on, it fades out over this
    /// long first, and the plan goes on once it has.
    pub fade_out: Option<FadeTime>,
}

impl Fade {
    /// In and out at once: nothing to keep.
    pub fn is_none(&self) -> bool {
        *self == Fade::default()
    }
}

/// A [`Fade`] as saved: whole seconds, with none left out. Any number of
/// them loads: none is no fade, and past the longest is the longest.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedFade {
    #[serde(rename = "in", skip_serializing_if = "is_no_time")]
    fade_in: u64,
    #[serde(rename = "out", skip_serializing_if = "is_no_time")]
    fade_out: u64,
}

fn is_no_time(seconds: &u64) -> bool {
    *seconds == 0
}

impl From<SavedFade> for Fade {
    fn from(saved: SavedFade) -> Self {
        Fade {
            fade_in: FadeTime::from_secs(saved.fade_in),
            fade_out: FadeTime::from_secs(saved.fade_out),
        }
    }
}

impl From<Fade> for SavedFade {
    fn from(fade: Fade) -> Self {
        SavedFade {
            fade_in: fade.fade_in.map_or(0, FadeTime::secs),
            fade_out: fade.fade_out.map_or(0, FadeTime::secs),
        }
    }
}

/// One entry of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Stable id.
    pub id: StepId,
    /// What the operator sees in the rundown.
    pub label: String,
    /// What happens when the step is reached.
    pub action: Action,
    /// How long the operator says the step takes, over any guess.
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Duration>,
    /// Notes for the operator, shown beside the step.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// When it is done (its time up, its video or sound ended), the plan
    /// goes on to the next step by itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goes_on: bool,
    /// A sound that plays with the step. Only a step that shows something
    /// still (slides, a passage, a picture, pages) plays one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<StepSound>,
    /// Where what it shows comes from, when not from what it is.
    #[serde(default, skip_serializing_if = "Picture::is_own")]
    pub picture: Picture,
    /// How what it shows is laid out with a second thing.
    #[serde(default, skip_serializing_if = "Layout::is_one")]
    pub layout: Layout,
    /// Its own sound is not heard.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// How what it shows comes up and goes off: see [`Fade`].
    #[serde(default, skip_serializing_if = "Fade::is_none")]
    pub fade: Fade,
    /// How what it plays apart from its picture (its own sound under
    /// another picture, or a sound set in place of its own) comes up and
    /// goes, when not with the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_fade: Option<Fade>,
    /// What this step changes of the look it is given, or for a section
    /// what it changes for everything in it. See
    /// [`Plan::look_at`](super::Plan::look_at).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<LookChange>,
}

impl Step {
    /// A step labeled `label` doing `action`, with nothing else set, to
    /// hand to a plan: the plan gives it an id of its own when it is put
    /// in ([`PlanCommand`](super::PlanCommand)), so its id here is none
    /// in particular.
    pub fn new(label: impl Into<String>, action: Action) -> Step {
        Step {
            id: StepId(0),
            label: label.into(),
            action,
            estimate: None,
            notes: String::new(),
            goes_on: false,
            sound: None,
            picture: Picture::Own,
            silent: false,
            fade: Fade::default(),
            sound_fade: None,
            layout: Layout::One,
            look: None,
        }
    }

    /// Whether this step starts a section rather than doing something.
    pub fn is_section(&self) -> bool {
        matches!(self.action, Action::Section { .. })
    }

    /// Whether `seen` is what this step puts on stage: its own, the
    /// picture set in its place, any picture kept from before, never one
    /// when it shows nothing. Its own as it is now: a text whose words
    /// were changed since it went on is not ([`Resource::shows_same`]).
    pub fn shows(&self, seen: &Resource) -> bool {
        let Action::Show { resource } = &self.action else {
            return false;
        };
        match &self.picture {
            Picture::Own => resource.shows_same(seen),
            Picture::File(file) => file.shows_same(seen),
            Picture::Keep => true,
            Picture::Black => false,
        }
    }
}

/// Lengths as whole seconds in JSON, which people can read and edit.
pub(super) mod seconds {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(duration) => s.serialize_some(&duration.as_secs()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
        Ok(Option::<u64>::deserialize(d)?.map(Duration::from_secs))
    }
}
