//! The audition: a sound heard while planning, apart from the stage.

use iced::Task;

use crate::media::audition::AuditionMsg;
use crate::mode::Mode;
use crate::{App, Message, log, stage};

impl App {
    pub(crate) fn handle_audition(&mut self, message: AuditionMsg) -> Task<Message> {
        match message {
            AuditionMsg::Toggle(path) => {
                // Whatever the audition plays is heard in the room: only
                // while planning, and never over a sound of the stage's.
                if self.service.mode != Mode::Plan {
                    self.refuse("listening is for planning: the room would hear it");
                    return Task::none();
                }
                if self.stage_sounds() {
                    self.refuse("the stage is playing a sound");
                    return Task::none();
                }
                if let Err(why) = self.audition.toggle(&path) {
                    log(format!("audition: {}: {why}", path.display()));
                    self.refuse("that can't be played");
                }
            }
        }
        Task::none()
    }

    /// Whether the stage plays a sound: on program, under it, or apart
    /// from it as a bed or a background track.
    pub(crate) fn stage_sounds(&self) -> bool {
        [
            &self.stage.program,
            &self.stage.under,
            &self.stage.bed,
            &self.stage.track,
        ]
        .into_iter()
        .flatten()
        .any(|scene| stage::has_sound(&scene.resource))
    }

    /// Stops the audition once it is no time for one: a service started,
    /// Live was entered, or the stage took a sound of its own. Checks on
    /// what plays, too, so it lets go once it has ended.
    pub(crate) fn sync_audition(&mut self) {
        if self.audition.playing().is_none() {
            return;
        }
        let why = match (self.service.mode, self.stage_sounds()) {
            (Mode::Run | Mode::Live, _) => Some("the mode is not planning"),
            (Mode::Plan, true) => Some("the stage plays a sound"),
            (Mode::Plan, false) => None,
        };
        if let Some(why) = why {
            self.audition.stop();
            log(format!("audition: stopped, {why}"));
        } else if let Some(failed) = self.audition.poll() {
            log(format!("audition: {failed}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::{Kind, Location, Resource, ResourceId, SourceId};

    use super::*;
    use crate::handlers::tests::app;
    use crate::mode::ModeMsg;

    fn hymn(home: &std::path::Path) -> Resource {
        let path = home.join("hymn.mp3");
        std::fs::write(&path, b"").unwrap();
        let source = SourceId::new("test").unwrap();
        Resource::new(
            ResourceId::new(&source, "hymn"),
            "Hymn",
            Kind::Audio,
            Location::File(path),
        )
    }

    #[test]
    fn the_audition_stops_when_a_service_starts_and_never_plays_in_one() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let hymn = hymn(home.path());
        let path = crate::media::audition::auditionable(&hymn).unwrap();
        app.engine.0.add_resource(None, &hymn);
        app.audition.pretend(&path);
        let _ = app.update(Message::Mode(ModeMsg::Start));
        assert_eq!(app.audition.playing(), Some(path.as_path()), "only armed");
        let _ = app.update(Message::Mode(ModeMsg::Start));
        if app.service.starting.is_some() {
            let _ = app.update(Message::Mode(ModeMsg::StartAnyway));
        }
        assert_eq!(app.service.mode, Mode::Run);
        assert_eq!(
            app.audition.playing(),
            None,
            "stopped as the service starts"
        );

        let _ = app.update(Message::Audition(AuditionMsg::Toggle(path)));
        assert_eq!(app.audition.playing(), None, "not in a run");
    }

    #[test]
    fn the_audition_stops_when_the_stage_takes_a_sound() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let hymn = hymn(home.path());
        let path = crate::media::audition::auditionable(&hymn).unwrap();
        app.audition.pretend(&path);
        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Live)));
        assert_eq!(app.audition.playing(), None, "Live is in front of people");

        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
        app.audition.pretend(&path);
        // The stage plays a sound of its own, however it got there.
        app.engine.0.show_now(std::sync::Arc::new(hymn));
        app.stage = app.engine.0.stage();
        app.sync_audition();
        assert_eq!(app.audition.playing(), None);
    }
}
