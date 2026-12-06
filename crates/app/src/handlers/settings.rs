//! The settings view: its edits, the keys it records, the YouTube key
//! check, saving, and the colours file.

use std::sync::Arc;

use iced::Task;
use iced::widget::operation;

use crate::handlers::windows::move_stage;
use crate::output::{fit, outputs};
use crate::ui::palette::{self, Palette};
use crate::{App, Message, config, in_thread, keys, library, log, settings};

impl App {
    /// A change in the settings view.
    pub(crate) fn settings_edit(&mut self, edit: settings::Edit) -> Task<Message> {
        // Picking a screen moves the stage there at once.
        if let settings::Edit::Output(Some(output)) = &edit {
            move_stage(output);
        }
        // A key pasted whole is checked at once, as one asked for.
        let check = match &edit {
            settings::Edit::CheckKey => true,
            settings::Edit::YoutubeKey(text) => settings::Draft::is_whole_key(text),
            _ => false,
        };
        let chosen = self.settings.as_mut().and_then(|draft| draft.edit(edit));
        if check && let Some(draft) = &mut self.settings {
            let _ = draft.edit(settings::Edit::CheckKey);
            let key = draft.youtube_key().to_string();
            if !key.is_empty() {
                // Never logged: the key is the operator's secret.
                let asked = key.clone();
                return Task::perform(
                    in_thread(move || Ok(lantern_source_youtube::key::check(&asked))),
                    move |found| Message::KeyChecked(key.clone(), found),
                );
            }
        }
        // A key waiting to be pressed takes the next key press.
        keys::record(
            self.settings
                .as_ref()
                .is_some_and(|d| d.recording.is_some()),
        );
        // A chosen path is longer than what was typed: cursor to its end.
        if let Some(field) = chosen {
            return operation::move_cursor_to_end(field.id());
        }
        Task::none()
    }

    /// What checking the YouTube key `key` found.
    pub(crate) fn key_checked(
        &mut self,
        key: &str,
        found: Result<lantern_source_youtube::key::KeyCheck, String>,
    ) {
        // Only for the key still in the field: it may have changed.
        if let Some(draft) = &mut self.settings
            && draft.youtube_key() == key
        {
            let found = found.unwrap_or_else(lantern_source_youtube::key::KeyCheck::Unreachable);
            draft.key_check = Some(settings::KeyState::Done(found));
        }
    }

    /// The key pressed while the settings waited for one.
    pub(crate) fn key_recorded(&mut self, pressed: Option<String>) {
        let Some(draft) = &mut self.settings else {
            keys::record(false);
            return;
        };
        match (pressed, draft.recording) {
            (Some(written), Some(at)) => match written.parse::<keys::Bind>() {
                Ok(_) => {
                    draft.edit(settings::Edit::Key(at, written));
                    keys::record(false);
                }
                // Keeps waiting: a letter alone would type.
                Err(why) => draft.notice = Some(Err(format!("{why}."))),
            },
            _ => {
                draft.edit(settings::Edit::StopRecording);
                keys::record(false);
            }
        }
    }

    /// The settings as saved, with the open plan's look too.
    pub(crate) fn settings_draft(&self) -> settings::Draft {
        let mut draft = settings::Draft::of(&self.config, self.home.as_deref())
            .with_outputs(
                outputs::list(),
                outputs::stage_on().ok().flatten(),
                outputs::dashboard_on().ok().flatten(),
            )
            .with_fonts(fit::families());
        draft.mark_saved();
        draft
    }

    pub(crate) fn save_settings(&mut self) {
        let Some(draft) = &mut self.settings else {
            return;
        };
        let path = self.config_status.path().to_path_buf();
        let home = self.home.as_deref();
        let dir = path.parent().unwrap_or(std::path::Path::new("."));
        let saved = draft
            .config(dir, home)
            .and_then(|config| config.save(&path, home).map(|()| config));
        match saved {
            Ok(config) => {
                // Saved all the same: a folder may be on a stick that's out.
                let missing = draft.missing_folders(dir, home);
                draft.notice = Some(Ok(match missing.as_slice() {
                    [] => settings::saved(&path, home),
                    missing => format!(
                        "{} Not found, so not searched: {}.",
                        settings::saved(&path, home),
                        missing.join(", ")
                    ),
                }));
                draft.mark_saved();
                // A look just saved is meant to be seen, even over what
                // kept the look of a plan opened before this one.
                self.engine.0.set_default_look(config.stage.clone());
                log(format!("settings: saved {}", path.display()));
                // Read fine when the draft became this config.
                let _ = keys::configure(&config.keys);
                let colors_changed = config.colors != self.config.colors;
                self.config = config.clone();
                self.plan_needs = library::PlanNeeds::of(&self.engine.0.plan());
                self.library
                    .0
                    .apply(self.library_config(&self.plan_needs.clone()));
                if colors_changed {
                    self.colors = config.colors.clone().map(palette::Source::new);
                    if self.colors.is_none() {
                        self.bright = Palette::default();
                        self.palette_error = None;
                    }
                    self.check_palette();
                }
                self.config = config;
                self.motion.still = self.config.no_motion;
                self.config_status = Arc::new(config::Status::Read(path));
            }
            Err(err) => draft.notice = Some(Err(err)),
        }
    }

    /// Rereads the colours file if it changed. A file that can't be read
    /// keeps the colours the app has, and says why.
    pub(crate) fn check_palette(&mut self) {
        let Some(changed) = self.colors.as_mut().and_then(palette::Source::changed) else {
            return;
        };
        match changed {
            Ok(palette) => {
                self.bright = palette;
                self.palette_error = None;
            }
            Err(err) => {
                log(format!("colors: {err}"));
                self.palette_error = Some(format!("Colours: {err}"));
            }
        }
    }
}
