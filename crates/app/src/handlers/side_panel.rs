//! The side panel: its lens, a step's look and where its picture and sound
//! come from, the plan's own panel, and a section's fill.

use iced::Task;
use iced::widget::operation;
use lantern_engine::StepId;

use crate::dashboard::PREVIEW;
use crate::library::side;
use crate::plan::fill;
use crate::plan::{settings_panel, sources};
use crate::run::before;
use crate::{App, FadeEnd, Message};

/// Something done in the side panel: its lens, a step's look and sources,
/// the plan's own panel and its fill.
#[derive(Debug, Clone)]
pub(crate) enum SidePanelMsg {
    /// A change to the fill of a section from the library.
    Fill(fill::panel::FillEdit),
    /// Where a step's picture comes from.
    StepPicture(StepId, sources::PictureChoice),
    /// Where a step's sound comes from.
    StepSoundFrom(StepId, sources::SoundChoice),
    /// How far a step's sound keeps going.
    StepSoundUntil(StepId, Option<StepId>),
    /// What a step's sound does under one with a sound of its own.
    StepSoundMeets(StepId, lantern_engine::Meets),
    /// How a step lays out what it shows with a second thing.
    StepLayout(StepId, sources::LayoutChoice),
    /// The picture or text picked, laid out with a step.
    LayoutPicked(StepId),
    /// A quote typed into a step's card, so far.
    LayoutTyping(StepId, String),
    /// The quote typed is laid out with the step.
    LayoutTyped(StepId),
    /// How a step's sound apart fades: with its picture (`None`), or on
    /// its own, one end longer or shorter by so many seconds.
    SoundFade(StepId, Option<(FadeEnd, i64)>),
    /// A change in the open plan's own panel.
    PlanPanel(settings_panel::PlanEdit),
    /// What the side panel shows.
    Lens(side::Lens),
    /// A value of the selected thing's look, as typed.
    LookEdit(side::Field, String),
    /// That value goes back to what the level above gives.
    LookReset(side::Field),
    /// Nothing in the plan is selected: the plan itself is in hand.
    Unselect,
    /// Opens how a step looks and fades under the preview, or closes it.
    LookAndTiming(StepId),
}

