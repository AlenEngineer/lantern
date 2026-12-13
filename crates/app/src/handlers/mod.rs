//! What each message does to the app, one file per domain. [`App::handle`]
//! sends each message to its domain's handler. Within a handler the arms
//! keep the order `App::handle` had: an arm's guard decides only against
//! the arms of its own variant above it.

pub(crate) mod audition;
pub(crate) mod feed;
pub(crate) mod gesture;
pub(crate) mod mode;
pub(crate) mod ops;
pub(crate) mod plan_edit;
pub(crate) mod plan_files;
pub(crate) mod pointer;
pub(crate) mod popover;
pub(crate) mod preload;
pub(crate) mod rail;
pub(crate) mod remote_feed;
pub(crate) mod script_driver;
pub(crate) mod search;
pub(crate) mod selection;
pub(crate) mod settings;
pub(crate) mod shelf;
pub(crate) mod side_panel;
pub(crate) mod windows;

#[cfg(test)]
mod desktop_tests;
#[cfg(test)]
mod show_tests;
#[cfg(test)]
pub(crate) mod tests;

use iced::Task;

pub(crate) use feed::FeedMsg;
pub(crate) use plan_edit::PlanEditMsg;
pub(crate) use pointer::PointerMsg;
pub(crate) use remote_feed::RemoteMsg;
pub(crate) use side_panel::SidePanelMsg;

use crate::media::programs;
use crate::{App, Message, log};

impl App {
    /// Does what `message` asks, once the mode has let it through.
    pub(crate) fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PlanEdit(edit) => self.handle_plan_edit(edit),
            Message::SidePanel(panel) => self.handle_side_panel(panel),
            Message::Pointer(pointer) => self.handle_pointer(pointer),
            Message::Feed(feed) => self.handle_feed(feed),
            Message::Remote(remote) => self.handle_remote(remote),
            Message::Rail(act) => self.handle_rail(act),
            Message::Popover(popover) => self.handle_popover(popover),
            Message::Shelf(shelf) => self.handle_shelf(shelf),
            Message::Mode(mode) => self.handle_mode(mode),
            Message::Audition(audition) => self.handle_audition(audition),
            Message::Show(show) => self.handle_show(show),
            Message::Search(search) => self.handle_search(search),
            Message::Window(window) => self.handle_window(window),
            Message::PlanFiles(files) => self.handle_plan_files(files),
            Message::Script(ui) => self.handle_script(ui),
            Message::Key { op, only_if_empty } => self.key(op, only_if_empty),
            Message::Settings(edit) => self.settings_edit(edit),
            Message::KeyChecked(key, found) => {
                self.key_checked(&key, found);
                Task::none()
            }
            Message::KeyRecorded(pressed) => {
                self.key_recorded(pressed);
                Task::none()
            }
            Message::SaveSettings => {
                self.save_settings();
                Task::none()
            }
            Message::CheckPalette => {
                self.check_palette();
                Task::none()
            }
            Message::OpenLink(url) => {
                if let Err(err) = programs::open_url(&url) {
                    log(format!("browser: {err}"));
                }
                Task::none()
            }
            Message::Acted => self.preload(),
            Message::ScriptDone => {
                log("script finished, exiting");
                self.leave()
            }
            Message::PlaceOf(aim, reply) => {
                let _ = reply.send(self.place_of(aim));
                Task::none()
            }
            Message::PreviewFrame(frame) => {
                if let Some(scene) = &self.stage.preview {
                    self.engine.0.preview_at(scene.resource.clone(), frame);
                }
                self.preload()
            }
            Message::PlanScrolled(down) => {
                self.plan_scrolled = down;
                Task::none()
            }
            Message::Mods(mods) => {
                // Ctrl and Alt change what letting go of steps would do.
                let changed = self.mods != mods;
                self.mods = mods;
                if changed {
                    self.aim();
                }
                Task::none()
            }
        }
    }
}
