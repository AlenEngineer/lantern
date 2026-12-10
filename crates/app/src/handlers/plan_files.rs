//! Plan files: opening, naming, copying, importing, exporting and deleting
//! plans and templates, and the pages a deck or PDF opens into.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use iced::widget::operation;
use lantern_engine::{Action, ResourceId, Step, StepId};

use crate::dashboard::{NAME_BOX, SEARCH_BOX};
use crate::media::youtube::{self, YoutubeVideo};
use crate::plan::files::{PlanFilesMsg, Switch};
use crate::plan::{bundle, edit, files, settings_panel};
use crate::{App, Message, config, dashboard, in_thread, log, stage};

impl App {
    pub(crate) fn handle_plan_files(&mut self, message: PlanFilesMsg) -> Task<Message> {
        match message {
            PlanFilesMsg::CheckFiles => self.check_files(),
            PlanFilesMsg::TakeIn(id) => {
                let Some(file) = self
                    .plan_files
                    .files_changed
                    .iter()
                    .find(|file| file.id == id)
                    .cloned()
                else {
                    return Task::none();
                };
                if !self.can_edit() {
                    return Task::none();
                }
                self.plan_files.taking_in = Some(id.clone());
                return Task::perform(in_thread(move || stage::count_pages(&file)), move |pages| {
                    Message::PlanFiles(PlanFilesMsg::TookIn(id.clone(), pages))
                });
            }
            // Written in `update`, after whatever came: this only wakes it.
            PlanFilesMsg::SaveDue => {}
            PlanFilesMsg::TookIn(id, pages) => {
                self.plan_files.taking_in = None;
                let Some(file) = self
                    .plan_files
                    .files_changed
                    .iter()
                    .find(|file| file.id == id)
                    .cloned()
                else {
                    return Task::none();
                };
                match pages {
                    Ok(pages) => {
                        self.engine
                            .0
                            .edit_plan_as(lantern_engine::Edit::new("Take in file"), |plan| {
                                plan.repage(&file, pages)
                            });
                        self.media.forget_pages(&file);
                        self.plan_files
                            .files_changed
                            .retain(|changed| changed.id != id);
                        log(format!("plan: took in {} with {pages} pages", file.title));
                        return self.preload();
                    }
                    Err(why) => {
                        log(format!("plan: can't read {} again: {why}", file.title));
                        self.refuse("The file can't be read again");
                    }
                }
            }
            PlanFilesMsg::Settings => {
                self.rail.ring = None;
                return self.plan_edit(settings_panel::PlanEdit::Toggle);
            }
            PlanFilesMsg::Template(template) => {
                let _ = self
                    .engine
                    .0
                    .apply_command(lantern_engine::PlanCommand::SetTemplate { template });
            }
            PlanFilesMsg::Duplicate => {
                self.rail.ring = None;
                self.plan_files.deleting_plan = false;
                if self.plan_files.plans.duplicate(&self.engine.0) {
                    self.settings = None;
                    return operation::focus(SEARCH_BOX);
                }
            }
            PlanFilesMsg::Export if self.plan_files.copying => {}
            PlanFilesMsg::Export => {
                let plan = self.engine.0.plan();
                let home = self.home.clone();
                // Beside the user's documents, where it's easy to find.
                let into = match &home {
                    Some(home) if home.join("Documents").is_dir() => home.join("Documents"),
                    Some(home) => home.clone(),
                    None => PathBuf::from("."),
                };
                let file = self.config_status.path().to_path_buf();
                let videos: Vec<PathBuf> = plan
                    .steps()
                    .iter()
                    .filter_map(|step| match &step.action {
                        Action::Show { resource } => Some(resource),
                        _ => None,
                    })
                    .chain(&plan.standby)
                    .filter_map(YoutubeVideo::of)
                    .filter_map(|video| match self.downloads.0.state(&video.id) {
                        Some(youtube::Download::Ready(path)) => Some(path),
                        _ => None,
                    })
                    .collect();
                self.plan_files.copying = true;
                self.plan_files.plans.notice = Some(files::Notice::Done("Exporting…".into()));
                return Task::perform(
                    in_thread(move || {
                        let dir = file.parent().unwrap_or(std::path::Path::new("."));
                        let resolve =
                            |path: &std::path::Path| config::resolve(path, dir, home.as_deref());
                        bundle::export(&plan, &into, &resolve, &videos)
                            .map(|exported| exported.said(home.as_deref()))
                    }),
                    |result| Message::PlanFiles(PlanFilesMsg::Exported(result)),
                );
            }
            PlanFilesMsg::Exported(result) => {
                self.plan_files.copying = false;
                self.plan_files.plans.notice = Some(match result {
                    Ok(said) => files::Notice::Done(said),
                    Err(why) => files::Notice::Failed(why),
                });
            }
            PlanFilesMsg::ToggleImport => {
                self.plan_files.importing = match self.plan_files.importing {
                    Some(_) => None,
                    None => {
                        let user = config::env("USER");
                        let places = bundle::places(self.home.as_deref(), user.as_deref());
                        Some((String::new(), bundle::find(&places)))
                    }
                };
                if self.plan_files.importing.is_some() {
                    return operation::focus(dashboard::IMPORT_BOX);
                }
            }
            PlanFilesMsg::ImportPath(text) => {
                if let Some((path, _)) = &mut self.plan_files.importing {
                    *path = text;
                }
            }
            PlanFilesMsg::Import(_) if self.plan_files.copying => {}
            PlanFilesMsg::Import(picked) => {
                let typed = self
                    .plan_files
                    .importing
                    .as_ref()
                    .map(|(path, _)| path.trim().to_string());
                let from = match picked {
                    Some(path) => path,
                    None => match typed.filter(|path| !path.is_empty()) {
                        Some(path) => config::resolve(
                            std::path::Path::new(&path),
                            std::path::Path::new("."),
                            self.home.as_deref(),
                        ),
                        None => return Task::none(),
                    },
                };
                let store = self.plan_files.plans.store().clone();
                let videos = stage::cache_dir().join("youtube");
                self.plan_files.copying = true;
                self.plan_files.plans.notice = Some(files::Notice::Done("Importing…".into()));
                return Task::perform(
                    in_thread(move || {
                        let plan = bundle::import(&from, store.bundles(), &videos)?;
                        store
                            .adopt(plan.clone())
                            .map_err(|err| format!("Couldn't save “{}”: {err}", plan.title))
                    }),
                    |result| Message::PlanFiles(PlanFilesMsg::Imported(result)),
                );
            }
            PlanFilesMsg::Imported(result) => {
                self.plan_files.copying = false;
                match result {
                    Ok(path) => {
                        self.plan_files.importing = None;
                        self.plan_files.plans.notice = None;
                        let opening = self.switch_plan(Switch::Open(path.clone()));
                        // Says it's the imported one that's open, by the
                        // name it got here; or, while a question waits,
                        // that it's in the list.
                        let title = self.engine.0.plan().title;
                        self.plan_files.plans.notice = Some(files::Notice::Done(
                            if self.plan_files.plans.file() == Some(path.as_path()) {
                                format!("Imported “{title}”")
                            } else {
                                "Imported: it's in your plans".into()
                            },
                        ));
                        return opening;
                    }
                    Err(why) => self.plan_files.plans.notice = Some(files::Notice::Failed(why)),
                }
            }
            PlanFilesMsg::Delete if !self.plan_files.deleting_plan => {
                self.plan_files.deleting_plan = true
            }
            PlanFilesMsg::Delete => {
                self.rail.ring = None;
                self.plan_files.deleting_plan = false;
                if self.plan_files.plans.delete(&self.engine.0) {
                    self.settings = None;
                    self.selected = None;
                    self.engine.0.clear_preview();
                    return self.preload_if(true);
                }
            }
            PlanFilesMsg::KeepCopy(id) => {
                let plan = self.engine.0.plan();
                let Some(file) = plan
                    .get(id)
                    .and_then(|step| self.loose(step))
                    .map(Path::to_path_buf)
                else {
                    return Task::none();
                };
                let dir = self
                    .plan_files
                    .plans
                    .store()
                    .bundles()
                    .join(bundle::file_safe(&plan.title));
                self.plan_files.copying = true;
                self.plan_files.plans.notice = Some(files::Notice::Done("Copying…".into()));
                return Task::perform(
                    in_thread(move || {
                        bundle::keep(&file, &dir)
                            .map_err(|err| format!("Couldn't copy {}: {err}", file.display()))
                    }),
                    move |kept| Message::PlanFiles(PlanFilesMsg::KeptCopy(id, kept)),
                );
            }
            PlanFilesMsg::KeptCopy(id, kept) => {
                self.plan_files.copying = false;
                match kept {
                    Ok(copy) => {
                        let title = self.engine.0.edit_plan_as(
                            lantern_engine::Edit::new("Keep a copy"),
                            |plan| {
                                let step = plan.get_mut(id)?;
                                let Action::Show { resource } = &mut step.action else {
                                    return None;
                                };
                                // The same thing, at the copy: the step keeps
                                // its name, its length and its sound.
                                resource.id = ResourceId::new(
                                    &lantern_engine::SourceId::new("link")
                                        .expect("a valid source id"),
                                    &copy.to_string_lossy(),
                                );
                                resource.location = lantern_engine::Location::File(copy.clone());
                                resource.subtitle = Some("Kept with the plan".into());
                                Some(resource.title.clone())
                            },
                        );
                        if let Some(title) = title {
                            log(format!(
                                "plan: kept a copy of {title} at {}",
                                copy.display()
                            ));
                            self.plan_files.plans.notice = Some(files::Notice::Done(format!(
                                "“{title}” is kept with the plan now"
                            )));
                        }
                        return self.preload();
                    }
                    Err(why) => self.plan_files.plans.notice = Some(files::Notice::Failed(why)),
                }
            }
            PlanFilesMsg::FromTemplate(path) => {
                return self.switch_plan(Switch::FromTemplate(path));
            }
            PlanFilesMsg::SetTemplate(path, template) => {
                if let Err(err) =
                    self.plan_files
                        .plans
                        .set_template(&self.engine.0, &path, template)
                {
                    log(format!("plans: {}: {err}", path.display()));
                }
                // The list shows it in its new group.
                self.plan_files.plans.refresh();
            }
            PlanFilesMsg::Open(path) => {
                return self.switch_plan(Switch::Open(path));
            }
            PlanFilesMsg::Leave => {
                let replaced = self.plan_files.plans.leave(&self.engine.0);
                return self.switched(replaced);
            }
            PlanFilesMsg::Discard => {
                let replaced = self.plan_files.plans.discard(&self.engine.0);
                return self.switched(replaced);
            }
            PlanFilesMsg::SaveFirst => {
                let replaced = self.plan_files.plans.save_first(&self.engine.0);
                return self.switched(replaced);
            }
            PlanFilesMsg::Close => {
                self.plan_files.plans.cancel();
                self.name_done();
                return operation::focus(SEARCH_BOX);
            }
            // The name is typed in the plan's settings.
            PlanFilesMsg::EditName => {
                self.selected = None;
                self.plan_edit.picked.clear();
                self.rail.line_picked = None;
                self.plan_files.plans.edit_name(&self.engine.0);
                return Task::batch([operation::focus(NAME_BOX), operation::select_all(NAME_BOX)]);
            }
            PlanFilesMsg::Name(text) => self.plan_files.plans.type_name(text),
            PlanFilesMsg::SubmitName => {
                self.plan_files.plans.submit_name(&self.engine.0);
                // Settings that opened only for the name give the side
                // back: the library is there to build the plan from.
                self.name_done();
                return operation::focus(SEARCH_BOX);
            }
        }
        Task::none()
    }

