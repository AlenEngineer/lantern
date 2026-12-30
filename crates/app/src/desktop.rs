//! What Lantern asks of the desktop while it is showing: not to turn the
//! screens off, not to put notifications over the service, and the stage
//! on the projector's screen.
//!
//! Screens and notifications are asked over the session bus
//! (`org.freedesktop.ScreenSaver`, and the `Inhibit` KDE added to
//! `org.freedesktop.Notifications`) and held by the connection, so a
//! Lantern that dies lets go of them. With no session bus nothing is
//! asked, and the log says so: `scripts/isolated.sh` proves a run stayed
//! off the developer's bus by these lines. For a notification daemon
//! without `Inhibit`, the config's `on_service_start` and `on_service_end`
//! commands run as showing starts and ends.
//!
//! This crate's unit tests reach none of it: the bus, the commands and
//! Hyprland are each skipped in a test build.

use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use crate::log;

/// Something held from the desktop while Lantern needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// The screens stay on.
    Awake,
    /// Notifications wait.
    Quiet,
}

/// What is held now. Asking never waits on the bus or on a command.
#[derive(Default)]
pub struct Desktop {
    awake: bool,
    quiet: bool,
    to: Option<Sender<(Ask, bool)>>,
}

impl Desktop {
    /// Holds the screens on and notifications back while `showing`, unless
    /// `keep_awake` is off; runs `start` or `end` as showing changes.
    pub fn showing(
        &mut self,
        showing: bool,
        keep_awake: bool,
        start: Option<&str>,
        end: Option<&str>,
    ) {
        let awake = showing && keep_awake;
        if awake != self.awake {
            self.awake = awake;
            self.send(Ask::Awake, awake);
        }
        if showing != self.quiet {
            self.quiet = showing;
            self.send(Ask::Quiet, showing);
            if let Some(command) = if showing { start } else { end } {
                run_hook(command);
            }
        }
    }

    fn send(&mut self, ask: Ask, hold: bool) {
        if cfg!(test) {
            return;
        }
        let to = self.to.get_or_insert_with(bus::start);
        let _ = to.send((ask, hold));
    }
}

/// Runs the operator's own command in a shell, without waiting for it.
fn run_hook(command: &str) {
    if cfg!(test) {
        return;
    }
    log(format!("desktop: running `{command}`"));
    let (shell, flag) = match cfg!(windows) {
        true => ("cmd", "/C"),
        false => ("sh", "-c"),
    };
    let started = Command::new(shell)
        .arg(flag)
        .arg(command)
        .stdin(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            std::thread::spawn(move || match child.wait() {
                Ok(status) if !status.success() => {
                    log(format!("desktop: the command ended with {status}"))
                }
                _ => {}
            });
        }
        Err(error) => log(format!("desktop: the command did not start: {error}")),
    }
}

/// The screens Hyprland knows, by output name, when Lantern runs under
/// Hyprland; empty anywhere else.
pub fn monitors() -> Vec<String> {
    let Some(json) = hyprctl(&["monitors", "-j"]) else {
        return Vec::new();
    };
    let listed: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap_or_default();
    listed
        .iter()
        .filter_map(|m| m.get("name")?.as_str().map(str::to_owned))
        .collect()
}

/// Moves the stage window titled `stage` to the screen `output`, if one is
/// named and plugged in, then gives the keyboard back to the dashboard, under
/// Hyprland. Elsewhere nothing happens: the compositor places the window.
///
/// Call it once the stage is on the screen: before that Hyprland has no such
/// window, and would move the one in focus, the dashboard. The keyboard goes
/// back only when the two are on two screens: on one, the stage would drop
/// out of fullscreen, and it is the one still to be moved.
pub fn settle_stage(stage: &str, output: Option<&str>) {
    if let Some(output) = output.filter(|o| monitors().iter().any(|name| name == o)) {
        let window = format!("title:^({stage})$");
        let moved = dispatch(&["focuswindow", &window])
            && dispatch(&["movewindow", &format!("mon:{output}")]);
        if !moved {
            dispatch(&[&format!(
                "hl.dsp.window.move({{ window = '{window}', monitor = '{output}' }})"
            )]);
        }
    }
    let json = hyprctl(&["clients", "-j"]).unwrap_or_default();
    let windows: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap_or_default();
    let ours = |of_stage: bool| {
        windows
            .iter()
            .find(|w| w["pid"] == std::process::id() && (w["title"] == stage) == of_stage)
    };
    let (Some(stage), Some(dashboard)) = (ours(true), ours(false)) else {
        return;
    };
    let Some(address) = dashboard["address"].as_str() else {
        return;
    };
    if stage["monitor"] == dashboard["monitor"] {
        return;
    }
    if !dispatch(&["focuswindow", &format!("address:{address}")]) {
        dispatch(&[&format!("hl.dsp.focus({{ window = 'address:{address}' }})")]);
    }
}

