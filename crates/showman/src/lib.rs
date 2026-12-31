//! The stage: what the audience sees.
//!
//! lantern runs in two windows. The *dashboard* is for the operator and
//! can show anything. The *stage* window is what goes to the projector, and
//! it must only ever show what the operator decided to put there. This crate
//! models that second window, without drawing anything:
//!
//! - **Program** is what is on stage right now.
//! - **Preview** is what the operator has lined up. [`Showman::take`] moves
//!   it to program (like a video switcher), so a live search result can be
//!   checked before the audience sees it.
//! - **Blackout** hides the stage without forgetting what was on it.
//!
//! Each [`Scene`] has a [`SceneId`] and a [`Media`]: frames (stanzas of a
//! hymn, pages of a PDF, slides of a deck), a timeline (audio, video), or a
//! failure. Renderers send [`MediaReport`]s about one scene by its id.
//!
//! A [`Look`] says how the stage looks: its background, and how text is
//! set (font, colour, the size range text fits within).
//!
//! A scene can be laid out with a second thing ([`Layout`]): beside it,
//! or in a band across its foot.
//!
//! A scene can come up over a [`FadeTime`], and what is on can fade out
//! ([`FadeOut`]) before the plan goes on. The renderer does the fading.
//!
//! Windows don't poll. [`Showman::subscribe`] returns a [`StageFeed`], a
//! snapshot and the events after it. A window applies each event to its
//! copy with [`StageState::apply`], the same function the `Showman` uses.

mod fade;
mod fit;
mod layout;
mod look;
mod scene;
mod showman;

pub use fade::{FadeOut, FadeTime};
pub use fit::text_slides;
pub use layout::{Layout, TextLayout};
pub use look::{Look, LookChange, Rgb};
pub use scene::{
    Frames, Media, MediaReport, Playback, Scene, SceneId, Timed, fit_frames, fit_stanzas,
    frame_number, slide_labels, text_frames,
};
pub use showman::{Showman, StageEvent, StageFeed, StageState};