    /// Replaces the plan with `to`, asking first while the plan is running.
    pub(crate) fn switch_plan(&mut self, to: Switch) -> Task<Message> {
        // In a show with no plan, a plan picked from its list plays.
        if self.service.mode == crate::mode::Mode::Show && !self.plays_a_plan() {
            return match to {
                Switch::New => Task::none(),
                to => self.play_plan(to),
            };
        }
        if self.engine.0.current_step().is_some() {
            self.plan_files.plans.ask_to_leave(to);
            return Task::none();
        }
        let replaced = self.plan_files.plans.switch(&self.engine.0, to);
        self.switched(replaced)
    }

    /// After a plan may have replaced the last one: preloads for it, and a
    /// brand new plan opens on its name, so it isn't left "Untitled".
    pub(crate) fn switched(&mut self, replaced: bool) -> Task<Message> {
        // Another plan's sections are folded or not on their own account.
        if replaced {
            self.plan_edit.folded.clear();
            self.service.opened.clear();
            // Settings open for the last plan's name are not this one's.
            self.name_done();
        }
        let preload = self.preload_if(replaced);
        if replaced && self.plan_files.plans.is_blank(&self.engine.0.plan()) {
            // Whoever opened the last plan's settings, a new plan's open
            // only for its name: named, the library is back.
            let _ = self.plan_edit(settings_panel::PlanEdit::Close);
            return Task::batch([preload, self.name_plan()]);
        }
        preload
    }

