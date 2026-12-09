//! The selected step and the preview: one rule for what the preview
//! shows as the selection moves, however it moved.

use std::sync::Arc;

use lantern_engine::{Action, Resource, StepId};

use crate::App;
use crate::mode::Mode;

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

    /// What the selected step lines up: the resource it shows, if any.
    pub(crate) fn cued_resource(&self) -> Option<Resource> {
        match self.cued()?.action {
            Action::Show { resource } => Some(resource),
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
    pub(crate) fn sync_preview(&mut self, was: Option<StepId>, was_cued: Option<Resource>) {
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
        let held = was_cued.is_some_and(|cued| cued.shows_same(&preview.resource));
        let shown = &preview.resource.id;
        let picked = self
            .searching
            .search
            .picked()
            .is_some_and(|r| &r.id == shown)
            || self.shelf.pick.as_ref() == Some(shown);
        if held && !picked {
            self.engine.0.clear_preview();
        }
    }
}
