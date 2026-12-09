//! The selected step and the preview: one rule for what the preview
//! shows as the selection moves, however it moved.

use std::sync::Arc;

use lantern_engine::{Action, ResourceId, StepId};

use crate::App;
use crate::mode::Mode;

impl App {
    /// Lines up the selected step on the preview: what it shows, or
    /// nothing for a step that shows nothing.
    pub(crate) fn line_up_selected(&mut self) {
        match self.cued().map(|step| step.action) {
            Some(Action::Show { resource }) => {
                let preview = self.engine.0.stage().preview;
                if preview.is_none_or(|scene| scene.resource.id != resource.id) {
                    self.searching.search.unpick();
                    self.engine.0.preview(Arc::new(resource));
                }
            }
            _ => self.engine.0.clear_preview(),
        }
    }

    /// What the selected step lines up: the resource it shows, if any.
    pub(crate) fn cued_resource(&self) -> Option<ResourceId> {
        match self.cued()?.action {
            Action::Show { resource } => Some(resource.id),
            _ => None,
        }
    }

    /// Keeps the preview with the selection however the selection moved:
    /// a click, a step added, removed, undone, a name being typed. What
    /// the old selection lined up goes with it, unless a search or
    /// library pick holds the preview now; while planning, the new one is
    /// lined up. (A click lines its step up itself, in any mode.) `was`
    /// and `was_cued` are the selection and what it lined up before the
    /// update.
    pub(crate) fn sync_preview(&mut self, was: Option<StepId>, was_cued: Option<ResourceId>) {
        if self.selected == was {
            return;
        }
        if self.selected.is_some() && self.service.mode == Mode::Plan {
            self.line_up_selected();
            return;
        }
        let held = self
            .engine
            .0
            .stage()
            .preview
            .is_some_and(|scene| Some(&scene.resource.id) == was_cued.as_ref());
        let picked = self.searching.search.picked().is_some() || self.shelf.pick.is_some();
        if held && !picked {
            self.engine.0.clear_preview();
        }
    }
}
