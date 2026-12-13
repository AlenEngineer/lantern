//! The selected step and the preview: one rule for what the preview
//! shows as the selection moves, however it moved.

use std::sync::Arc;

use lantern_engine::{Action, StepId};

use crate::mode::Mode;
use crate::{App, Shows};

impl App {
    /// Lines up the selected step on the preview: what it shows, or
    /// nothing for a step that shows nothing. A search or library pick
    /// it takes the preview from is let go of.
    pub(crate) fn line_up_selected(&mut self) {
        self.shelf.pick = None;
        self.searching.search.unpick();
        match self.cued().map(|step| step.action) {
            Some(Action::Show { resource }) => {
                // A text whose words changed keeps its id: what the
                // preview has must be the words it has now.
                let preview = self.engine.0.stage().preview;
                if preview.is_none_or(|scene| !scene.resource.shows_same(&resource)) {
                    self.engine.0.preview(Arc::new(resource));
                }
            }
            _ => self.engine.0.clear_preview(),
        }
    }

    /// The plan went on to another step, however it went: a press, the
    /// phone, a fade that ended. A step clicked to look at stays in the
    /// preview, so what the operator went to see is still there, until
    /// it is the step that went on. A selection the preview doesn't show
    /// (one left by an edit, or by a show picked up) lets go, so the row
    /// on stage is the only one lit. `sync_preview` then takes down what
    /// the selection had lined up.
    pub(crate) fn went_on(&mut self) {
        let now = self.engine.0.current_step().map(|step| step.id);
        if !self.looked_at() || self.cued().map(|step| step.id) == now {
            self.selected = None;
        }
    }

    /// Whether the preview shows the selected step, as a click on its row
    /// leaves it: what it shows lined up there, or, for a step that shows
    /// nothing, the step itself with nothing lined up.
    fn looked_at(&self) -> bool {
        match (self.cued_resource(), self.engine.0.stage().preview) {
            (Some(cued), Some(scene)) => cued.0.shows_same(&scene.resource),
            (None, None) => self.cued().is_some(),
            _ => false,
        }
    }

    /// What the selected step lines up: the resource it shows, if any.
    pub(crate) fn cued_resource(&self) -> Option<Shows> {
        match self.cued()?.action {
            Action::Show { resource } => Some(Shows(resource)),
            _ => None,
        }
    }

    /// Keeps the preview with the selection however it moved: a click, a
    /// step added, removed, undone, a name being typed, another plan
    /// opened, the selected step's content replaced. What the old
    /// selection lined up goes with it, unless a search or library pick
    /// of that same thing holds the preview now; while planning, the new
    /// one is lined up. (A click lines its step up itself, in any mode.)
    /// `was` and `was_cued` are the selection and what it lined up before
    /// the update.
    pub(crate) fn sync_preview(&mut self, was: Option<StepId>, was_cued: Option<Shows>) {
        if self.selected == was && self.cued_resource() == was_cued {
            return;
        }
        if self.selected.is_some() && self.service.mode == Mode::Plan {
            self.line_up_selected();
            return;
        }
        let Some(preview) = self.engine.0.stage().preview else {
            return;
        };
        let held = was_cued.is_some_and(|cued| cued.0.shows_same(&preview.resource));
        let picked = self
            .searching
            .search
            .picked()
            .is_some_and(|r| r.shows_same(&preview.resource))
            || self.shelf.pick.as_ref() == Some(&preview.resource.id);
        if held && !picked {
            self.engine.0.clear_preview();
        }
    }
}
