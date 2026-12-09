//! The open plan's own settings, beside the plan: its name, how long it
//! should take, when it starts and how it plays; whether it is a
//! template; the media only it needs; its look where that differs from
//! the look for all plans; a copy of it, and deleting it.
//!
//! They sit where the side panel is, opened by the sliders beside the
//! plan's name, or by F2 with nothing selected, on the name. What holds
//! for this computer and for every plan is in Settings.

use std::path::Path;

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, row, text, text_input, tooltip};
use iced::{Alignment, Element, Fill};

use crate::handlers::SidePanelMsg;
use crate::library;
use crate::library::side::{self, Field, From};
use crate::plan::files::PlanFilesMsg;
use crate::ui::look::{self, BODY, BOLD, Icon, META, Tone};
use crate::ui::widgets;
use crate::{App, Message};

/// A change made in the plan's panel.
#[derive(Debug, Clone)]
pub enum PlanEdit {
    /// Opens the panel, or closes it.
    Toggle,
    Close,
    /// The path of its own folder N, as typed.
    Folder(usize, String),
    /// What is typed is meant: Enter was pressed.
    Done,
    AddFolder,
    RemoveFolder(usize),
    /// It searches the Bible of this name, or stops.
    Bible(String),
}

/// How wide the names of the fields are.
const NAMES: f32 = 92.0;

/// How wide the column is where a look's value says it is "default" or
/// "set here ✕". Narrow, so a colour's seven characters, `#1c2b44`, fit
/// in the box beside it.
const LOOK_FROM: f32 = 54.0;

/// The field of folder `at`, to put the cursor in.
fn folder_box(at: usize) -> String {
    format!("plan-folder-{at}")
}

impl App {
    pub(crate) fn plan_edit(&mut self, edit: PlanEdit) -> iced::Task<Message> {
        match edit {
            PlanEdit::Toggle if self.plan_panel_open() => {
                return self.plan_edit(PlanEdit::Close);
            }
            PlanEdit::Toggle => {
                // The panel has the side to itself, until it is closed.
                self.side_panel.open_plan_settings();
                self.plan_panel_opened();
            }
            PlanEdit::Close => {
                self.side_panel.close_plan_settings();
                self.plan_panel_closed();
            }
            PlanEdit::Folder(at, typed) => {
                // Another row was being typed in: that one is meant.
                if self
                    .side_panel
                    .plan_typed
                    .as_ref()
                    .map(|(typing, _)| *typing)
                    != Some(at)
                {
                    self.keep_typed();
                }
                self.side_panel.plan_typed = Some((at, typed));
            }
            PlanEdit::Done => self.keep_typed(),
            PlanEdit::AddFolder => {
                self.keep_typed();
                let at = self.engine.0.plan().folders.len();
                self.side_panel.plan_typed = Some((at, String::new()));
                return iced::widget::operation::focus(folder_box(at));
            }
            PlanEdit::RemoveFolder(at) => {
                // A row not in the plan yet is only taken back.
                let typing = self.side_panel.plan_typed.take();
                let folders = self.engine.0.plan().folders.len();
                if at < folders {
                    self.engine.0.edit_plan_as(
                        lantern_engine::Edit::new("Remove folder"),
                        |plan| {
                            plan.folders.remove(at);
                        },
                    );
                    self.sync_library();
                } else if typing.as_ref().map(|(typing, _)| *typing) != Some(at) {
                    self.side_panel.plan_typed = typing;
                }
            }
            PlanEdit::Bible(name) => {
                self.engine
                    .0
                    .edit_plan_as(lantern_engine::Edit::new("Set Bibles"), |plan| {
                        match plan
                            .bibles
                            .iter()
                            .position(|bible| bible.eq_ignore_ascii_case(&name))
                        {
                            Some(at) => {
                                plan.bibles.remove(at);
                            }
                            None => plan.bibles.push(name),
                        }
                    });
                self.sync_library();
            }
        }
        iced::Task::none()
    }

    /// The panel opens only for the plan's name to be typed: once the name
    /// is done with ([`App::name_done`]) what was there is back. Already
    /// open, it stays as it was opened.
    pub(crate) fn open_plan_panel_for_name(&mut self) {
        if self.plan_panel_open() {
            return;
        }
        self.side_panel.open_plan_settings_for_name();
        self.plan_panel_opened();
    }

    /// The plan's name is typed, or let go of: a panel that was opened
    /// only for it gives the side back, so the library is never left
    /// hidden behind a name that is done.
    pub(crate) fn name_done(&mut self) {
        if self.side_panel.name_done() {
            self.plan_panel_closed();
        }
    }

