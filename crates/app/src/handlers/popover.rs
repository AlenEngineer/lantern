//! What is done in the popover: a step's sound picked, a text slide
//! written. See [`crate::popover`].

use std::sync::Arc;

use iced::Task;
use iced::widget::{operation, text_editor};
use lantern_engine::{Action, PlanCommand, Resource, Source, StepId};

use crate::dashboard::SEARCH_BOX;
use crate::handlers::PlanEditMsg;
use crate::keys::Op;
use crate::plan::edit::takes_sound;
use crate::popover::{
    Popover, PopoverMsg, SOUND_FIELD, SoundPicker, TEXT_FIELD, TextDraft, TextGoes, sound_hits,
    written_text,
};
use crate::{App, Message, library, mode};

impl App {
    pub(crate) fn handle_popover(&mut self, message: PopoverMsg) -> Task<Message> {
        match message {
            PopoverMsg::OpenSound(step) => {
                if !self.sound_target(step) {
                    return Task::none();
                }
                self.close_under_popover();
                let hits = sound_hits(&self.engine.0, "");
                // The sound it has now is lit, to see it among the rest.
                let now = self.engine.0.plan().get(step).and_then(|s| s.sound.clone());
                let at = now
                    .and_then(|now| hits.iter().position(|hit| hit.id == now.resource.id))
                    .unwrap_or(0);
                self.popover = Some(Popover::Sound(SoundPicker {
                    step,
                    query: String::new(),
                    hits,
                    at,
                    anchor: self.popover_anchor(Some(step)),
                }));
                operation::focus(SOUND_FIELD)
            }
            PopoverMsg::OpenText(goes) => {
                if !self.text_target(goes) {
                    return Task::none();
                }
                self.close_under_popover();
                let (content, near) = match goes {
                    TextGoes::NewAfter(after) => (text_editor::Content::new(), after),
                    TextGoes::Replace(step) => {
                        let plan = self.engine.0.plan();
                        let words = plan.get(step).and_then(written_text).unwrap_or_default();
                        (text_editor::Content::with_text(words), Some(step))
                    }
                };
                self.popover = Some(Popover::Text(TextDraft {
                    content,
                    goes,
                    anchor: self.popover_anchor(near),
                }));
                operation::focus(TEXT_FIELD)
            }
            PopoverMsg::Query(typed) => {
                if let Some(Popover::Sound(picker)) = &mut self.popover {
                    picker.hits = sound_hits(&self.engine.0, &typed);
                    picker.query = typed;
                    picker.at = 0;
                }
                Task::none()
            }
            PopoverMsg::Move(by) => {
                if let Some(Popover::Sound(picker)) = &mut self.popover
                    && !picker.hits.is_empty()
                {
                    let last = picker.hits.len() - 1;
                    picker.at = picker.at.saturating_add_signed(isize::from(by)).min(last);
                }
                Task::none()
            }
            PopoverMsg::Choose(n) => {
                let Some(Popover::Sound(picker)) = &self.popover else {
                    return Task::none();
                };
                match picker.hits.get(n).cloned() {
                    Some(sound) => self.give_sound(picker.step, Some(sound)),
                    None => Task::none(),
                }
            }
            PopoverMsg::Clear => match &self.popover {
                Some(Popover::Sound(picker)) => self.give_sound(picker.step, None),
                _ => Task::none(),
            },
            PopoverMsg::Edit(action) => {
                if let Some(Popover::Text(draft)) = &mut self.popover {
                    draft.content.perform(action);
                }
                Task::none()
            }
            PopoverMsg::Commit => match &self.popover {
                Some(Popover::Sound(picker)) => {
                    let at = picker.at;
                    self.handle_popover(PopoverMsg::Choose(at))
                }
                Some(Popover::Text(_)) => self.commit_text(),
                None => Task::none(),
            },
            PopoverMsg::Close => self.close_popover(),
        }
    }