/// Tells Hyprland to do something; whether it did. With a config in Lua it
/// reads what it is told as Lua too, and refuses the older words.
fn dispatch(what: &[&str]) -> bool {
    let reply = hyprctl(&[&["dispatch"], what].concat());
    reply.is_some_and(|reply| reply.starts_with("ok"))
}

/// `hyprctl args`'s output, when Hyprland runs and answers.
fn hyprctl(args: &[&str]) -> Option<String> {
    if cfg!(test) {
        return None;
    }
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let output = Command::new("hyprctl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(target_os = "linux")]
mod bus {
    use std::collections::HashMap;
    use std::sync::mpsc::{self, Sender};

    use zbus::blocking::Connection;

    use super::Ask;
    use crate::log;

    /// Starts the thread that holds what is asked, if there is a session bus.
    pub fn start() -> Sender<(Ask, bool)> {
        let (to, from) = mpsc::channel::<(Ask, bool)>();
        std::thread::spawn(move || {
            let bus = match Connection::session() {
                Ok(bus) => {
                    log("desktop: on a session bus");
                    bus
                }
                Err(error) => {
                    log(format!("desktop: no session bus: {error}"));
                    return;
                }
            };
            let (mut awake, mut quiet) = (None, None);
            for (ask, hold) in from {
                let held = match ask {
                    Ask::Awake => &mut awake,
                    Ask::Quiet => &mut quiet,
                };
                match (hold, held.take()) {
                    (true, None) => *held = inhibit(&bus, ask),
                    (true, cookie) => *held = cookie,
                    (false, Some(cookie)) => release(&bus, ask, cookie),
                    (false, None) => {}
                }
            }
        });
        to
    }

    fn service(ask: Ask) -> (&'static str, &'static str) {
        match ask {
            Ask::Awake => (
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
            ),
            Ask::Quiet => (
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
            ),
        }
    }

    fn inhibit(bus: &Connection, ask: Ask) -> Option<u32> {
        let (name, path) = service(ask);
        let reply = match ask {
            Ask::Awake => bus.call_method(
                Some(name),
                path,
                Some(name),
                "Inhibit",
                &("Lantern", "The projector is in use"),
            ),
            Ask::Quiet => bus.call_method(
                Some(name),
                path,
                Some(name),
                "Inhibit",
                &(
                    "lantern",
                    "Showing to the room",
                    HashMap::<&str, zbus::zvariant::Value<'_>>::new(),
                ),
            ),
        };
        match reply.and_then(|reply| reply.body().deserialize::<u32>()) {
            Ok(cookie) => {
                log(format!("desktop: {ask:?} is held"));
                Some(cookie)
            }
            Err(error) => {
                log(format!("desktop: {ask:?} can't be held here: {error}"));
                None
            }
        }
    }

    fn release(bus: &Connection, ask: Ask, cookie: u32) {
        let (name, path) = service(ask);
        match bus.call_method(Some(name), path, Some(name), "UnInhibit", &(cookie,)) {
            Ok(_) => log(format!("desktop: {ask:?} is let go")),
            Err(error) => log(format!("desktop: {ask:?} was not let go: {error}")),
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod bus {
    use std::sync::mpsc::{self, Sender};

    use super::Ask;

    /// Nothing is asked: the messages go nowhere.
    pub fn start() -> Sender<(Ask, bool)> {
        mpsc::channel().0
    }
}
