//! What the next press of the clicker does (PgDn, Space, →), worked out
//! in one place: the press itself acts on it
//! ([`App::press_next`](crate::App::press_next)), and the dashboard's
//! words for it (the Next button, the call to action, the hint) say it.

use lantern_engine::{SceneId, StageState};

use crate::App;
use crate::dashboard::unit;

/// What the next press does, in the order the app decides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NextPress {
    /// A show taken up after a crash: what was on goes back on.
    PickUp,
    /// A show of a plan just started: its first step goes on.
    Begin,
    /// The projector is black: the press only lifts the black, onto what
    /// is behind it. Nothing moves on behind the black.
    Lift,
    /// The pages of what is on aren't counted yet, so whether there is a
    /// next one isn't known: the press waits, and is made once the stage
    /// has counted them or found it can't (#407).
    Counting(SceneId),
    /// Back to the slides of the deck a slide played or linked to: on to
    /// the next slide, or back to `slide` (from 1) when it was the last.
    BackToSlides { slide: usize, more: bool },
    /// The next slide, page or frame of what is on: what it is called,
    /// and its number, from 1.
    Frame { unit: &'static str, number: usize },
    /// Off the plan, with nothing more of the detour to show: back to
    /// exactly where the plan was left, at this step.
    BackToPlan(String),
    /// The plan's next step.
    Step(String),
    /// The plan is over: the press does nothing.
    End,
    /// A show with no plan, at the last slide of what is on: the press
    /// does nothing.
    Nothing,
}

impl NextPress {
    /// What the press does, as a button says it.
    pub(crate) fn words(&self) -> String {
        match self {
            NextPress::PickUp => "Pick up there".into(),
            NextPress::Begin => "Begin".into(),
            NextPress::Lift => "Lift the black".into(),
            NextPress::BackToSlides { more: true, .. } => "Next slide".into(),
            NextPress::BackToSlides { slide, .. } => format!("Back to slide {slide}"),
            NextPress::Frame { unit, .. } => format!("Next {unit}"),
            NextPress::BackToPlan(_) => "Back to the plan".into(),
            NextPress::Step(_) | NextPress::End => "Next step".into(),
            NextPress::Counting(_) | NextPress::Nothing => "Next".into(),
        }
    }

    /// Whether the press changes anything.
    pub(crate) fn moves(&self) -> bool {
        !matches!(self, NextPress::End | NextPress::Nothing)
    }
}

impl App {
    /// Whether the show of a plan is off it: something shown on the fly,
    /// with the place the plan was left kept to go back to.
    pub(crate) fn on_a_detour(&self) -> bool {
        self.plays_a_plan() && self.engine.0.return_point().is_some()
    }

    /// What the next press does now.
    pub(crate) fn next_press(&self) -> NextPress {
        let engine = &self.engine.0;
        if self.service.mode == crate::mode::Mode::Show && engine.waits_to_pick_up() {
            return NextPress::PickUp;
        }
        if let Some(left) = self.left.as_ref().filter(|_| self.left_for_program()) {
            return NextPress::BackToSlides {
                slide: left.frame + 1,
                more: left.more,
            };
        }
        if self.waiting_to_begin() {
            return NextPress::Begin;
        }
        if self.stage.blackout {
            return NextPress::Lift;
        }
        // As the engine has it, or as the dashboard last heard: either may
        // be a moment behind the other.
        let uncounted = |stage: &StageState| {
            let scene = stage.picture()?;
            (scene.uncounted() && crate::stage::counts_pages(&scene.resource)).then_some(scene.id)
        };
        if let Some(scene) = uncounted(&engine.stage()).or_else(|| uncounted(&self.stage)) {
            return NextPress::Counting(scene);
        }
        if let Some(scene) = self.stage.picture().filter(|scene| scene.has_next_frame()) {
            return NextPress::Frame {
                unit: unit(&scene.resource),
                number: scene.frame() + 2,
            };
        }
        if self.on_a_detour() {
            let label = engine
                .current_step()
                .map_or_else(String::new, |step| step.label.clone());
            return NextPress::BackToPlan(label);
        }
        if self.unplanned() {
            return NextPress::Nothing;
        }
        match engine.up_next() {
            Some(step) => NextPress::Step(step.label.clone()),
            None => NextPress::End,
        }
    }
}