    /// Closes the popover, and the keys are the search's again.
    pub(crate) fn close_popover(&mut self) -> Task<Message> {
        self.popover = None;
        operation::focus(SEARCH_BOX)
    }

    /// What a key does while the popover is open: the arrows walk its
    /// sounds, Enter and Ctrl+Enter are done. `None` for every other key,
    /// which the scope then lets through or not
    /// ([`crate::input::InputScope::admits`]).
    pub(crate) fn popover_key(&self, op: Op) -> Option<PopoverMsg> {
        let sound = matches!(self.popover, Some(Popover::Sound(_)));
        match op {
            Op::PickNext if sound => Some(PopoverMsg::Move(1)),
            Op::PickPrev if sound => Some(PopoverMsg::Move(-1)),
            Op::Enter if sound => Some(PopoverMsg::Commit),
            Op::AddToPlan if self.popover.is_some() => Some(PopoverMsg::Commit),
            _ => None,
        }
    }

    /// Closes the popover when what it is for is gone: its step taken
    /// off the plan or passed in a run, the plan locked, the settings
    /// opened over it.
    pub(crate) fn sync_popover(&mut self) {
        let keep = match &self.popover {
            None => return,
            _ if self.settings.is_some() => false,
            Some(Popover::Sound(picker)) => self.sound_target(picker.step),
            Some(Popover::Text(draft)) => self.text_target(draft.goes),
        };
        if !keep {
            self.popover = None;
        }
    }

    /// Whether the step `id` can be given a sound now: it is in the plan
    /// and shows something, and the mode lets it change.
    fn sound_target(&self, id: StepId) -> bool {
        let plan = self.engine.0.plan();
        plan.get(id).is_some_and(takes_sound) && self.step_changes(id)
    }

    /// Whether a text can go where `goes` says now.
    fn text_target(&self, goes: TextGoes) -> bool {
        match goes {
            TextGoes::NewAfter(_) => self.can_edit(),
            TextGoes::Replace(id) => {
                let plan = self.engine.0.plan();
                plan.get(id).and_then(written_text).is_some() && self.step_changes(id)
            }
        }
    }

    /// Whether the mode lets the step `id` change: in a run, once it is
    /// unlocked, and only while the step is still ahead.
    fn step_changes(&self, id: StepId) -> bool {
        let running = self.service.mode == mode::Mode::Run;
        self.can_edit() && (!running || self.ahead(&self.engine.0.plan(), id))
    }

    /// What was open under the popover as it opens: a ring, a field
    /// being typed in its row.
    fn close_under_popover(&mut self) {
        self.rail.ring = None;
        self.rail.repeat_until.clear();
        self.end_inline_edit(false);
    }

    /// The step `step`'s sound is `sound` now, or none: as the plan pane
    /// sets it ([`PlanEditMsg::StepSound`]), and then the popover closes.
    fn give_sound(&mut self, step: StepId, sound: Option<Arc<Resource>>) -> Task<Message> {
        let close = self.close_popover();
        if !self.sound_target(step) {
            return close;
        }
        let set = self.update(Message::PlanEdit(PlanEditMsg::StepSound(step, sound)));
        Task::batch([set, close])
    }