    /// The panel has just taken the side: it starts with nothing typed,
    /// over the plan it is about.
    fn plan_panel_opened(&mut self) {
        // The list of plans is covering the plan: the panel is for the
        // plan, so it is back to it.
        if matches!(
            self.plan_files.plans.mode,
            crate::plan::files::Mode::Browsing(_)
        ) {
            self.plan_files.plans.browse();
        }
        self.side_panel.look_typed = None;
        self.side_panel.plan_typed = None;
        self.plan_files.deleting_plan = false;
    }

    /// The panel has just given the side back: what was being typed in
    /// it is kept.
    fn plan_panel_closed(&mut self) {
        self.keep_typed();
        self.side_panel.look_typed = None;
        self.plan_files.deleting_plan = false;
    }

    /// Puts the folder being typed into the plan, as typed (`~/…`, so
    /// the plan reads the same on another computer). Typed empty, the
    /// folder is gone. The library then looks in what the plan has now.
    fn keep_typed(&mut self) {
        let Some((at, typed)) = self.side_panel.plan_typed.take() else {
            return;
        };
        let typed = typed.trim().to_string();
        let folders = self.engine.0.plan().folders;
        let now = match (folders.get(at), typed.is_empty()) {
            (Some(_), true) => Some(None),
            (Some(was), false) if was.as_path() != Path::new(&typed) => Some(Some(typed)),
            (None, false) => Some(Some(typed)),
            _ => None,
        };
        let Some(now) = now else {
            return;
        };
        self.engine
            .0
            .edit_plan_as(lantern_engine::Edit::new("Set folder"), |plan| match now {
                Some(path) if at < plan.folders.len() => plan.folders[at] = path.into(),
                Some(path) => plan.folders.push(path.into()),
                None => {
                    plan.folders.remove(at);
                }
            });
        self.sync_library();
    }

    /// Whether the panel is showing: open, and the plan it is about is
    /// too. While the list of plans is up the panel steps aside, and is
    /// there again when the list is put away.
    pub(crate) fn plan_panel_open(&self) -> bool {
        self.side_panel.plan_settings()
            && !matches!(
                self.plan_files.plans.mode,
                crate::plan::files::Mode::Browsing(_)
            )
    }

