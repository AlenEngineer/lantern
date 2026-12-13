//! Who has the keyboard: the topmost of what is open owns every key, and
//! nothing under it hears one.
//!
//! [`App::input_scope`] is the one answer, worked out from what is open.
//! Every key, button and script press goes through [`InputScope::admits`]
//! before it does anything ([`App::key`](crate::App)), typing through
//! [`InputScope::admits_typing`], and Escape pops only the topmost scope
//! ([`App::escape`]). The library's arrows ask it too.
//!
//! Above all of these is an open dropdown menu. Only the menu itself knows
//! it is open, so it owns its keys at the widget layer: it swallows plain
//! keys and [claims](lantern_ui::claim) them, and the key listener drops
//! a claimed key before it becomes an op ([`crate::keys::key_event`]). The
//! library's find box does the same with the keys it edits with, while it
//! has the caret and text in it ([`crate::ui::typing`]).

use iced::Task;

use crate::dashboard::SEARCH_BOX;
use crate::keys::Op;
use crate::plan::files;
use crate::{App, Message};

/// The topmost owner of the keyboard, highest first (an open dropdown
/// menu, above them all, owns its keys at the widget layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputScope {
    /// A ring is open over the plan: its own buttons are what is pressed.
    Ring,
    /// A popover is open over the dashboard ([`crate::popover`]): its
    /// field has the typing, its own keys walk and take what is in it
    /// ([`App::popover_key`]), and nothing under it hears a key.
    Popover,
    /// The settings have the window: the plan and the library are out of
    /// sight, and no key may change them.
    Settings,
    /// A name, a start time or a target is being typed in its row: the
    /// keys that edit the plan or move through it would change it under
    /// the field.
    InlineEdit,
    /// Nothing is open over the dashboard: every key does what it says.
    Workspace,
}

impl InputScope {
    /// Whether `op`, from a key, a button or a script, may act while this
    /// scope is on top.
    ///
    /// What takes the projector off or out of the way (blackout, clear,
    /// pause, the stage window) is let through everywhere: it must never
    /// wait for something to be closed first.
    pub(crate) fn admits(self, op: Op) -> bool {
        let safety = matches!(op, Op::Blackout | Op::Clear | Op::PlayPause | Op::Stage);
        match self {
            InputScope::Workspace => true,
            InputScope::Settings => {
                safety || matches!(op, Op::ClearSearch | Op::Settings | Op::Save | Op::Complete)
            }
            // Its key renames what the ring is on, closing the ring.
            InputScope::Ring => safety || matches!(op, Op::ClearSearch | Op::Rename),
            // Escape closes it; its own keys were made its messages
            // before they got here.
            InputScope::Popover => safety || op == Op::ClearSearch,
            InputScope::InlineEdit => !matches!(
                op,
                Op::Enter
                    | Op::Take
                    | Op::AddToPlan
                    | Op::Standby
                    | Op::PickNext
                    | Op::PickPrev
                    | Op::PickFirst
                    | Op::PickLast
                    | Op::In
                    | Op::Out
                    | Op::Pane
                    | Op::MoveUp
                    | Op::MoveDown
                    | Op::NestIn
                    | Op::NestOut
                    | Op::RemoveStep
                    | Op::Duplicate
                    | Op::Undo
                    | Op::Redo
                    | Op::New
                    | Op::Open
            ),
        }
    }

    /// Whether what is typed outside a field may go into the search box
    /// (and Space, with the search closed, go on). Behind the settings, a
    /// ring and a popover the box is out of reach.
    pub(crate) fn admits_typing(self) -> bool {
        matches!(self, InputScope::Workspace | InputScope::InlineEdit)
    }
}

impl App {
    /// The topmost owner of the keyboard now.
    pub(crate) fn input_scope(&self) -> InputScope {
        if self.rail.ring.is_some() {
            InputScope::Ring
        } else if self.popover.is_some() {
            InputScope::Popover
        } else if self.settings.is_some() {
            InputScope::Settings
        } else if self.typing_in_a_field() {
            InputScope::InlineEdit
        } else {
            InputScope::Workspace
        }
    }

    /// Whether a field is being typed in its row: a step's name, a start
    /// time, a target, or the plan's name.
    pub(crate) fn typing_in_a_field(&self) -> bool {
        self.plan_edit.editing.is_some()
            || self.plan_edit.target_typed.is_some()
            || self.plan_edit.starts_typed.is_some()
            || matches!(self.plan_files.plans.mode, files::Mode::Renaming(_))
    }