    /// The plan's name, to be typed in its settings, which open for it
    /// and, unless they were open already, close once it is typed.
    pub(crate) fn name_plan(&mut self) -> Task<Message> {
        self.rail.ring = None;
        self.open_plan_panel_for_name();
        let typing = self.update(Message::PlanFiles(PlanFilesMsg::EditName));
        // The mode didn't let the name be typed: nothing to wait for.
        if !matches!(self.plan_files.plans.mode, files::Mode::Renaming(_)) {
            self.name_done();
        }
        typing
    }

    /// Preloads for a plan that replaced the last one.
    pub(crate) fn preload_if(&mut self, replaced: bool) -> Task<Message> {
        if replaced {
            // Ctrl+Z never reaches back into the plan that was open before:
            // the engine forgot its edits as it took the new one.
            self.plan_edit.editing = None;
            self.plan_edit.removed = None;
            self.preload()
        } else {
            Task::none()
        }
    }

    /// Sees which files the plan opened into pages changed since they
    /// were: their pages remember them as they were then.
    pub(crate) fn check_files(&mut self) {
        let plan = self.engine.0.plan();
        let mut changed: Vec<lantern_engine::Resource> = Vec::new();
        for step in plan.steps() {
            let Action::Show { resource } = &step.action else {
                continue;
            };
            let Some(mut file) = resource.file_of_page() else {
                continue;
            };
            if changed.iter().any(|seen| seen.id == file.id) {
                continue;
            }
            let (Some(then), Some(now)) = (resource.meta.get(stage::STAMP), stage::stamp(&file))
            else {
                continue;
            };
            if *then != now {
                file.meta.insert(stage::STAMP.to_string(), now);
                changed.push(file);
            }
        }
        if changed != self.plan_files.files_changed {
            self.plan_files.files_changed = changed;
        }
    }

