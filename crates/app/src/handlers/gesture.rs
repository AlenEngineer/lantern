//! Who holds the pointer. A press on the dashboard is one of a few
//! things: a pane's seam being pulled, something carried (from the
//! library, from the search, or rows of the plan), a section's head, a
//! sound's line, a section's foot, a pull on the rail, or a row a run
//! won't let move. Each keeps what it
//! needs where it always did; this says which of them the pointer is
//! held by, in the order [`App::handle_pointer`] tries them, and how far
//! it has got.
//!
//! A press that can still be a click is [`Phase::Armed`]: nothing on the
//! screen should change for it yet, least of all the button under the
//! pointer. Once it has moved past its slop, or was a pull from the first,
//! it is [`Phase::Active`], and what the rows offer under the pointer
//! steps aside ([`App::is_gesture_active`]): they are where it might land,
//! not something to press.

use lantern_engine::{Plan, Step};

use crate::App;
use crate::plan::drag::{self, Carry, DropTarget, Frames};
use crate::plan::files;
use crate::plan::track::Key;

/// What holds the pointer down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PointerGesture {
    /// The seam between two panes.
    Seam,
    /// Something carried: a file, a folder or a step of the library, a
    /// result of the search, or rows of the plan, a section by its
    /// header.
    Carry,
    /// A section's head, to start it somewhere else.
    Head,
    /// The end of a sound's line.
    SoundEnd,
    /// A section's foot, to end it somewhere else.
    Foot,
    /// A dot or a line of the rail.
    Pull,
    /// A row the running plan won't let move.
    Balk,
}

/// How far a press has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Phase {
    /// Held where it went down: let go now, it was a click.
    Armed,
    /// Pulled: it is being carried, and letting go puts it somewhere.
    Active,
}

impl Phase {
    /// What a press that can be a click is, `moving` or not yet.
    fn of(moving: bool) -> Phase {
        match moving {
            true => Phase::Active,
            false => Phase::Armed,
        }
    }
}

impl App {
    /// Everything the pointer is held by, first the one a release or a
    /// move goes to.
    fn gestures(&self) -> impl Iterator<Item = (PointerGesture, Phase)> {
        use PointerGesture as G;
        [
            self.windows.resizing.map(|_| (G::Seam, Phase::Active)),
            self.carry
                .as_ref()
                .map(|carry| (G::Carry, Phase::of(carry.moving))),
            self.plan_edit
                .head
                .as_ref()
                .map(|_| (G::Head, Phase::Active)),
            self.plan_edit
                .sound_end
                .map(|_| (G::SoundEnd, Phase::Active)),
            self.plan_edit.foot.map(|_| (G::Foot, Phase::Active)),
            self.rail
                .pull
                .as_ref()
                .map(|pull| (G::Pull, Phase::of(pull.moving))),
            self.balk.map(|(_, pulled)| (G::Balk, Phase::of(pulled))),
        ]
        .into_iter()
        .flatten()
    }

    /// What holds the pointer, and how far it has got: `None` with the
    /// button up. While there is one the pointer is followed as it moves.
    pub(crate) fn gesture(&self) -> Option<(PointerGesture, Phase)> {
        self.gestures().next()
    }

    /// Whether something is being pulled or carried: past a click. Then
    /// the rows under the pointer offer nothing to press.
    pub(crate) fn is_gesture_active(&self) -> bool {
        self.gestures().any(|(_, phase)| phase == Phase::Active)
    }

    /// Cancels whichever pointer gesture is currently active (if any),
    /// restoring pre-drag state where applicable. Returns `true` if a gesture
    /// was cancelled.
    pub(crate) fn cancel_active_gesture(&mut self) -> bool {
        let Some((gesture, _)) = self.gesture() else {
            return false;
        };
        match gesture {
            PointerGesture::Seam => {
                self.windows.resizing = None;
            }
            PointerGesture::Carry => {
                let _ = self.held_let_go();
                self.carry = None;
                self.motion.nothing_held();
            }
            PointerGesture::Head => {
                if let Some((_, was, _)) = self.plan_edit.head.take() {
                    // Put back as it was: with the pull, nothing to undo.
                    let edit = lantern_engine::Edit::new("Move section start")
                        .merging(lantern_engine::Merge::Gesture);
                    self.engine.0.edit_plan_as(edit, |plan| *plan = was);
                    self.engine.0.seal_edit();
                }
            }
            PointerGesture::SoundEnd => {
                self.plan_edit.sound_end = None;
            }
            PointerGesture::Foot => {
                self.plan_edit.foot = None;
            }
            PointerGesture::Pull => {
                self.rail.pull = None;
            }
            PointerGesture::Balk => {
                self.balk = None;
            }
        }
        true
    }

    /// Where `carry`, let go at `cursor`, a place in the dashboard
    /// window, would land in `plan`: read off the plan's list as it was
    /// last laid out, with what is carried aimed somewhere already or not.
    /// Nowhere while the pane shows something else, or on the search's
    /// panel where it lies over the list.
    pub(crate) fn drop_target(
        &self,
        cursor: iced::Point,
        plan: &Plan,
        carry: &Carry,
    ) -> Option<DropTarget> {
        if !matches!(
            self.plan_files.plans.mode,
            files::Mode::Steps | files::Mode::Renaming(_)
        ) {
            return None;
        }
        let rows = self.plan_rows.borrow();
        let covered = self
            .searching
            .open
            .then(|| self.rail.places.borrow().get(&Key::SearchPanel).copied())
            .flatten();
        let frames = Frames::read(&self.rail.places, &rows, self.plan_scrolled)?
            .aimed_at(carry.target())
            .covered_by(covered);
        let rest = carry.rest(plan);
        let onto = |id| {
            plan.get(id)
                .is_some_and(|step: &Step| drag::onto(&carry.payload, step))
        };
        drag::aim(cursor, &frames, &rest, &onto)
    }

    /// Whether the plan's list has been laid out where the pointer is
    /// told: until then, what is carried is aimed by the row under it.
    pub(crate) fn plan_laid_out(&self) -> bool {
        self.rail.places.borrow().contains_key(&Key::PlanView)
    }

    /// In a run, where the service is in `plan`: only what is after it
    /// can change.
    pub(crate) fn reached(&self, plan: &Plan) -> Option<usize> {
        (self.service.mode == crate::mode::Mode::Run)
            .then(|| self.engine.0.current_step())
            .flatten()
            .and_then(|step| plan.position(step.id))
    }
}