    /// Escape: closes the topmost scope, and nothing under it.
    pub(crate) fn escape(&mut self) -> Task<Message> {
        match self.input_scope() {
            // Closing with changes unsaved asks first.
            InputScope::Settings => self.op(Op::Settings),
            InputScope::Ring => {
                self.rail.ring = None;
                self.rail.repeat_until.clear();
                Task::none()
            }
            // What was written or searched in it is let go.
            InputScope::Popover => self.close_popover(),
            // A row carried, a rail pulled, a seam dragged: let go of
            // where it started, changing nothing.
            InputScope::InlineEdit | InputScope::Workspace if self.cancel_active_gesture() => {
                Task::none()
            }
            InputScope::InlineEdit => {
                self.end_inline_edit(false);
                iced::widget::operation::focus(SEARCH_BOX)
            }
            InputScope::Workspace => self.clear_search(),
        }
    }

    /// Ends every field counted in [`Self::input_scope`] as [`InputScope::InlineEdit`].
    /// When `keep` is true, an in-progress plan rename is submitted; otherwise it is cancelled.
    pub(crate) fn end_inline_edit(&mut self, keep: bool) {
        if matches!(self.plan_files.plans.mode, files::Mode::Renaming(_)) {
            if keep {
                self.plan_files.plans.submit_name(&self.engine.0);
            } else {
                self.plan_files.plans.cancel();
            }
            self.name_done();
        }
        self.plan_edit.editing = None;
        self.plan_edit.target_typed = None;
        self.plan_edit.starts_typed = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iced::event::Status;
    use iced::keyboard::{self, Key, Modifiers, key::Named};
    use lantern_engine::{Action, Kind, Location, Resource, ResourceId, SourceId, StepId};

    use super::InputScope;
    use crate::handlers::tests::{app, booted};
    use crate::keys::{self, Op};
    use crate::library::search::SearchMsg;
    use crate::plan::files;
    use crate::plan::rail::{Act, RingOn};
    use crate::{App, Message, settings};

    const NONE: Modifiers = Modifiers::empty();
    const CTRL: Modifiers = Modifiers::CTRL;
    const ALT: Modifiers = Modifiers::ALT;

    /// A key pressed on the dashboard, as iced hands it to the app's
    /// listener, and what the listener makes of it done.
    fn press(app: &mut App, key: Key, modifiers: Modifiers, status: Status) {
        let text = match &key {
            Key::Character(c) if !modifiers.command() && !modifiers.alt() => Some(c.clone()),
            Key::Named(Named::Space) => Some(" ".into()),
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
        if let Some(message) = keys::key_event(event, status, iced::window::Id::unique()) {
            let _ = app.update(message);
        }
    }

    fn named(app: &mut App, key: Named, modifiers: Modifiers) {
        press(app, Key::Named(key), modifiers, Status::Ignored);
    }

    fn letter(app: &mut App, c: &str, modifiers: Modifiers) {
        press(app, Key::Character(c.into()), modifiers, Status::Ignored);
    }

    /// Every key that edits the plan, walks it or the library, or types:
    /// none of them may reach what is under the scope on top.
    fn every_plan_key(app: &mut App) {
        for key in [
            Named::ArrowDown,
            Named::ArrowUp,
            Named::ArrowLeft,
            Named::ArrowRight,
            Named::Home,
            Named::End,
            Named::PageDown,
            Named::PageUp,
            Named::Delete,
            Named::Enter,
            Named::F6,
        ] {
            named(app, key, NONE);
        }
        named(app, Named::Delete, Modifiers::SHIFT);
        for key in [
            Named::ArrowUp,
            Named::ArrowDown,
            Named::ArrowLeft,
            Named::ArrowRight,
        ] {
            named(app, key, ALT);
        }
        named(app, Named::Enter, CTRL);
        named(app, Named::Enter, ALT);
        for c in ["z", "n", "d", "o", "k"] {
            letter(app, c, CTRL);
        }
        letter(app, "Z", CTRL | Modifiers::SHIFT);
        // Typed text, and Space, which goes on with the search closed.
        letter(app, "a", NONE);
        letter(app, " ", NONE);
        letter(app, "b", NONE);
    }

    /// The plan, its selection and undo, the search and the library: all
    /// that a key under an overlay could change.
    #[derive(Debug, PartialEq)]
    struct Under {
        steps: Vec<(StepId, String)>,
        selected: Option<StepId>,
        undo: Option<String>,
        redo: Option<String>,
        revision: u64,
        query: String,
        search_open: bool,
        shelf: (bool, Option<String>, Option<lantern_engine::ResourceId>),
        mode: String,
        current: Option<StepId>,
    }

    fn under(app: &App) -> Under {
        Under {
            steps: app
                .engine
                .0
                .plan()
                .steps()
                .iter()
                .map(|step| (step.id, step.label.clone()))
                .collect(),
            selected: app.selected,
            undo: app.engine.0.undo_label(),
            redo: app.engine.0.redo_label(),
            revision: app.engine.0.plan_revision(),
            query: app.searching.search.query.clone(),
            search_open: app.searching.open,
            shelf: (
                app.shelf.in_library,
                app.shelf.folder.clone(),
                app.shelf.pick.clone(),
            ),
            mode: format!("{:?}", app.plan_files.plans.mode),
            current: app.engine.0.current_step().map(|step| step.id),
        }
    }

    /// A plan of a section and two steps, the second selected, with an
    /// edit to take back, open in the plan pane.
    fn planned(home: &std::path::Path) -> App {
        let mut app = app(home);
        app.plan_files.plans.mode = files::Mode::Steps;
        let (_, _, b) = app.engine.0.edit_plan(|plan| {
            (
                plan.push("Worship", crate::plan::edit::NewStep::Section.step().1),
                plan.push("A", Action::Note),
                plan.push("B", Action::Note),
            )
        });
        app.selected = Some(b);
        let _ = app.update(Message::Key {
            op: Op::Duplicate,
            waits: keys::Waits::No,
        });
        assert_eq!(app.engine.0.plan().steps().len(), 4, "an edit to undo");
        assert!(app.engine.0.undo_label().is_some());
        app
    }

    #[test]
    fn no_key_reaches_the_plan_or_the_library_behind_the_settings() {
        let home = tempfile::tempdir().unwrap();
        let mut app = planned(home.path());
        letter(&mut app, ",", CTRL);
        assert_eq!(app.input_scope(), InputScope::Settings);
        let before = under(&app);
        every_plan_key(&mut app);
        assert_eq!(
            under(&app),
            before,
            "the hidden plan and search are as they were"
        );
        assert!(app.settings.is_some(), "and the settings stay open");

        // With the arrows given to the library, they still don't reach it.
        app.shelf.in_library = true;
        let before = under(&app);
        every_plan_key(&mut app);
        assert_eq!(under(&app), before);
        assert!(!app.keys_in_library(), "the library doesn't own the keys");

        // What takes the projector off still works through them.
        assert!(app.input_scope().admits(Op::Blackout));
        assert!(app.input_scope().admits(Op::Clear));
    }

    fn ring(app: &mut App, on: RingOn) {
        let _ = app.update(Message::Rail(Act::Ring(on)));
        assert_eq!(app.input_scope(), InputScope::Ring);
    }

    #[test]
    fn no_key_reaches_the_plan_or_the_search_under_an_open_ring() {
        let home = tempfile::tempdir().unwrap();
        let mut app = planned(home.path());
        let b = app.selected.expect("B");
        ring(&mut app, RingOn::Dot(b));
        let before = under(&app);
        every_plan_key(&mut app);
        assert_eq!(
            under(&app),
            before,
            "Delete, Ctrl+Z, Alt+arrows, PgDn and typing do nothing"
        );
        assert!(app.rail.ring.is_some(), "and the ring stays open");

        // In a service, PgDn doesn't go on under it either.
        app.engine.0.add(None, "Prayer", Action::Blank);
        let _ = app.start_service();
        app.service.unlocked = Some(Default::default());
        ring(&mut app, RingOn::Dot(b));
        let before = under(&app);
        named(&mut app, Named::PageDown, NONE);
        letter(&mut app, " ", NONE);
        named(&mut app, Named::ArrowRight, NONE);
        assert_eq!(under(&app), before);
    }

    /// The keys that edit what is typed in the search box, each as the box
    /// hands it on: used, where it acts on the text itself, and unused for
    /// Ctrl+Z and Ctrl+Shift+Z, as it has no undo.
    fn edit_the_typed_search(app: &mut App) {
        for key in [
            Named::Delete,
            Named::Backspace,
            Named::Home,
            Named::End,
            Named::ArrowLeft,
            Named::ArrowRight,
        ] {
            press(app, Key::Named(key), NONE, Status::Captured);
        }
        press(
            app,
            Key::Named(Named::Delete),
            Modifiers::SHIFT,
            Status::Captured,
        );
        letter(app, "z", CTRL);
        letter(app, "Z", CTRL | Modifiers::SHIFT);
    }

    #[test]
    fn no_key_that_edits_a_typed_search_reaches_the_plan_or_the_stage() {
        // The keys the box edits with are its own whatever the keymap puts
        // on them, and undo moved off them isn't held.
        for (moved, f9_undoes) in [
            (&[][..], false),
            (&[("undo", "f9"), ("move-up", "ctrl+z")][..], true),
        ] {
            let _moved = keys::move_keys(moved);
            let home = tempfile::tempdir().unwrap();
            let mut app = planned(home.path());
            let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
            let before = under(&app);
            edit_the_typed_search(&mut app);
            assert_eq!(
                under(&app),
                before,
                "no edit of the plan is made or taken back: {moved:?}"
            );
            named(&mut app, Named::F9, NONE);
            let undone = app.engine.0.plan().steps().len() == 3;
            assert_eq!(undone, f9_undoes, "F9 undoes only where undo is: {moved:?}");
        }

        // With nothing typed there is nothing of the box's to take back.
        let home = tempfile::tempdir().unwrap();
        let mut app = planned(home.path());
        let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
        let _ = app.update(Message::Search(SearchMsg::Query(String::new())));
        letter(&mut app, "z", CTRL);
        assert_eq!(app.engine.0.plan().steps().len(), 3, "the copy is undone");

        // In a show Ctrl+Z puts back what was on the projector before, but
        // not while a search is typed: not even once a press gives the
        // arrows to the stage, as a clicker's that moves nothing or the
        // Undo take button's does, since typing still adds to the search.
        let on = |app: &App| {
            let program = app.engine.0.stage().program;
            program.map(|scene| scene.resource.title.clone())
        };
        let offers_ctrl_z = |app: &App| {
            app.undo_take_words()
                .is_some_and(|words| words.ends_with("Ctrl+Z"))
        };
        // What is pressed, the press, and what Ctrl+Z then puts back.
        type Press = (&'static str, fn(&mut App), &'static str);
        let presses: [Press; 3] = [
            ("nothing", |_| {}, "Welcome"),
            (
                "a clicker press that moves nothing",
                |app| named(app, Named::PageDown, NONE),
                "Welcome",
            ),
            (
                "the Undo take button",
                |app| {
                    let _ = app.update(crate::dashboard::op(Op::Undo));
                },
                "Verse",
            ),
        ];
        for (pressed, press, put_back) in presses {
            let home = tempfile::tempdir().unwrap();
            let mut app = shown(home.path());
            let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
            press(&mut app);
            let seen = on(&app);
            edit_the_typed_search(&mut app);
            assert_eq!(on(&app), seen, "the room sees no change after {pressed}");
            assert!(
                !offers_ctrl_z(&app),
                "Undo take doesn't offer Ctrl+Z after {pressed}"
            );
            let _ = app.update(Message::Search(SearchMsg::Query(String::new())));
            letter(&mut app, "z", CTRL);
            assert_eq!(
                on(&app).as_deref(),
                Some(put_back),
                "put back after {pressed}"
            );
        }

        // Shown with Enter, what the search found spends what was typed:
        // the next letter starts a new search, and Ctrl+Z takes it off.
        let home = tempfile::tempdir().unwrap();
        let mut app = shown(home.path());
        let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
        let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
        named(&mut app, Named::Enter, NONE);
        assert_ne!(on(&app).as_deref(), Some("Verse"), "what it found is on");
        assert!(offers_ctrl_z(&app), "and Undo take offers Ctrl+Z");
        letter(&mut app, "z", CTRL);
        assert_eq!(on(&app).as_deref(), Some("Verse"), "which takes it off");

        // Text the operator didn't type in this stretch holds nothing: a
        // search left from planning when the show starts, and the query a
        // slot for searching put in the box, still there once the slot is
        // passed with nothing picked. Ctrl+Z puts back what was on before.
        for (left, slot) in [
            ("a search left from planning", false),
            ("a slot's own query", true),
        ] {
            let home = tempfile::tempdir().unwrap();
            let mut app = crate::handlers::tests::app(home.path());
            app.engine.0.edit_plan(|plan| {
                plan.show(words("Welcome"));
                if slot {
                    plan.live("Request", Some(lantern_engine::Query::new("hymn")));
                }
                plan.show(words("Verse"));
            });
            if !slot {
                let _ = app.update(Message::Search(SearchMsg::Query("hymn".into())));
            }
            let _ = app.start_service();
            if app.service.starting.is_some() {
                let _ = app.update(Message::Mode(crate::mode::ModeMsg::StartAnyway));
            }
            for _ in 0..2 + usize::from(slot) {
                named(&mut app, Named::PageDown, NONE);
                app.stage = app.engine.0.stage();
            }
            assert_eq!(on(&app).as_deref(), Some("Verse"), "{left}: on to Verse");
            assert_eq!(app.searching.search.query, "hymn", "{left} is in the box");
            assert!(
                offers_ctrl_z(&app),
                "Undo take offers Ctrl+Z with {left} in the box"
            );
            letter(&mut app, "z", CTRL);
            assert_eq!(
                on(&app).as_deref(),
                Some("Welcome"),
                "put back with {left} in the box"
            );
        }
    }

    /// Words of one slide, called `title`.
    fn words(title: &str) -> Resource {
        let source = SourceId::new("test").unwrap();
        let id = ResourceId::new(&source, title);
        Resource::new(id, title, Kind::Text, Location::Inline(title.into()))
    }

    /// A show with no plan, "Welcome" and then "Verse" shown, as the
    /// dashboard sees it.
    fn shown(home: &std::path::Path) -> App {
        let mut app = booted(home);
        for title in ["Welcome", "Verse"] {
            app.engine.0.show_now(Arc::new(words(title)));
        }
        app.stage = app.engine.0.stage();
        app
    }

    #[test]
    fn escape_pops_only_the_topmost_scope() {
        let _escape = keys::ESCAPE_CLAIMS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let mut app = planned(home.path());
        // A search with something typed, under a ring.
        let _ = app.op(Op::Search);
        let _ = app.update(Message::Search(SearchMsg::Type("hymn".into())));
        assert_eq!(app.searching.search.query, "hymn");
        let b = app.selected.expect("B");
        ring(&mut app, RingOn::Dot(b));
        named(&mut app, Named::Escape, NONE);
        assert_eq!(app.rail.ring, None, "the ring closes");
        assert_eq!(
            app.searching.search.query, "hymn",
            "and the search under it is kept"
        );

        // A name typed in its row (clicked into: F2 is the search's while
        // it is open): Esc lets go of it, and only of it.
        let _ = app.update(Message::PlanEdit(crate::handlers::PlanEditMsg::EditStep(
            Some((b, crate::plan::edit::Part::Name)),
        )));
        assert_eq!(app.input_scope(), InputScope::InlineEdit);
        named(&mut app, Named::Escape, NONE);
        assert_eq!(app.input_scope(), InputScope::Workspace);
        assert_eq!(app.searching.search.query, "hymn");

        // Then the search.
        named(&mut app, Named::Escape, NONE);
        assert_eq!(app.searching.search.query, "", "emptied");
    }

    #[test]
    fn escape_a_dropdown_took_does_not_close_the_settings() {
        let _escape = keys::ESCAPE_CLAIMS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        letter(&mut app, ",", CTRL);
        // A change, so leaving would ask first.
        let _ = app.update(Message::Settings(settings::Edit::Font("Serif".into())));
        assert!(app.settings.as_ref().is_some_and(settings::Draft::is_dirty));

        // A menu open in the settings closes on Escape and claims it.
        let escape = Key::Named(Named::Escape);
        lantern_ui::claim::claim(&escape);
        press(&mut app, escape.clone(), NONE, Status::Captured);
        let draft = app.settings.as_ref().expect("the settings stay open");
        assert!(!draft.leaving, "and don't ask about unsaved changes");
        assert_eq!(draft.notice, None);

        // With no menu open, Escape is the settings': it asks first.
        press(&mut app, escape.clone(), NONE, Status::Ignored);
        let draft = app.settings.as_ref().expect("asked, not closed");
        assert!(draft.leaving);
        // Again, it discards them and closes.
        press(&mut app, escape, NONE, Status::Ignored);
        assert!(app.settings.is_none());
    }

    #[test]
    fn a_section_s_ring_selects_it_and_none_opens_where_the_plan_is_locked() {
        let home = tempfile::tempdir().unwrap();
        let mut app = planned(home.path());
        let section = app.engine.0.plan().steps()[0].id;
        ring(&mut app, RingOn::All(section));
        assert_eq!(app.selected, Some(section), "a header's ring selects it");
        let _ = app.update(Message::Rail(Act::RingClose));

        app.engine.0.add(None, "Prayer", Action::Blank);
        let _ = app.start_service();
        assert!(!app.can_edit(), "a run starts locked");
        let selected = app.selected;
        let _ = app.update(Message::Rail(Act::Ring(RingOn::All(section))));
        assert_eq!(app.rail.ring, None, "no ring where the plan can't change");
        assert_eq!(app.selected, selected);
    }
}
