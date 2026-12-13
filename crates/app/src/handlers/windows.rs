//! The dashboard and stage windows: opening, closing, resizing, the panes'
//! seams, and the screens the stage goes on.

use std::time::{Duration, Instant};

use iced::{Task, window};

use crate::handlers::pointer::DOUBLE_CLICK;
use crate::output::outputs;
use crate::windows::{Role, WindowMsg};
use crate::{App, Message, STAGE_APP_ID, log, mode, platform};

impl App {
    pub(crate) fn handle_window(&mut self, message: WindowMsg) -> Task<Message> {
        match message {
            WindowMsg::ResizePane(side) => {
                let now = Instant::now();
                let double = self.windows.seam_pressed.take().is_some_and(|(last, at)| {
                    last == side && now.duration_since(at) < DOUBLE_CLICK
                });
                if double {
                    // Back to sizing itself for the window.
                    self.drag_side(side, None);
                    self.keep_layout();
                } else {
                    self.windows.seam_pressed = Some((side, now));
                    self.windows.resizing = Some(side);
                }
            }
            WindowMsg::CheckOutputs => self.check_outputs(),
            // Closing the dashboard ends Lantern, and with it the use of
            // the projector and changes to the plan that couldn't be saved:
            // with either, it is asked twice.
            WindowMsg::CloseAsked(window) if self.windows.role(window) == Role::Dashboard => {
                let showing = self.projector_in_use();
                let sure = self
                    .windows
                    .quitting
                    .is_some_and(|asked| asked.elapsed() < SURE_QUIT);
                // Saved here only to know whether to ask; once sure,
                // `leave` saves what it can on the way out.
                // A name still being typed is kept, as Enter would.
                self.plan_files.plans.submit_name(&self.engine.0);
                let unsaved = !sure && !self.plan_files.plans.flush(&self.engine.0);
                if unsaved {
                    self.windows.quitting = Some(Instant::now());
                    self.refuse(
                        "the plan's changes couldn't be saved: close again to quit without them",
                    );
                    log("the dashboard was asked to close with the plan unsaved: asking again");
                } else if showing && !sure {
                    self.windows.quitting = Some(Instant::now());
                    self.refuse("close again to quit");
                    log("the dashboard was asked to close with the projector in use: asking again");
                } else {
                    log("the dashboard closed, exiting");
                    return self.leave();
                }
            }
            WindowMsg::CloseAsked(window) => return window::close(window),
            // The dashboard closing ends Lantern. The stage closing ends
            // only the stage: closed from outside, it stays closed until
            // it is opened again, like one closed by hand.
            WindowMsg::Placed(window, at) => {
                if self.windows.role(window) == Role::Stage {
                    self.media
                        .set_stage_seen(Some((at.x as i32 + 1, at.y as i32 + 1)));
                }
            }
            WindowMsg::Closed(window) if self.windows.role(window) == Role::Dashboard => {
                log("the dashboard closed, exiting");
                return self.leave();
            }
            WindowMsg::Closed(window) => {
                if self.windows.role(window) == Role::Stage {
                    log("stage: the window was closed");
                    self.windows.stage = None;
                    self.media.set_stage_open(false);
                    self.windows.stage_wish = Some(false);
                }
            }
            WindowMsg::Resized(window, size) => match self.windows.role(window) {
                Role::Dashboard => {
                    self.windows.dashboard_open = true;
                    self.windows.dashboard_size = size;
                }
                Role::Stage => {
                    if self.slides.set_stage(size) {
                        self.report_slides();
                    }
                }
                Role::Stray => {}
            },
            // Closed before it was there, a window still opens: closing
            // can't reach one that isn't there yet. Once it is, it goes.
            WindowMsg::Opened(window) => {
                if self.windows.role(window) == Role::Stray {
                    log("stage: a window no longer wanted opened: it closes");
                    return window::close(window);
                }
            }
        }
        Task::none()
    }