    /// The text written goes where it was for, and the popover closes;
    /// with nothing written it stays open.
    fn commit_text(&mut self) -> Task<Message> {
        let Some(Popover::Text(draft)) = &self.popover else {
            return Task::none();
        };
        let draft_text = draft.content.text();
        let Some(made) = library::text_source().written(&draft_text) else {
            return Task::none();
        };
        let goes = draft.goes;
        if !self.text_target(goes) {
            return self.close_popover();
        }
        match goes {
            TextGoes::NewAfter(after) => {
                // Where Ctrl+Enter adds a result: after the step, or with
                // none where a new step goes.
                let after = after.filter(|id| self.engine.0.plan().get(*id).is_some());
                let id = self.engine.0.add_resource(after, &made);
                self.selected = Some(id);
                self.motion.rows_came(vec![id]);
            }
            TextGoes::Replace(id) => {
                let Some(mut step) = self.engine.0.plan().get(id).cloned() else {
                    return self.close_popover();
                };
                let Action::Show { resource: was } = &step.action else {
                    return self.close_popover();
                };
                // The operator's own text with its words changed is the
                // same text: it keeps its id, and with it its usage. A
                // verse or a song's words changed are the operator's text
                // now, new.
                let source = library::text_source();
                let made = if was.id.belongs_to(source.id()) {
                    match source.rewritten(was.id.clone(), &draft_text) {
                        Some(made) => made,
                        None => return Task::none(),
                    }
                } else {
                    made
                };
                // A step named after its words is named after the new
                // ones; a name the operator gave stays.
                let named_after = was.title == step.label;
                if named_after || step.label.trim().is_empty() {
                    step.label.clone_from(&made.title);
                }
                step.action = Action::Show { resource: made };
                step.filled = false;
                let replace = PlanCommand::ReplaceStep {
                    step: Box::new(step),
                };
                if self.engine.0.apply_command(replace).is_ok() {
                    self.motion.changed(id);
                }
            }
        }
        let close = self.close_popover();
        Task::batch([self.preload(), close])
    }
}

#[cfg(test)]
mod tests {
    use iced::event::Status;
    use iced::keyboard::{self, Key, Modifiers, key::Named};
    use lantern_engine::{
        Action, Capabilities, Kind, Location, Resource, ResourceId, Source, SourceError, SourceId,
        StepId,
    };

    use super::*;
    use crate::handlers::tests::app;
    use crate::input::InputScope;
    use crate::keys;
    use crate::library::search::SearchMsg;
    use crate::plan::files;

    /// Sounds and videos on disk, as the local folders give them.
    struct Sounds(SourceId, Vec<Resource>);

    impl Source for Sounds {
        fn id(&self) -> &SourceId {
            &self.0
        }
        fn name(&self) -> &str {
            "sounds"
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities::INDEXED
        }
        fn scan(&self) -> Result<Vec<Resource>, SourceError> {
            Ok(self.1.clone())
        }
    }

    /// The library with a hymn, a video and a picture in it.
    fn library(app: &App) {
        let source = SourceId::new("disk").unwrap();
        let file = |title: &str, kind, ext: &str| {
            Resource::new(
                ResourceId::new(&source, title),
                title,
                kind,
                Location::File(format!("/media/{title}.{ext}").into()),
            )
        };
        let files = vec![
            file("Amazing grace", Kind::Audio, "mp3"),
            file("Grace video", Kind::Video, "mp4"),
            file("Grace picture", Kind::Image, "jpg"),
        ];
        app.engine.0.add_source(Sounds(source, files)).unwrap();
        app.engine.0.reindex();
    }

    /// A plan of a still and a note, the still selected, in the plan pane.
    fn planned(app: &mut App) -> (StepId, StepId) {
        app.plan_files.plans.mode = files::Mode::Steps;
        let still = Resource::new(
            ResourceId::new(&SourceId::new("disk").unwrap(), "Welcome"),
            "Welcome",
            Kind::Image,
            Location::File("/media/welcome.jpg".into()),
        );
        let (a, b) = app
            .engine
            .0
            .edit_plan(|plan| (plan.show(still), plan.push("Remember", Action::Note)));
        app.selected = Some(b);
        (a, b)
    }

