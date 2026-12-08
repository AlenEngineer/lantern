//! Listening to a sound while planning, apart from the stage.
//!
//! The operator hears a sound file of the library, or a step's, before
//! putting it in the plan: on a player of its own, which the stage
//! (`Showman`, its program and preview) never knows of. Nothing it does
//! reaches the stage's state, and nothing of the stage's reaches it.
//!
//! It is for planning only. It stops the moment a service starts or Live
//! is entered, and whenever the stage plays a sound of its own
//! ([`App::sync_audition`](crate::App::sync_audition)).

use std::path::{Path, PathBuf};

use gstreamer as gst;
use gstreamer::prelude::*;
use lantern_engine::Resource;

use crate::library::lengths::measured_file;

/// What the library and the preview ask of the audition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuditionMsg {
    /// Plays this file, or stops it when it is what plays.
    Toggle(PathBuf),
}

/// The audition: what plays, on its player, if anything.
#[derive(Default)]
pub(crate) struct Audition {
    playing: Option<(PathBuf, Option<gst::Element>)>,
}

/// The file `resource` would be auditioned from: a sound or a video file
/// on disk. A video is heard, not seen.
pub(crate) fn auditionable(resource: &Resource) -> Option<PathBuf> {
    measured_file(resource)
}

impl Audition {
    /// The file playing, if any.
    pub(crate) fn playing(&self) -> Option<&Path> {
        self.playing.as_ref().map(|(path, _)| path.as_path())
    }

    /// Plays `path` from its start, in place of whatever played.
    pub(crate) fn play(&mut self, path: &Path) -> Result<(), String> {
        self.stop();
        let player = player(path)?;
        self.playing = Some((path.to_path_buf(), Some(player)));
        Ok(())
    }

    /// Plays `path`, or stops it when it is what plays.
    pub(crate) fn toggle(&mut self, path: &Path) -> Result<(), String> {
        if self.playing() == Some(path) {
            self.stop();
            return Ok(());
        }
        self.play(path)
    }

    /// Stops whatever plays. Returns whether something did.
    pub(crate) fn stop(&mut self) -> bool {
        let Some((_, player)) = self.playing.take() else {
            return false;
        };
        if let Some(player) = player {
            let _ = player.set_state(gst::State::Null);
        }
        true
    }

    /// Stops once what plays has ended or failed. Returns why it failed.
    pub(crate) fn poll(&mut self) -> Option<String> {
        let bus = self.playing.as_ref()?.1.as_ref()?.bus()?;
        let mut failed = None;
        let mut over = false;
        while let Some(message) = bus.pop() {
            match message.view() {
                gst::MessageView::Eos(_) => over = true,
                gst::MessageView::Error(error) => {
                    over = true;
                    failed = Some(error.error().to_string());
                }
                _ => {}
            }
        }
        if over {
            self.stop();
        }
        failed
    }

    /// As if `path` played, with no player: for tests, where there may be
    /// no sound to play it on.
    #[cfg(test)]
    pub(crate) fn pretend(&mut self, path: &Path) {
        self.stop();
        self.playing = Some((path.to_path_buf(), None));
    }
}

impl Drop for Audition {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A `playbin` playing `path`'s sound to the usual output, its picture
/// going nowhere. Never muted through its output: the sound server would
/// remember that for the stage's next stream.
fn player(path: &Path) -> Result<gst::Element, String> {
    gst::init().map_err(|e| e.to_string())?;
    let uri = url::Url::from_file_path(path).map_err(|()| "not a file path".to_string())?;
    let nowhere = gst::ElementFactory::make("fakesink")
        .build()
        .map_err(|e| e.to_string())?;
    let player = gst::ElementFactory::make("playbin")
        .name("lantern-audition")
        .property("uri", uri.as_str())
        .property("video-sink", nowhere)
        .build()
        .map_err(|e| e.to_string())?;
    player
        .set_state(gst::State::Playing)
        .map_err(|e| format!("can't play: {e}"))?;
    Ok(player)
}
