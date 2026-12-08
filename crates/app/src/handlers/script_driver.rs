//! The dashboard commands a script sends, done as the operator's own would
//! be.

use std::path::PathBuf;
use std::time::Duration;

use iced::Task;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::widget::operation;
use lantern_engine::Engine;

use crate::handlers::{PlanEditMsg, PointerMsg, SidePanelMsg};
use crate::keys::Op;
use crate::library::Library;
use crate::library::search::SearchMsg;
use crate::library::shelf::ShelfMsg;
use crate::library::side;
use crate::media::youtube::Downloads;
use crate::mode::{ModeMsg, ShowMsg};
use crate::plan::drag::{Frames, Half, Row};
use crate::plan::files::PlanFilesMsg;
use crate::plan::rail;
use crate::script::{Script, Ui};
use crate::{App, Clicked, Message, Shared, log, mode, settings};

impl App {
    pub(crate) fn handle_script(&mut self, ui: Ui) -> Task<Message> {
        log(format!("dashboard: {ui:?}"));
        match ui {
            Ui::Type(query) => {
                // A script types a whole new search, chip and all.
                self.searching.search.clear(&self.engine.0);
                self.query(query)
            }
            Ui::Select(n) => match self.searching.search.pick_nth(n) {
                Some(resource) => {
                    self.engine.0.preview(resource);
                    self.scroll_to_pick()
                }
                None => {
                    log(format!("dashboard: no result {}", n + 1));
                    Task::none()
                }
            },
            Ui::Click(n) => match self.searching.search.pick_nth(n) {
                Some(resource) => self.update(Message::Pointer(PointerMsg::Click(
                    Clicked::Result(resource.id.clone()),
                ))),
                None => {
                    log(format!("dashboard: no result {}", n + 1));
                    Task::none()
                }
            },
            Ui::Drag(from, to, half) => {
                let steps = self.engine.0.plan().steps().to_vec();
                match (steps.get(from), steps.get(to)) {
                    (Some(from), Some(to)) => {
                        // Press on the row, move past the slop, then
                        // over the target's half, as a hand would.
                        let _ = self.update(Message::Pointer(PointerMsg::Hover(Some((
                            from.id,
                            Half::Upper,
                        )))));
                        let _ = self.update(Message::Pointer(PointerMsg::Button(None, true)));
                        let _ = self.update(Message::Pointer(PointerMsg::Cursor(
                            None,
                            iced::Point::new(240.0, 200.0),
                        )));
                        let _ = self.update(Message::Pointer(PointerMsg::Cursor(
                            None,
                            iced::Point::new(260.0, 240.0),
                        )));
                        let hovered =
                            self.update(Message::Pointer(PointerMsg::Hover(Some((to.id, half)))));
                        // Where the list is laid out, what is carried is aimed
                        // by where the pointer is: over that half of the row.
                        match self.row_half_at(to.id, half) {
                            Some(at) => self.update(Message::Pointer(PointerMsg::Cursor(None, at))),
                            None => hovered,
                        }
                    }
                    _ => {
                        log(format!(
                            "dashboard: no plan step {} or {}",
                            from + 1,
                            to + 1
                        ));
                        Task::none()
                    }
                }
            }
            Ui::Drop => self.update(Message::Pointer(PointerMsg::Button(None, false))),
            Ui::Mode(to) => match (to.as_str(), mode::Mode::parse(&to)) {
                // Starting is asked twice, as by hand, and once more when
                // the look round has something to say. The service then
                // waits at its first step for `next`.
                ("start", _) => {
                    let _ = self.update(Message::Mode(ModeMsg::Start));
                    let started = self.update(Message::Mode(ModeMsg::Start));
                    match self.service.starting {
                        Some(_) => self.update(Message::Mode(ModeMsg::StartAnyway)),
                        None => started,
                    }
                }
                // Ending asks twice.
                ("end", _) => {
                    let _ = self.update(Message::Mode(ModeMsg::End));
                    self.update(Message::Mode(ModeMsg::End))
                }
                (_, Some(to)) => self.update(Message::Mode(ModeMsg::Set(to))),
                _ => Task::none(),
            },
            Ui::Slide(n) => self.update(Message::Show(ShowMsg::GotoFrame(n))),
            Ui::Film(n) => self.update(Message::PreviewFrame(n)),
            Ui::Output(name) => {
                let output = (name != "automatic").then_some(name);
                self.update(Message::Settings(settings::Edit::Output(output)))
            }
            Ui::Length(n, text) => match self.engine.0.plan().steps().get(n) {
                Some(step) => self.update(Message::PlanEdit(PlanEditMsg::Length(step.id, text))),
                None => Task::none(),
            },
            Ui::GoOn(n) => match self.engine.0.plan().steps().get(n) {
                Some(step) => self.update(Message::Rail(rail::Act::SetJoined(
                    lantern_engine::FlowOf::Step(step.id),
                    true,
                ))),
                None => Task::none(),
            },
            Ui::PlanLook(colour) => {
                self.selected = None;
                self.update(Message::SidePanel(SidePanelMsg::LookEdit(
                    side::Field::Background,
                    colour,
                )))
            }
            Ui::Step(n) => match self.engine.0.plan().steps().get(n) {
                Some(step) => {
                    self.update(Message::Pointer(PointerMsg::Click(Clicked::Step(step.id))))
                }
                None => {
                    log(format!("dashboard: no plan step {}", n + 1));
                    Task::none()
                }
            },
            Ui::Fold(n) => match self.engine.0.plan().steps().get(n) {
                Some(step) if step.is_section() => {
                    self.update(Message::PlanEdit(PlanEditMsg::Fold(step.id)))
                }
                _ => {
                    log(format!("dashboard: plan entry {} is no section", n + 1));
                    Task::none()
                }
            },
            Ui::Library(name) => match self.library_press(&name) {
                Some(press) => self.update(press),
                None => {
                    log(format!("dashboard: no row {name:?} in the library"));
                    Task::none()
                }
            },
            Ui::LibraryLayout(layout) => self.update(Message::Shelf(ShelfMsg::Layout(layout))),
            Ui::PickOnYoutube => self.update(Message::Search(SearchMsg::PickOnYoutube)),
            Ui::Picked(id) => self.update(Message::Search(SearchMsg::Picked(id))),
            Ui::CheckKey => {
                if self.settings.is_none() {
                    let _ = self.op(Op::Settings);
                }
                let library = settings::Edit::Category(settings::Category::Library);
                let _ = self.update(Message::Settings(library));
                self.update(Message::Settings(settings::Edit::CheckKey))
            }
            Ui::Path(text) => {
                let library = settings::Edit::Category(settings::Category::Library);
                let _ = self.update(Message::Settings(library));
                if self.settings.as_ref().is_some_and(|d| d.folder_rows() == 0) {
                    let _ = self.update(Message::Settings(settings::Edit::AddFolder));
                }
                self.update(Message::Settings(settings::Edit::FolderPath(0, text)))
            }
            Ui::Font(text) => Task::batch([
                self.update(Message::Settings(settings::Edit::Font(text))),
                operation::snap_to_end(settings::SCROLL),
            ]),
            Ui::Press(op) => self.op(op),
            Ui::Template(name) => match self.saved_plan(&name) {
                Some(path) => {
                    self.update(Message::PlanFiles(PlanFilesMsg::SetTemplate(path, true)))
                }
                None => Task::none(),
            },
            Ui::FromTemplate(name) => match self.saved_plan(&name) {
                Some(path) => self.update(Message::PlanFiles(PlanFilesMsg::FromTemplate(path))),
                None => Task::none(),
            },
            Ui::Open(name) => {
                let opened = self.plan_files.plans.open_named(&self.engine.0, &name);
                self.preload_if(opened)
            }
            Ui::Mods(mods) => self.update(Message::Mods(mods)),
            Ui::Rename(name) => Task::batch([
                self.update(Message::PlanFiles(PlanFilesMsg::EditName)),
                self.update(Message::PlanFiles(PlanFilesMsg::Name(name))),
                self.update(Message::PlanFiles(PlanFilesMsg::SubmitName)),
            ]),
        }
    }

