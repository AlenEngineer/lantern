//! What is loaded before it is shown, and what the library is asked to
//! index for the open plan.

use std::sync::Arc;

use iced::Task;
use lantern_engine::{Action, ResourceId};

use crate::config::Config;
use crate::handlers::FeedMsg;
use crate::media::youtube::YoutubeVideo;
use crate::media::yt_titles;
use crate::{App, Message, config, library, log};

impl App {
    /// Lines up something from the plan's standby shelf: it's looked at in
    /// the preview, and Enter (or a second click) shows it. No step stays
    /// selected, so Enter means this.
    pub(crate) fn line_up_standby(&mut self, id: &ResourceId) -> Task<Message> {
        let resource = self
            .engine
            .0
            .edit_plan(|plan| plan.standby.iter().find(|r| &r.id == id).cloned());
        if let Some(resource) = resource {
            self.selected = None;
            self.plan_edit.editing = None;
            self.searching.search.unpick();
            self.engine.0.preview(Arc::new(resource));
        }
        self.preload()
    }

    /// Which of the standby shelf is lined up in the preview, while no
    /// step is selected: where the arrows are, under the steps.
    pub(crate) fn standby_lined_up(&self) -> Option<usize> {
        if self.selected.is_some() {
            return None;
        }
        let preview = self.stage.preview.as_ref()?;
        self.engine.0.edit_plan(|plan| {
            plan.standby
                .iter()
                .position(|r| r.shows_same(&preview.resource))
        })
    }

    /// The config as the open plan needs it indexed: its own folders
    /// too, and only its Bibles.
    pub(crate) fn library_config(&self, needs: &library::PlanNeeds) -> Config {
        let file = self.config_status.path();
        let dir = file.parent().unwrap_or(std::path::Path::new("."));
        needs.apply(self.config.clone(), dir, self.home.as_deref())
    }

    /// Gives the library what the open plan needs when that isn't what it
    /// has: another plan was opened, or its folders or Bibles were edited.
    /// The index is built again, so only on a change.
    pub(crate) fn sync_library(&mut self) {
        let needs = self.engine.0.edit_plan(|plan| library::PlanNeeds::of(plan));
        if needs != self.plan_needs {
            log(format!(
                "library: the plan has {} folders of its own and {}",
                needs.folders.len(),
                match needs.bibles.len() {
                    0 => "every Bible".to_string(),
                    n => format!("{n} of the Bibles"),
                }
            ));
            self.library.0.apply(self.library_config(&needs));
            self.plan_needs = needs;
        }
    }

    pub(crate) fn preload(&mut self) -> Task<Message> {
        // Every change of plan comes through here.
        self.sync_library();
        let plan = self.engine.0.plan();
        let shown = plan.steps().iter().filter_map(|step| match &step.action {
            Action::Show { resource } => Some(resource),
            _ => None,
        });
        // What's on standby must be as ready as the steps. With yt-dlp, the
        // plan's videos are downloaded; one shown outside it is streamed.
        let planned: Vec<YoutubeVideo> = shown
            .chain(&plan.standby)
            .filter_map(YoutubeVideo::of)
            .collect();
        // Only with yt-dlp first: YouTube's own player downloads nothing.
        if self.config.youtube == config::YoutubeMode::YtDlpFirst {
            for video in &planned {
                self.downloads.0.fetch(video);
            }
        }
        // What the cache has newer than the plan goes in first, and is not
        // asked for again.
        let now = yt_titles::now();
        let mut plan = plan;
        if self.titles.overlay(&mut plan, now) {
            let titles = self.titles.clone();
            self.engine
                .0
                .amend_plan(move |plan| titles.overlay(plan, now));
        }
        self.titles.ask(yt_titles::due(&plan, now, true));
        self.media.set_youtube(self.config.youtube);
        self.media.plan_videos(
            planned.into_iter().map(|video| video.id).collect(),
            !self.config.always_download,
        );
        let preview = self.stage.preview.as_ref().map(|s| (*s.resource).clone());
        let next = self.engine.0.up_next().and_then(|step| match step.action {
            Action::Show { resource } => Some(resource),
            _ => None,
        });
        // The plan's pictures and pages stay loaded while it's open: the
        // shelf first, which is shown without warning, then the steps.
        let stills = plan
            .standby
            .iter()
            .cloned()
            .chain(plan.steps().iter().flat_map(|step| {
                // What it shows, a picture shown in its place, and what it
                // lays out with it.
                let own = match &step.action {
                    Action::Show { resource } => Some(resource.clone()),
                    _ => None,
                };
                let instead = match &step.picture {
                    lantern_engine::Picture::File(picture) => Some(picture.clone()),
                    _ => None,
                };
                let second = step
                    .layout
                    .second()
                    .filter(|second| second.location.as_text().is_none())
                    .cloned();
                [own, instead, second].into_iter().flatten()
            }));
        let keep = self
            .media
            .keep(stills)
            .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
        let upcoming = self
            .media
            .preload(preview.into_iter().chain(next))
            .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
        // The pages around the one on stage, and the first of what's next.
        Task::batch([keep, upcoming, self.ready_pages()])
    }
}