impl App {
    pub(crate) fn handle_side_panel(&mut self, message: SidePanelMsg) -> Task<Message> {
        match message {
            SidePanelMsg::LookAndTiming(id) => {
                self.side_panel.look_and_timing =
                    (self.side_panel.look_and_timing != Some(id)).then_some(id);
                // Opened at the preview's foot, it is scrolled into sight.
                if self.side_panel.look_and_timing.is_some() {
                    return operation::snap_to_end(PREVIEW);
                }
            }
            SidePanelMsg::Fill(edit) => self.fill_edit(edit),
            SidePanelMsg::StepPicture(step, choice) => {
                self.set_picture(step, choice);
                return self.preload();
            }
            SidePanelMsg::StepSoundFrom(step, choice) => {
                self.set_sound(step, choice);
                return self.preload();
            }
            SidePanelMsg::StepSoundUntil(step, until) => self.set_until(step, until),
            SidePanelMsg::StepSoundMeets(step, meets) => self.set_meets(step, meets),
            SidePanelMsg::StepLayout(step, choice) => {
                self.set_layout(step, choice);
                return self.preload();
            }
            SidePanelMsg::LayoutPicked(step) => {
                self.second_picked(step);
                return self.preload();
            }
            SidePanelMsg::LayoutTyping(step, typed) => {
                self.side_panel.layout_typed = Some((step, typed))
            }
            SidePanelMsg::LayoutTyped(step) => self.second_typed(step),
            SidePanelMsg::SoundFade(step, change) => self.set_sound_fade(step, change),
            SidePanelMsg::PlanPanel(edit) => return self.plan_edit(edit),
            SidePanelMsg::Lens(lens) => {
                self.side_panel.show_lens(lens);
                self.side_panel.look_typed = None;
                // The arrows are the library's only while it is in sight.
                if lens != side::Lens::Add {
                    self.shelf.in_library = false;
                }
                if lens == side::Lens::Check {
                    self.side_panel.sound_now = before::sound();
                }
            }
            SidePanelMsg::LookEdit(field, typed) => self.look_edit(field, typed),
            SidePanelMsg::LookReset(field) => self.look_reset(field),
            SidePanelMsg::Unselect => {
                self.selected = None;
                self.side_panel.look_typed = None;
                self.engine.0.clear_preview();
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::Action;

    use crate::handlers::tests::app;
    use crate::keys::Op;
    use crate::library::side::{LeftSlot, Lens};
    use crate::plan::files::{self, PlanFilesMsg, Switch};
    use crate::plan::fill::panel::FillEdit;
    use crate::plan::settings_panel::PlanEdit;
    use crate::{App, Message};

    use super::SidePanelMsg;

    fn naming(app: &App) -> bool {
        matches!(app.plan_files.plans.mode, files::Mode::Renaming(_))
    }

    fn files(app: &mut App, message: PlanFilesMsg) {
        let _ = app.update(Message::PlanFiles(message));
    }

    #[test]
    fn a_new_plan_named_has_the_library_beside_it() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        // + New plan: its settings open for its name.
        let _ = app.switch_plan(Switch::New);
        assert!(app.plan_panel_open() && naming(&app));
        files(&mut app, PlanFilesMsg::Name("Easter".into()));
        // Enter: named, and the library is there to build it from.
        files(&mut app, PlanFilesMsg::SubmitName);
        assert_eq!(app.engine.0.plan().title, "Easter");
        assert!(!naming(&app));
        assert!(!app.plan_panel_open(), "the settings are put away");
        assert!(matches!(app.side_panel.slot, LeftSlot::Library));
    }

    #[test]
    fn a_new_plan_s_name_let_go_of_has_the_library_beside_it_too() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.switch_plan(Switch::New);
        assert!(app.plan_panel_open() && naming(&app));
        // Esc.
        let _ = app.update(Message::Key {
            op: Op::ClearSearch,
            waits: crate::keys::Waits::No,
        });
        assert!(!naming(&app));
        assert!(matches!(app.side_panel.slot, LeftSlot::Library));
    }

    #[test]
    fn a_new_plan_never_keeps_the_last_plan_s_settings_open() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        // This plan, opened by hand for the plan before.
        let _ = app.plan_edit(PlanEdit::Toggle);
        assert!(matches!(
            app.side_panel.slot,
            LeftSlot::PlanSettings { return_to: None }
        ));
        let _ = app.switch_plan(Switch::New);
        assert!(app.plan_panel_open() && naming(&app));
        files(&mut app, PlanFilesMsg::SubmitName);
        assert!(matches!(app.side_panel.slot, LeftSlot::Library));
    }

    #[test]
    fn renaming_the_plan_gives_back_the_lens_that_was_there() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.update(Message::SidePanel(SidePanelMsg::Lens(Lens::Check)));
        // F2 with nothing selected.
        let _ = app.name_plan();
        assert!(app.plan_panel_open() && naming(&app));
        files(&mut app, PlanFilesMsg::SubmitName);
        assert!(matches!(app.side_panel.slot, LeftSlot::Check));
    }

    #[test]
    fn settings_opened_by_hand_stay_open_when_the_name_is_typed_in_them() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.plan_edit(PlanEdit::Toggle);
        files(&mut app, PlanFilesMsg::EditName);
        assert!(naming(&app));
        files(&mut app, PlanFilesMsg::SubmitName);
        assert!(app.plan_panel_open(), "they were not opened for the name");
        let _ = app.plan_edit(PlanEdit::Close);
        assert!(matches!(app.side_panel.slot, LeftSlot::Library));
    }

    #[test]
    fn a_fill_and_this_plan_never_both_have_the_side() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let section = app.engine.0.edit_plan(|plan| {
            let section = plan.section("Music", None);
            plan.push("Song", Action::Blank);
            section
        });
        let _ = app.plan_edit(PlanEdit::Toggle);
        app.fill_edit(FillEdit::Open(section));
        assert!(app.side_panel.filling().is_some());
        assert!(!app.plan_panel_open(), "the fill took the side");
        // And the other way round.
        let _ = app.plan_edit(PlanEdit::Toggle);
        assert!(app.plan_panel_open());
        assert!(app.side_panel.filling().is_none(), "the fill is over");
        app.fill_edit(FillEdit::Open(section));
        app.fill_edit(FillEdit::Close);
        assert!(matches!(app.side_panel.slot, LeftSlot::Library));
    }
}
