use std::fmt;
use std::time::Duration;

use lantern_resource::{Query, Resource, ResourceId};
use lantern_showman::{FadeTime, Layout, LookChange};
use serde::{Deserialize, Serialize};

use super::Flow;
#[cfg(doc)]
use super::{COLORS, DEEPEST, Plan, Span};
use crate::timing::TimeOfDay;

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
    /// Starts a section: the steps after it, up to the next section or
    /// to its own end, are one part of the service, such as the music or
    /// the sermon. Stepping through the plan passes over it. A section is
    /// a name over some steps, with a time and what its steps do unless
    /// they say: how the plan moves is not its to say, but a [`Span`]'s.
    Section {
        /// How long the section should take.
        #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
        budget: Option<Duration>,
        /// How far in it sits: 0 is a part of the plan, 1 a part of the
        /// section before it that sits less far in, and so on to
        /// [`DEEPEST`]. A section holds what follows it, up to the next
        /// section no further in than itself, or to its `last`.
        #[serde(default, skip_serializing_if = "is_zero")]
        depth: u8,
        /// The last row it holds, when it ends before the next section
        /// no further in than itself: what follows is back in whatever
        /// holds it. Its own heading for a section that holds nothing.
        /// Without one it runs to that next section, or until what holds
        /// it ends. See [`Plan::reach_section`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last: Option<StepId>,
        /// The time of day it should be over by, such as 11:45.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        done_by: Option<TimeOfDay>,
        /// Which of the [`COLORS`] it is told apart by. Without one it
        /// takes one by where it is: see [`Plan::section_colors`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<u8>,
    },
}

fn is_zero(depth: &u8) -> bool {
    *depth == 0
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
// A picture is a resource, kept inline: boxing it would change the
// public enum every caller matches on, for no measured gain.
#[allow(clippy::large_enum_variant)]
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
    /// How many times the step comes, by itself. A section's heading
    /// has none: what a section holds comes again, or in a drawn order,
    /// by a [`Span`] attached to it. Set either with [`Plan::set_flow`].
    #[serde(default, skip_serializing_if = "Flow::is_usual")]
    pub flow: Flow,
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
    /// what it changes for everything in it. See [`Plan::look_at`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<LookChange>,
    /// It was put here to fill a section, not picked by hand. An app
    /// that keeps what the operator usually uses leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filled: bool,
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
            flow: Flow::default(),
            sound: None,
            picture: Picture::Own,
            silent: false,
            fade: Fade::default(),
            sound_fade: None,
            layout: Layout::One,
            look: None,
            filled: false,
        }
    }

    /// Whether this step starts a section rather than doing something.
    pub fn is_section(&self) -> bool {
        matches!(self.action, Action::Section { .. })
    }

    /// Whether the resource `id` is what this step puts on stage: its
    /// own, the picture set in its place, any picture kept from before,
    /// never one when it shows nothing.
    pub fn shows(&self, id: &ResourceId) -> bool {
        let Action::Show { resource } = &self.action else {
            return false;
        };
        match &self.picture {
            Picture::Own => resource.id == *id,
            Picture::File(file) => file.id == *id,
            Picture::Keep => true,
            Picture::Black => false,
        }
    }

    /// How far in this section sits; `None` for a step that isn't one.
    pub fn depth(&self) -> Option<u8> {
        match self.action {
            Action::Section { depth, .. } => Some(depth),
            _ => None,
        }
    }

    /// The last row this section was given to hold, for one that ends
    /// before the next section; `None` for a step that isn't one.
    pub fn last(&self) -> Option<StepId> {
        match self.action {
            Action::Section { last, .. } => last,
            _ => None,
        }
    }

    /// The time of day this section should be over by; `None` for a step
    /// that isn't one.
    pub fn done_by(&self) -> Option<TimeOfDay> {
        match self.action {
            Action::Section { done_by, .. } => done_by,
            _ => None,
        }
    }

    /// The colour this section was given; `None` for one that takes one
    /// by where it is, and for a step.
    pub fn color(&self) -> Option<u8> {
        match self.action {
            Action::Section { color, .. } => color,
            _ => None,
        }
    }

    /// Gives this section its last row, or none; nothing for a step.
    pub(super) fn set_last(&mut self, to: Option<StepId>) {
        if let Action::Section { last, .. } = &mut self.action {
            *last = to;
        }
    }

    /// Sets how far in this section sits; nothing for a step.
    pub(super) fn set_depth(&mut self, to: u8) {
        if let Action::Section { depth, .. } = &mut self.action {
            *depth = to;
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