    fn press(app: &mut App, key: Key, modifiers: Modifiers) {
        let text = match &key {
            Key::Character(c) if !modifiers.command() => Some(c.clone()),
            _ => None,
        };
        let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text,
            repeat: false,
        });
        if let Some(message) = keys::key_event(event, Status::Ignored, iced::window::Id::unique()) {
            let _ = app.update(message);
        }
    }

    fn named(app: &mut App, key: Named) {
        press(app, Key::Named(key), Modifiers::empty());
    }

    fn popover(app: &mut App, message: PopoverMsg) {
        let _ = app.update(Message::Popover(message));
    }

    #[test]
    fn a_sound_chosen_is_the_steps_and_nothing_else_moves() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        library(&app);
        let (still, note) = planned(&mut app);
        // Something searched and picked, and something lined up: the
        // picker must leave them be.
        let _ = app.op(Op::Search);
        let _ = app.update(Message::Search(SearchMsg::Type("grace".into())));
        let picked = app.searching.search.picked().cloned();
        let preview = app
            .engine
            .0
            .stage()
            .preview
            .map(|scene| scene.resource.id.clone());
        let shelf = app.shelf.pick.clone();
        let query = app.searching.search.query.clone();

        popover(&mut app, PopoverMsg::OpenSound(still));
        assert_eq!(app.input_scope(), InputScope::Popover);
        let Some(Popover::Sound(picker)) = &app.popover else {
            panic!("the picker opens");
        };
        let titles: Vec<&str> = picker.hits.iter().map(|hit| hit.title.as_str()).collect();
        assert!(titles.contains(&"Amazing grace") && titles.contains(&"Grace video"));
        assert!(!titles.contains(&"Grace picture"), "only what is heard");

        // Typed into, it narrows; the arrows walk it; Enter takes the lit one.
        popover(&mut app, PopoverMsg::Query("video".into()));
        let Some(Popover::Sound(picker)) = &app.popover else {
            panic!("still open");
        };
        assert_eq!(picker.hits.len(), 1);
        popover(&mut app, PopoverMsg::Query(String::new()));
        let want = match &app.popover {
            Some(Popover::Sound(picker)) => picker.hits[1].clone(),
            _ => panic!("still open"),
        };
        named(&mut app, Named::ArrowDown);
        named(&mut app, Named::Enter);

        assert!(app.popover.is_none(), "it closes once chosen");
        let plan = app.engine.0.plan();
        let sound = plan.get(still).and_then(|step| step.sound.clone());
        assert_eq!(sound.map(|sound| sound.resource.id), Some(want.id.clone()));
        assert_eq!(app.engine.0.undo_label().as_deref(), Some("Set sound"));
        assert_eq!(app.selected, Some(note), "the selection stays");
        assert_eq!(app.searching.search.picked().cloned(), picked);
        assert_eq!(app.searching.search.query, query);
        assert_eq!(app.shelf.pick, shelf);
        assert_eq!(
            app.engine
                .0
                .stage()
                .preview
                .map(|scene| scene.resource.id.clone()),
            preview
        );

        // Taken off again from the picker.
        popover(&mut app, PopoverMsg::OpenSound(still));
        popover(&mut app, PopoverMsg::Clear);
        assert!(app.engine.0.plan().get(still).unwrap().sound.is_none());
        assert!(app.popover.is_none());

        // A step that shows nothing has no sound to pick.
        popover(&mut app, PopoverMsg::OpenSound(note));
        assert!(app.popover.is_none());
    }

    #[test]
    fn a_text_added_while_planning_is_what_the_preview_shows() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let (still, _) = planned(&mut app);
        let _ = app.update(Message::PlanEdit(crate::handlers::PlanEditMsg::Select(
            still,
        )));
        popover(
            &mut app,
            PopoverMsg::OpenText(TextGoes::NewAfter(Some(still))),
        );
        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("the text box opens");
        };
        draft.content = text_editor::Content::with_text("Bienvenidos");
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);

        let added = app
            .selected
            .and_then(|id| app.engine.0.plan().get(id).cloned());
        let Some(Action::Show { resource }) = added.map(|step| step.action) else {
            panic!("the new text is selected");
        };
        let preview = app
            .engine
            .0
            .stage()
            .preview
            .map(|scene| scene.resource.id.clone());
        assert_eq!(
            preview,
            Some(resource.id),
            "not the still it was added after"
        );
    }

    #[test]
    fn a_selected_texts_new_words_are_what_the_preview_shows() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        planned(&mut app);
        popover(&mut app, PopoverMsg::OpenText(TextGoes::NewAfter(None)));
        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("the text box opens");
        };
        draft.content = text_editor::Content::with_text("Hola");
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);
        let id = app.selected.expect("the new text is selected");

        popover(&mut app, PopoverMsg::OpenText(TextGoes::Replace(id)));
        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("its words open again");
        };
        draft.content = text_editor::Content::with_text("Adiós");
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);
        let preview = app.engine.0.stage().preview.expect("lined up");
        assert_eq!(preview.resource.location.as_text(), Some("Adiós"));
    }

    #[test]
    fn a_text_written_on_several_lines_is_a_step_of_its_slides() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let (still, _) = planned(&mut app);
        popover(
            &mut app,
            PopoverMsg::OpenText(TextGoes::NewAfter(Some(still))),
        );
        assert_eq!(app.input_scope(), InputScope::Popover);
        // Nothing written: done does nothing, and it stays open.
        let steps = app.engine.0.plan().len();
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);
        assert!(app.popover.is_some());
        assert_eq!(app.engine.0.plan().len(), steps);

        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("the text box opens");
        };
        draft.content =
            text_editor::Content::with_text("Bienvenidos\na todos\n\n\nDios les bendiga");
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);
        assert!(app.popover.is_none(), "it closes once added");

        let plan = app.engine.0.plan();
        assert_eq!(plan.len(), steps + 1);
        let at = plan.position(still).unwrap() + 1;
        let step = &plan.steps()[at];
        assert_eq!(app.selected, Some(step.id), "after the step it was for");
        let Action::Show { resource } = &step.action else {
            panic!("it shows the text");
        };
        let written = library::text_source()
            .written("Bienvenidos\na todos\n\nDios les bendiga")
            .unwrap();
        assert_eq!(resource.location, written.location);
        assert_eq!(resource.title, written.title);
        assert!(resource.id.belongs_to(library::text_source().id()));
        let first_id = resource.id.clone();
        assert_eq!(resource.kind, Kind::Text);
        assert_eq!(
            resource.location.as_text(),
            Some("Bienvenidos\na todos\n\nDios les bendiga"),
            "two slides"
        );

        // Opened again, it edits that step in place, keeping a name given.
        let id = step.id;
        let _ = app.engine.0.apply_command(PlanCommand::RenameStep {
            id,
            label: "Welcome words".into(),
        });
        popover(&mut app, PopoverMsg::OpenText(TextGoes::Replace(id)));
        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("the text box opens on its words");
        };
        assert_eq!(
            draft.content.text().trim_end(),
            "Bienvenidos\na todos\n\nDios les bendiga"
        );
        draft.content = text_editor::Content::with_text("Hola");
        popover(&mut app, PopoverMsg::Commit);
        let plan = app.engine.0.plan();
        let step = plan.get(id).expect("the same step");
        assert_eq!(step.label, "Welcome words");
        assert_eq!(written_text(step), Some("Hola"));
        assert_eq!(plan.len(), steps + 1);
        // The same text with new words: its id stays, and with it its usage.
        let Action::Show { resource } = &step.action else {
            panic!("it shows the text");
        };
        assert_eq!(resource.id, first_id);
    }

    #[test]
    fn a_verses_words_changed_are_the_operators_own_text() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        planned(&mut app);
        let verse = Resource::new(
            ResourceId::new(&SourceId::new("bible-rvr").unwrap(), "John.3.16"),
            "Juan 3:16",
            Kind::Text,
            Location::Inline("Porque de tal manera".into()),
        );
        let id = app.engine.0.edit_plan(|plan| plan.show(verse));
        popover(&mut app, PopoverMsg::OpenText(TextGoes::Replace(id)));
        let Some(Popover::Text(draft)) = &mut app.popover else {
            panic!("its words open");
        };
        draft.content = text_editor::Content::with_text("Porque de tal manera amó Dios");
        popover(&mut app, PopoverMsg::Commit);
        let plan = app.engine.0.plan();
        let Action::Show { resource } = &plan.get(id).unwrap().action else {
            panic!("it shows the text");
        };
        // Not John 3:16 any more: its words are the operator's.
        assert!(resource.id.belongs_to(library::text_source().id()));
        assert_eq!(
            resource.location.as_text(),
            Some("Porque de tal manera amó Dios")
        );
    }

    #[test]
    fn delete_under_a_popover_removes_no_step() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        library(&app);
        let (still, note) = planned(&mut app);
        for open in [
            PopoverMsg::OpenSound(still),
            PopoverMsg::OpenText(TextGoes::NewAfter(Some(note))),
        ] {
            popover(&mut app, open);
            let revision = app.engine.0.plan_revision();
            named(&mut app, Named::Delete);
            press(&mut app, Key::Named(Named::Delete), Modifiers::SHIFT);
            press(&mut app, Key::Character("z".into()), Modifiers::CTRL);
            press(&mut app, Key::Character("d".into()), Modifiers::CTRL);
            named(&mut app, Named::PageDown);
            press(&mut app, Key::Character("a".into()), Modifiers::empty());
            assert_eq!(app.engine.0.plan().len(), 2, "no step is gone");
            assert_eq!(app.engine.0.plan_revision(), revision, "nothing changed");
            assert_eq!(app.selected, Some(note));
            assert_eq!(
                app.searching.search.query, "",
                "nothing typed in the search"
            );
            assert!(app.popover.is_some(), "and it stays open");
            popover(&mut app, PopoverMsg::Close);
        }
    }

    #[test]
    fn escape_closes_only_the_popover() {
        let _escape = keys::ESCAPE_CLAIMS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        library(&app);
        let (still, _) = planned(&mut app);
        let _ = app.op(Op::Search);
        let _ = app.update(Message::Search(SearchMsg::Type("hymn".into())));
        popover(&mut app, PopoverMsg::OpenSound(still));
        named(&mut app, Named::Escape);
        assert!(app.popover.is_none(), "the popover closes");
        assert_eq!(app.searching.search.query, "hymn", "the search is kept");
        assert!(app.engine.0.plan().get(still).unwrap().sound.is_none());
        assert_eq!(app.input_scope(), InputScope::Workspace);

        // A text slide with words in it: Escape drops them and adds nothing.
        popover(&mut app, PopoverMsg::OpenText(TextGoes::NewAfter(None)));
        if let Some(Popover::Text(draft)) = &mut app.popover {
            draft.content = text_editor::Content::with_text("Gone");
        }
        named(&mut app, Named::Escape);
        assert!(app.popover.is_none());
        assert_eq!(app.engine.0.plan().len(), 2);
        assert_eq!(app.searching.search.query, "hymn");
    }

    #[test]
    fn a_press_under_the_popover_reaches_no_row() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        library(&app);
        let (still, note) = planned(&mut app);
        popover(&mut app, PopoverMsg::OpenSound(still));
        let _ = app.update(Message::Pointer(crate::handlers::PointerMsg::Hover(Some(
            (still, crate::plan::drag::Half::Upper),
        ))));
        let _ = app.update(Message::Pointer(crate::handlers::PointerMsg::Click(
            crate::Clicked::Step(still),
        )));
        assert_eq!(app.selected, Some(note), "nothing behind it is picked");
        assert_eq!(app.hovered, None);
        assert!(app.popover.is_some());
    }

    #[test]
    fn the_popover_closes_when_its_step_is_gone() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        library(&app);
        let (still, _) = planned(&mut app);
        popover(&mut app, PopoverMsg::OpenSound(still));
        let _ = app
            .engine
            .0
            .apply_command(PlanCommand::RemoveSteps { ids: vec![still] });
        let _ = app.update(Message::Feed(crate::handlers::FeedMsg::Progress));
        assert!(app.popover.is_none());
        assert_eq!(app.input_scope(), InputScope::Workspace);
    }
}