    /// Opens the deck or PDF of the step `step` into a section of its
    /// pages. Not the one on the projector: its pages would start over.
    pub(crate) fn open_pages(&mut self, step: StepId) -> Task<Message> {
        let plan = self.engine.0.plan();
        let Some(pages) = edit::paged(&plan, step)
            .and_then(|resource| self.media.pages(&resource.id))
            .filter(|_| self.can_edit())
        else {
            return Task::none();
        };
        if self.engine.0.current_step().is_some_and(|on| on.id == step)
            && self.engine.0.stage().program.is_some()
        {
            self.refuse("It is on the projector: open it once it is off");
            return Task::none();
        }
        // The deck's time shared out between its pages, a few seconds
        // each at least.
        let each = plan
            .get(step)
            .map(|deck| (self.estimate(deck).length / pages as u32).max(Duration::from_secs(5)));
        match self
            .engine
            .0
            .edit_plan_as(lantern_engine::Edit::new("Open pages"), |plan| {
                // Its pages remember the file as it is, to tell when it changes.
                if let Some(Step {
                    action: Action::Show { resource },
                    ..
                }) = plan.get_mut(step)
                    && let Some(stamp) = stage::stamp(resource)
                {
                    resource.meta.insert(stage::STAMP.to_string(), stamp);
                }
                plan.open_pages(step, pages, each)
            }) {
            Ok(section) => {
                self.rail.ring = None;
                let plan = self.engine.0.plan();
                let came: Vec<StepId> = plan
                    .position(section)
                    .map(|at| {
                        plan.steps()[at + 1..plan.group_end(at)]
                            .iter()
                            .map(|s| s.id)
                            .collect()
                    })
                    .unwrap_or_default();
                self.motion.rows_came(came);
                self.selected = None;
                self.preload()
            }
            Err(why) => {
                self.refuse(match why {
                    lantern_engine::BracketError::TooDeep => {
                        "Sections go no more than three deep: it can't open here"
                    }
                    _ => "It can't open here",
                });
                Task::none()
            }
        }
    }
}