    /// Writes the settings to the config file and applies them: the library
    /// swaps its sources and the colours follow the new file. What happened
    /// shows under the settings.
    /// Looks at the screens: decides where the stage goes with those
    /// connected, remembers a stage moved by hand, and moves the stage to
    /// its screen when it first appears, when its screen changes, or when
    /// that screen is plugged in.
    pub(crate) fn check_outputs(&mut self) {
        let (Ok(connected), Ok(stage)) = (outputs::list(), outputs::stage_on()) else {
            return;
        };
        let setup = outputs::setup(&connected);
        if setup != self.windows.setup {
            log(format!("outputs: connected: {setup}"));
            // Other screens: what was done by hand was for the old ones.
            self.windows.stage_wish = None;
            self.windows.stage_seen_on = None;
            self.windows.setup = setup;
        }
        // Seen on one screen and now on another, with nothing here having
        // moved it: the operator did, and that is where it goes from now
        // on with these screens.
        if let (Some(before), Some(now)) = (&self.windows.stage_seen_on, &stage)
            && before != now
            && let Some(screen) = connected.iter().find(|output| &output.name == now)
        {
            log(format!("outputs: the stage was moved to {now}: remembered"));
            if let Err(err) = self.windows.screens.keep(&self.windows.setup, screen.id()) {
                log(format!("outputs: can't remember it: {err}"));
            }
        }
        self.windows.stage_seen_on = stage.clone();
        self.media.set_web_at(outputs::stage_point().ok().flatten());
        let remembered = self.windows.screens.of(&self.windows.setup);
        let dashboard = outputs::dashboard_on().ok().flatten();
        let place = outputs::choose(
            &connected,
            self.config.stage_output.as_deref(),
            remembered.as_deref(),
            dashboard.as_deref(),
        );
        if self.windows.place.as_ref() != Some(&place) {
            log(format!("outputs: the stage goes {place:?}"));
        }
        let wanted = place.output().map(str::to_string);
        self.windows.stage_screen = outputs::stage_screen(&connected, Some(&place));
        self.windows.place = Some(place);
        let names = connected.into_iter().map(|o| o.name);
        if self
            .windows
            .output_watch
            .check(names, wanted.as_deref(), stage.is_some())
            && let Some(output) = wanted.as_deref()
            && stage.as_deref() != Some(output)
        {
            move_stage(output);
            // Moved from here: the next look is not a move by hand.
            self.windows.stage_seen_on = None;
        }
    }

    /// Asks of the desktop what the moment needs. The screens stay on
    /// while the projector is in use: a still slide through a sermon, or
    /// the empty stage after it, is no reason to turn them off or lock
    /// them. Notifications wait for the length of a show of a plan and
    /// while the stage is up in front of the room: a popup there is in
    /// front of everyone.
    pub(crate) fn sync_desktop(&mut self) {
        // Closing, with the service still running: what was taken back
        // is not asked for again.
        if self.windows.leaving {
            return;
        }
        let awake = !self.config.no_keep_awake && self.projector_in_use();
        self.windows.desktop.keep_awake(awake);
        let quiet = self.plays_a_plan() || self.stage_up();
        if self.windows.desktop.keep_quiet(quiet) {
            let command = match quiet {
                true => &self.config.on_service_start,
                false => &self.config.on_service_end,
            };
            if let Some(command) = command {
                self.windows.desktop.run(command);
            }
        }
    }

    /// Whether the projector is in use: a show of a plan runs, something
    /// is on stage, or the stage is up in front of the room. Quitting then
    /// is asked twice, and the screens are kept on.
    pub(crate) fn projector_in_use(&self) -> bool {
        self.plays_a_plan() || self.stage.program.is_some() || self.stage_up()
    }

    /// Whether the stage window is up in front of the room: open in Show,
    /// or left open after a show played a plan in it or put something on
    /// it, until it closes. A stage open while planning that no show has
    /// used, as a preferred screen opens it, is not: nobody is watching.
    pub(crate) fn stage_up(&self) -> bool {
        self.windows.stage.is_some()
            && (self.service.mode == mode::Mode::Show
                || self.windows.stage == self.windows.stage_used)
    }

    /// Lantern is closing: the plan's last changes are saved, and what a
    /// running service asked of the desktop by a command is taken back by
    /// its other command. What was asked over the bus ends with the
    /// connection. Changes that can't be saved were asked about when the
    /// dashboard was asked to close; closed without asking, they are lost
    /// and the log says so.
    pub(crate) fn leave(&mut self) -> Task<Message> {
        self.windows.leaving = true;
        // A name still being typed is kept, as Enter would.
        self.plan_files.plans.submit_name(&self.engine.0);
        // A show with no plan ends with Lantern: only a show of a plan cut
        // short is picked up at the next start. What it grew and nobody
        // kept goes with it, as it always has (Keep it as a plan, Ctrl+S,
        // keeps it): let go in its log, so it isn't asked about from then
        // on.
        if self.unplanned() {
            let show = self.engine.0.show();
            self.engine.0.end_show();
            if show.has_unanswered_changes()
                && let Err(err) = self
                    .engine
                    .0
                    .answer_show(show.id(), lantern_engine::Answer::LetGo)
            {
                log(format!(
                    "mode: the show left wasn't let go in its log: {err}"
                ));
            }
        }
        if !self.plan_files.plans.flush(&self.engine.0) {
            log("plans: the plan's last changes couldn't be saved on closing");
        }
        self.windows.desktop.keep_awake(false);
        if self.windows.desktop.keep_quiet(false)
            && let Some(command) = &self.config.on_service_end
        {
            self.windows.desktop.run_last(command);
        }
        iced::exit()
    }

