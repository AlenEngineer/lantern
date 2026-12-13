//! The mode switch, the show's start and end, the rehearsal, and the
//! moves through what is on stage.

use std::sync::Arc;
use std::time::Duration;

use iced::Task;

use crate::media::deck;
use crate::mode::{ModeMsg, ShowMsg};
use crate::{App, Left, Message, log, stage};

impl App {
    pub(crate) fn handle_mode(&mut self, message: ModeMsg) -> Task<Message> {
        match message {
            ModeMsg::Set(to) => return self.set_mode(to),
            ModeMsg::Start => return self.ask_to_start(),
            ModeMsg::StartAnyway => return self.start_service(),
            ModeMsg::End => return self.end_service(crate::mode::Mode::Show),
            ModeMsg::Keep(id, keep) => return self.keep_changes(id, keep),
            ModeMsg::NotYet => self.service.starting = None,
            ModeMsg::SaveSession => return self.save_session(),
            ModeMsg::BackToNow => return self.back_to_now(),
            ModeMsg::Rehearse(of) => return self.rehearse(of),
            ModeMsg::RehearseNext => return self.rehearse_next(),
            ModeMsg::RehearsePause => self.rehearse_pause(),
            ModeMsg::RehearseSpeed => self.rehearse_speed(),
            ModeMsg::RehearseTick => return self.rehearse_tick(),
        }
        Task::none()
    }

    pub(crate) fn handle_show(&mut self, message: ShowMsg) -> Task<Message> {
        match message {
            // As the press back to the plan does: what is looked at or
            // lined up stays (`keep_look`).
            ShowMsg::Resume => {
                self.engine.0.back_to_plan();
                return Task::batch([self.preload(), self.arrive()]);
            }
            ShowMsg::Attachment(n) => {
                let Some(scene) = self.stage.program.clone() else {
                    return Task::none();
                };
                let Some(resource) = self
                    .attached
                    .as_ref()
                    .and_then(|(_, slides)| slides.get(scene.frame())?.get(n).cloned())
                else {
                    return Task::none();
                };
                // A video inside the deck came out when the deck loaded.
                // If it didn't, it does now, or the stage says why not.
                if let (Some(entry), lantern_engine::Location::File(deck)) =
                    (resource.meta.get(deck::ENTRY), &scene.resource.location)
                    && let Err(err) = deck::take_out(deck, entry, &stage::cache_dir().join("decks"))
                {
                    log(format!("deck: {err}"));
                }
                self.left = Some(Left {
                    deck: Arc::clone(&scene.resource),
                    frame: scene.frame(),
                    shown: resource.id.clone(),
                    more: scene.has_next_frame(),
                });
                self.engine.0.show_now(resource);
                self.searching.stepping = true;
            }
            ShowMsg::BackToSlides { next } => {
                if let Some(left) = self.left.take() {
                    self.engine
                        .0
                        .show_now_at(left.deck, left.frame + usize::from(next));
                    self.searching.stepping = true;
                }
            }
            ShowMsg::GotoFrame(frame) => {
                self.engine.0.goto_frame(frame);
                self.searching.stepping = true;
            }
            ShowMsg::Scrub(seconds) => self.scrub = Some(seconds),
            ShowMsg::Scrubbed => {
                if let Some(seconds) = self.scrub.take() {
                    self.engine.0.seek(Duration::from_secs_f64(seconds));
                }
            }
        }
        Task::none()
    }
}