    /// The saved plan a script names. The log says when there is none, or
    /// when the saved plans can't be listed.
    fn saved_plan(&self, name: &str) -> Option<PathBuf> {
        match self.plan_files.plans.find(name) {
            Ok(Some(path)) => Some(path),
            Ok(None) => {
                log(format!("dashboard: no saved plan named {name}"));
                None
            }
            Err(err) => {
                log(format!("dashboard: can't list the saved plans: {err}"));
                None
            }
        }
    }
}

pub(crate) fn run_script(
    (engine, library, downloads, script): &(
        Shared<Engine>,
        Shared<Library>,
        Shared<Downloads>,
        Script,
    ),
) -> impl Stream<Item = Message> + use<> {
    let engine = engine.0.clone();
    let library = library.0.clone();
    let downloads = downloads.0.clone();
    let script = script.clone();
    iced::stream::channel(64, async move |mut out| {
        let (acted, mut received) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let ui = acted.clone();
            let asks = acted.clone();
            script.run(
                &engine,
                &library,
                &downloads,
                |command| {
                    let _ = ui.unbounded_send(Message::Script(command));
                },
                |aim| {
                    let (reply, answer) = std::sync::mpsc::channel();
                    let _ = asks.unbounded_send(Message::PlaceOf(aim, reply));
                    answer.recv_timeout(Duration::from_secs(5)).ok().flatten()
                },
                || {
                    let _ = acted.unbounded_send(Message::Acted);
                },
            );
            let _ = acted.unbounded_send(Message::ScriptDone);
        });
        while let Some(message) = received.next().await {
            if out.send(message).await.is_err() {
                break;
            }
        }
    })
}

impl App {
    /// The middle of `half` of the plan row `id`, as the list was last
    /// laid out: `None` where it is not in sight.
    fn row_half_at(&self, id: lantern_engine::StepId, half: Half) -> Option<iced::Point> {
        let rows = self.plan_rows.borrow();
        let frames = Frames::read(&self.rail.places, &rows, self.plan_scrolled)?;
        let (_, at) = frames
            .rows
            .into_iter()
            .find(|(row, _)| *row == Row::Whole(id))?;
        let down = match half {
            Half::Upper => 0.25,
            Half::Lower => 0.75,
        };
        Some(iced::Point::new(at.center_x(), at.y + at.height * down))
    }
}