    /// Opens or closes the stage window to match the mode: it opens with
    /// a service or in Live, and an open stage stays open, whatever the
    /// mode becomes, until it is closed by hand or Lantern quits, so the
    /// projector never drops to the desktop as a service ends. What the
    /// operator did by hand holds until the mode changes. Notes the stage
    /// a show has used, for [`stage_up`](Self::stage_up).
    pub(crate) fn sync_stage(&mut self) -> Task<Message> {
        if self.service.mode != self.windows.stage_mode {
            self.windows.stage_mode = self.service.mode;
            self.windows.stage_wish = self.windows.stage.is_some().then_some(true);
            self.windows.stage_lost = false;
        }
        let wanted = self.windows.stage_wish.unwrap_or(self.stage_expected());
        let task = match (wanted, self.windows.stage) {
            (true, None) => {
                // The dashboard is mapped first: on a single monitor,
                // Hyprland drops a fullscreen window back to tiled when
                // another window maps on its workspace. Then the keyboard
                // goes back to the dashboard.
                if outputs::supported() {
                    let output = self.windows.place.as_ref().and_then(outputs::Place::output);
                    if let Err(why) = outputs::aim_stage(output) {
                        log(format!("outputs: can't aim the stage: {why}"));
                    }
                }
                let (stage, open) = window::open(window::Settings {
                    fullscreen: true,
                    decorations: false,
                    platform_specific: platform(STAGE_APP_ID),
                    ..window::Settings::default()
                });
                self.windows.stage = Some(stage);
                self.windows.stage_lost = false;
                self.media.set_stage_open(true);
                log("stage: the window opens");
                // Once it is there, it is put on its screen at once, not
                // at the next look round.
                open.map(|stage| Message::Window(WindowMsg::Opened(stage)))
                    .chain(window::gain_focus(self.windows.dashboard))
                    .chain(
                        window::size(stage)
                            .map(move |size| Message::Window(WindowMsg::Resized(stage, size))),
                    )
                    .chain(Task::done(Message::Window(WindowMsg::CheckOutputs)))
            }
            (false, Some(stage)) => {
                self.windows.stage = None;
                self.media.set_stage_open(false);
                // Closed because its screen went, mid-service: that is
                // worth an alarm, where closing it for planning is not.
                self.windows.stage_lost =
                    self.windows.stage_wish.is_none() && self.service.mode != mode::Mode::Plan;
                log("stage: the window closes");
                window::close(stage)
            }
            _ => Task::none(),
        };
        // Once a show plays a plan in the stage or puts something on it,
        // the room is watching it, until it closes.
        if let Some(stage) = self.windows.stage
            && (self.plays_a_plan() || self.stage.program.is_some())
        {
            self.windows.stage_used = Some(stage);
        }
        task
    }

    /// Whether the stage window should be open, by the mode and the
    /// screens: on the preferred screen whenever that is connected; on
    /// another screen in Show; and not at all with nowhere to put it.
    /// Where the screens can't be listed, the stage may be the only
    /// screen, so it opens for a plan played or once something is shown,
    /// never just because Lantern opened in Show; once open it stays, as
    /// a show ends or the stage is cleared.
    pub(crate) fn stage_expected(&self) -> bool {
        let showing = self.service.mode != mode::Mode::Plan;
        match &self.windows.place {
            Some(outputs::Place::Preferred(_)) => true,
            Some(outputs::Place::Remembered(_) | outputs::Place::Spare(_)) => showing,
            Some(outputs::Place::Nowhere) => false,
            None => {
                self.plays_a_plan()
                    || (showing && (self.stage.program.is_some() || self.windows.stage.is_some()))
            }
        }
    }

    /// Has the desktop blur behind the dashboard, or not, as the settings
    /// say: the switch as it stands while they're open, else as saved.
    /// Only on a change, and only where the desktop can be told (a
    /// window asks for blur itself when it opens, which is enough on
    /// the others that can).
    pub(crate) fn sync_blur(&mut self) {
        if !self.windows.dashboard_open || !outputs::supported() {
            return;
        }
        let wanted = match &self.settings {
            Some(draft) => draft.blur,
            None => !self.config.no_blur,
        };
        // Blurred is how a window starts: nothing to say until it isn't.
        if self.windows.blur_told.unwrap_or(true) == wanted {
            return;
        }
        match outputs::blur_dashboard(wanted) {
            Ok(true) => self.windows.blur_told = Some(wanted),
            Ok(false) => {}
            Err(err) => {
                log(format!("blur: {err}"));
                // Not asked again on every message.
                self.windows.blur_told = Some(wanted);
            }
        }
    }

    /// Keeps the side panes' widths for the next start.
    pub(crate) fn keep_layout(&self) {
        let kept = self
            .plan_files
            .plans
            .store()
            .set_layout(&self.windows.dragged);
        if let Err(err) = kept {
            log(format!("layout: {err}"));
        }
    }
}

/// How long a close of the dashboard, asked for mid-service, waits to be
/// asked again.
pub(crate) const SURE_QUIT: Duration = Duration::from_secs(4);

/// Puts the stage on `output` and logs where it ended up, read back from
/// the compositor.
pub(crate) fn move_stage(output: &str) {
    match outputs::put_stage_on(output).and_then(|()| outputs::stage_on()) {
        Ok(on) => log(format!(
            "outputs: asked for {output}, the stage is on {}",
            on.as_deref().unwrap_or("no screen yet")
        )),
        Err(why) => log(format!("outputs: can't put the stage on {output}: {why}")),
    }
}
