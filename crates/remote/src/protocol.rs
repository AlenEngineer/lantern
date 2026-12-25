//! What passes between the app and the page: commands one way, snapshots
//! the other. Both are JSON, and the page's script reads these names.

use serde::{Deserialize, Serialize};

/// What a phone asks for. `{"do": "next"}`, `{"do": "go", "step": 7}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    /// The next slide, or the plan's next step.
    Next,
    /// The slide or step before.
    Prev,
    /// Plays or pauses what is on stage.
    PlayPause,
    /// Turns the blackout on or off.
    Blackout,
    /// Empties the stage.
    Clear,
    /// Goes back to the plan's step after something off it was shown.
    Resume,
    /// Goes to a step of the plan.
    Go {
        /// The step's id, as in [`Step::id`].
        step: u64,
    },
    /// Searches for something to show. The results come in the snapshot.
    Search {
        /// What was typed, bang and all: `juan 3 16`, `!yt himno 99`. Empty
        /// ends the search.
        text: String,
        /// Whether the search was asked for outright, not just typed: a
        /// source that is asked only on request (YouTube, images) waits
        /// for this.
        #[serde(default)]
        enter: bool,
    },
    /// Puts a search result on stage.
    Show {
        /// The result's id, as in [`Hit::id`].
        id: String,
    },
    /// Lines a search result up to show next, without showing it: the
    /// dashboard's preview, taken with its Take.
    LineUp {
        /// The result's id, as in [`Hit::id`].
        id: String,
    },
    /// Adds a search result to the plan, after the step it is at.
    Add {
        /// The result's id, as in [`Hit::id`].
        id: String,
    },
}

/// Everything the page shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Snapshot {
    /// The app's colours, so the page looks like it.
    pub colors: Colors,
    /// The mode the computer is in. The phone is a remote in Show; in
    /// Plan it only says the computer is planning.
    pub mode: Mode,
    /// In Show, whether a plan someone made plays: the phone then lists
    /// its steps.
    pub planned: bool,
    /// The open plan.
    pub plan: Option<Plan>,
    /// What is on stage.
    pub live: Option<Live>,
    /// What comes after it.
    pub next: Option<Upcoming>,
    /// Whether the stage is blacked out.
    pub blackout: bool,
    /// Whether what is on stage isn't the plan's step: there is a plan to
    /// go back to.
    pub off_plan: bool,
    /// The bangs a search can start with, each for one kind of thing.
    pub bangs: Vec<Bang>,
    /// The search a phone asked for, while there is one.
    pub search: Option<Found>,
}

/// The computer's mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The plan is being made.
    #[default]
    Plan,
    /// In front of people: a plan plays, or things are shown as they're
    /// found ([`Snapshot::planned`]).
    Show,
}

/// A bang: `!b` asks the Bibles alone.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Bang {
    /// Without its `!`.
    pub bang: String,
    /// What it searches, for its button.
    pub name: String,
}

/// A search and what it found so far.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Found {
    /// What was searched for, as the phone sent it.
    pub text: String,
    /// Whether sources are still answering.
    pub busy: bool,
    /// Whether the search waits to be asked for outright
    /// ([`Command::Search`] with `enter`).
    pub waiting: bool,
    /// The results, by where they are from.
    pub groups: Vec<Group>,
}

/// The results from one source.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Group {
    /// The source's name.
    pub name: String,
    /// Why it couldn't answer, if it couldn't.
    pub error: Option<String>,
    /// What it found.
    pub hits: Vec<Hit>,
}

/// One search result.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Hit {
    /// What [`Command::Show`], [`Command::LineUp`] and [`Command::Add`]
    /// take.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Where it's from and what it is: "Himnario · video".
    pub facts: String,
    /// The one warning that matters; shown instead of `facts`.
    pub warning: Option<String>,
}

/// The app's colours, as `#rrggbb`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Colors {
    /// Behind everything.
    pub ground: String,
    /// A card on the ground.
    pub card: String,
    /// Something raised on a card: a button, the row picked.
    pub raised: String,
    /// Text.
    pub text: String,
    /// Text that matters less.
    pub dim: String,
    /// The accent, and what is written on it.
    pub accent: String,
    /// See [`accent`](Colors::accent).
    pub on_accent: String,
    /// What is on stage now.
    pub live: String,
    /// What went wrong, and the blackout.
    pub danger: String,
}

/// The open plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Plan {
    /// Its name.
    pub name: String,
    /// Its steps, sections among them, in order.
    pub steps: Vec<Step>,
}

/// One row of the plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Step {
    /// What [`Command::Go`] takes.
    pub id: u64,
    /// Its name.
    pub label: String,
    /// What it is.
    pub kind: StepKind,
    /// Where the service is against it.
    pub place: Place,
    /// A few words at the row's end: its length, "live", "black".
    pub detail: String,
    /// Why it can't be shown, if it can't.
    pub problem: Option<String>,
}

/// What a step is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Shows something.
    #[default]
    Show,
    /// A heading for the steps under it.
    Section,
    /// A slot for showing things on the fly.
    Live,
    /// Empties the stage.
    Blank,
}

/// Where the service is against a step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Behind it.
    Done,
    /// At it.
    Current,
    /// Still to come.
    #[default]
    Ahead,
}

/// What is on stage.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Live {
    /// Which thing it is: the [`Hit::id`] of the result that is it.
    pub id: String,
    /// Its title.
    pub title: String,
    /// A line under it: where it is from, how far in.
    pub facts: String,
    /// For what has a timeline, whether it is playing; none otherwise.
    pub playing: Option<bool>,
    /// Its slides or pages, when it has several.
    pub slides: Option<Slides>,
    /// Why the stage can't show it, if it can't.
    pub failed: Option<String>,
}

/// Where the stage is in something with several slides.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Slides {
    /// The slide shown, counted from 1.
    pub at: usize,
    /// How many there are, once known.
    pub of: Option<usize>,
}

/// What comes next.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Upcoming {
    /// Its title.
    pub title: String,
    /// How long it takes, when that's known.
    pub detail: String,
}