    /// The panel, while it is open.
    pub(crate) fn plan_card(&self) -> Option<Element<'_, Message>> {
        if !self.plan_panel_open() {
            return None;
        }
        let p = self.palette;
        let plan = self.engine.0.plan();
        let edit = |edit: PlanEdit| Message::SidePanel(SidePanelMsg::PlanPanel(edit));
        let name = |words: &'static str| {
            text(words)
                .size(META)
                .color(p.on_surface_variant)
                .width(NAMES)
        };
        let heading = |words: &'static str| widgets::caption(p, words);
        let rule = || widgets::rule(p);
        let input = |hint: &'static str, value: &str| {
            text_input(hint, value)
                .size(META)
                .padding([5, 9])
                .style(look::input(p))
        };

        let head = row![
            look::icon(Icon::Tune, 16.0, p.primary),
            text("This plan").size(BODY).font(BOLD).color(p.primary),
            Space::new().width(Fill),
            lantern_ui::close_button(p, "Close plan settings", Some(edit(PlanEdit::Close))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let template = widgets::toggle(
            p,
            plan.template,
            Message::PlanFiles(PlanFilesMsg::Template(!plan.template)),
        );
        let mut about = column![].spacing(8);
        for (called, field) in self.plan_fields(&plan) {
            about = about.push(
                row![name(called), container(field).width(Fill)]
                    .spacing(10)
                    .align_y(Alignment::Center),
            );
        }
        let about = about.push(
            row![name("Template"), template]
                .spacing(10)
                .align_y(Alignment::Center),
        );

        // Its own folders, each as typed; the one being typed in may not
        // be in the plan yet.
        let mut media = column![heading("ITS MEDIA")].spacing(6);
        let mut rows: Vec<String> = plan
            .folders
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        if let Some((at, typed)) = &self.side_panel.plan_typed {
            match rows.get_mut(*at) {
                Some(row) => row.clone_from(typed),
                None => rows.push(typed.clone()),
            }
        }
        let config_dir = self
            .config_status
            .path()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        for (at, folder) in rows.iter().enumerate() {
            // One that isn't on this computer says so by its colour.
            let typing = self
                .side_panel
                .plan_typed
                .as_ref()
                .map(|(typing, _)| *typing)
                == Some(at);
            let there = folder.trim().is_empty()
                || crate::config::resolve(
                    Path::new(folder.trim()),
                    &config_dir,
                    self.home.as_deref(),
                )
                .is_dir();
            let ink = if there || typing {
                p.on_surface_variant
            } else {
                p.error
            };
            media = media.push(
                row![
                    look::icon(Icon::Folder, 14.0, ink),
                    input("~/Church/Campaña", folder)
                        .id(folder_box(at))
                        .on_input(move |typed| edit(PlanEdit::Folder(at, typed)))
                        .on_submit(edit(PlanEdit::Done))
                        .width(Fill),
                    lantern_ui::close_button(
                        p,
                        "Remove folder",
                        Some(edit(PlanEdit::RemoveFolder(at))),
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        media = media.push(lantern_ui::hinted(
            p,
            button(
                row![
                    text("+").size(META).color(p.on_surface_variant),
                    look::icon(Icon::Folder, 14.0, p.on_surface_variant),
                    text("Add folder")
                        .size(META)
                        .color(p.on_surface_variant)
                        .wrapping(Wrapping::None),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([3, 9])
            .on_press(edit(PlanEdit::AddFolder))
            .style(look::row(p, Tone::Plain)),
            "Add a media folder for this plan",
            tooltip::Position::Top,
        ));
        // The Bibles there are: the ones it searches are lit. None lit,
        // it searches them all.
        let bibles: Vec<String> = self
            .config
            .bibles
            .iter()
            .map(|bible| library::name_of_bible(bible.name.as_deref(), &bible.path))
            .collect();
        if !bibles.is_empty() {
            let mut picks = row![look::icon(Icon::Book, 14.0, p.on_surface_variant)]
                .spacing(6)
                .align_y(Alignment::Center);
            for bible in bibles {
                let on = plan
                    .bibles
                    .iter()
                    .any(|picked| picked.eq_ignore_ascii_case(&bible));
                picks = picks.push(
                    button(text(bible.clone()).size(META).font(if on {
                        BOLD
                    } else {
                        look::MEDIUM
                    }))
                    .padding([3, 9])
                    .on_press(edit(PlanEdit::Bible(bible)))
                    .style(look::pill(p, if on { Tone::Selected } else { Tone::Plain })),
                );
            }
            media = media.push(picks.wrap());
        }

        // Its look: each value comes from the look for all plans, or is
        // set here.
        let usual = &self.config.stage;
        let look = plan.look.clone().unwrap_or_else(|| usual.clone());
        let mut its_look = column![heading("ITS LOOK")].spacing(6);
        for field in Field::ALL {
            let here = matches!(side::origin(&plan, usual, None, field), From::Here);
            let typed = self.look_shown(None, field, &look);
            let control = side::look_control(p, field, &look, &typed);
            let from: Element<'_, Message> = if here {
                side::set_here(p, field, 11.0, "Back to the look for all plans")
            } else {
                text("default")
                    .size(META)
                    .font(look::UI)
                    .color(p.on_surface_variant)
                    .into()
            };
            its_look = its_look.push(
                row![
                    text(field.name())
                        .size(META)
                        .font(if here { BOLD } else { look::MEDIUM })
                        .color(if here {
                            p.primary
                        } else {
                            p.on_surface_variant
                        })
                        .width(NAMES),
                    container(control).width(Fill),
                    container(from)
                        .width(LOOK_FROM)
                        .align_x(iced::alignment::Horizontal::Right),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }

        // Each as wide as its words, on one line: three to a row in a
        // narrow panel, "Make a copy" broke in two and its pill was a
        // tall oval. What the row has no room for goes under it.
        let act = |words: &'static str, tone: Tone, message: Option<Message>| {
            button(
                text(words)
                    .size(META)
                    .font(look::MEDIUM)
                    .wrapping(Wrapping::None),
            )
            .padding([8, 14])
            .on_press_maybe(message)
            .style(look::pill(p, tone))
        };
        let foot = row![
            act(
                "Make a copy",
                Tone::Plain,
                Some(Message::PlanFiles(PlanFilesMsg::Duplicate))
            ),
            act(
                if self.plan_files.copying {
                    "Exporting…"
                } else {
                    "Export"
                },
                Tone::Plain,
                (!self.plan_files.copying).then_some(Message::PlanFiles(PlanFilesMsg::Export))
            ),
            act(
                if self.plan_files.deleting_plan {
                    "For good?"
                } else {
                    "Delete"
                },
                Tone::Danger,
                Some(Message::PlanFiles(PlanFilesMsg::Delete))
            ),
        ]
        .spacing(8)
        .wrap();

        Some(
            column![
                head,
                widgets::scrolling(column![about, rule(), media, rule(), its_look].spacing(12)),
                foot,
            ]
            .spacing(12)
            .height(Fill)
            .into(),
        )
    }
}
