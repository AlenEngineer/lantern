//! What Lantern asks of the desktop while it is showing: not to turn the
//! screens off, and not to put notifications over the service.
//!
//! Both are asked over the session bus and held by the connection, so a
//! Lantern that dies lets go of them: the screens' by
//! `org.freedesktop.ScreenSaver`, the notifications' by the `Inhibit` that
//! KDE added to `org.freedesktop.Notifications`. A desktop without one
//! says so once in the log and nothing else happens. For notification
//! daemons without `Inhibit`, the config names a command to run as
//! showing starts and one as it ends, run one after the other.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::config::Config;

/// Something held from the desktop while Lantern needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// The screens stay on.
    Awake,
    /// Notifications wait.
    Quiet,
}

/// What is held now, the thread that asks for it, and the commands the
/// config names for it. Asking never waits on the bus or on a command:
/// the dashboard goes on while the desktop answers.
#[derive(Default)]
pub struct Desktop {
    awake: bool,
    quiet: bool,
    to: Option<Sender<(Ask, bool)>>,
    commands: Commands,
}

/// How long a command waits for the one asked for before it to end. One
/// that sets something and returns takes a moment; one that goes on (a
/// recorder started with the service) lets the next one go after this.
const TURN: Duration = Duration::from_secs(5);

impl Desktop {
    /// The screens stay on while `awake`.
    pub fn keep_awake(&mut self, awake: bool) {
        if awake != self.awake {
            self.awake = awake;
            self.send(Ask::Awake, awake);
        }
    }

    /// Notifications wait while `quiet`. As that changes, the command
    /// `config` names for it runs: `on_service_start` as they start to
    /// wait, `on_service_end` as they are let go.
    pub fn keep_quiet(&mut self, quiet: bool, config: &Config) {
        if quiet == self.quiet {
            return;
        }
        self.quiet = quiet;
        self.send(Ask::Quiet, quiet);
        let command = match quiet {
            true => &config.on_service_start,
            false => &config.on_service_end,
        };
        if let Some(command) = command {
            self.commands.run(command);
        }
    }

    /// Whether notifications are held now.
    #[cfg(test)]
    pub fn quiet(&self) -> bool {
        self.quiet
    }

    /// Whether the screens are held on now.
    #[cfg(test)]
    pub fn awake(&self) -> bool {
        self.awake
    }

    fn send(&mut self, ask: Ask, hold: bool) {
        // A test that starts a service would otherwise hold the screens
        // of whoever runs it.
        if cfg!(test) {
            return;
        }
        let to = self.to.get_or_insert_with(bus::start);
        let _ = to.send((ask, hold));
    }
}

/// The commands the config names, each run in a shell (`sh`, or `cmd` on
/// Windows) once the one asked for before it has ended, or after
/// [`TURN`]: run side by side, an end and a start asked a moment apart
/// could land in either order, and the one asked for last is the one that
/// must hold. Only Lantern's process waits for them, as it ends, and only
/// for them to start ([`wait_for_commands`]).
#[derive(Default)]
struct Commands {
    /// Hangs up once the command asked for last has ended.
    ran: Option<Receiver<()>>,
}

impl Commands {
    fn run(&mut self, command: &str) {
        let before = self.ran.take();
        let (done, ran) = mpsc::channel::<()>();
        self.ran = Some(ran);
        let unstarted = unstarted();
        let command = command.to_owned();
        std::thread::spawn(move || {
            if let Some(before) = before {
                // Nothing is sent: the channel hangs up as that command ends.
                let _ = before.recv_timeout(TURN);
            }
            let child = start(&command);
            drop(unstarted);
            if let Some(mut child) = child
                && let Ok(status) = child.wait()
                && !status.success()
            {
                crate::log(format!("desktop: the command ended with {status}"));
            }
            // Hung up here, not as `run` returns: the next one goes on.
            drop(done);
        });
    }
}

/// Hangs up once every command asked for has started: until it starts, a
/// command's thread holds a sender of it. Those threads end with Lantern's
/// process, which waits for this as it ends.
static STARTED: Mutex<Option<(Sender<()>, Receiver<()>)>> = Mutex::new(None);

/// A sender of [`STARTED`], for a command to hold until it starts.
fn unstarted() -> Sender<()> {
    let mut started = STARTED.lock().unwrap_or_else(PoisonError::into_inner);
    started.get_or_insert_with(mpsc::channel).0.clone()
}

/// Waits for every command asked for to start, each in its turn: Lantern's
/// last act, once its windows are gone. Started, a command goes on after
/// Lantern; one still waiting its turn would end with it.
pub fn wait_for_commands() {
    let started = STARTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some((kept, started)) = started {
        drop(kept);
        // Nothing is sent: it hangs up as the last of them starts.
        let _ = started.recv();
    }
}

/// Starts `command` in a shell.
fn start(command: &str) -> Option<std::process::Child> {
    crate::log(format!("desktop: running `{command}`"));
    let (shell, flag) = match cfg!(windows) {
        true => ("cmd", "/C"),
        false => ("sh", "-c"),
    };
    match crate::media::programs::command(shell)
        .arg(flag)
        .arg(command)
        .spawn()
    {
        Ok(child) => Some(child),
        Err(error) => {
            crate::log(format!("desktop: the command did not start: {error}"));
            None
        }
    }
}

#[cfg(target_os = "linux")]
mod bus {
    use std::sync::mpsc::{self, Sender};

    use zbus::blocking::Connection;

    use super::Ask;

    const WHY_AWAKE: &str = "The projector is in use";
    const WHY_QUIET: &str = "Showing to the room";

    pub fn start() -> Sender<(Ask, bool)> {
        let (to, from) = mpsc::channel::<(Ask, bool)>();
        std::thread::spawn(move || {
            // Every outcome is logged: scripts/isolated.sh proves a run stayed off
            // the developer's bus by these lines.
            let bus = match Connection::session() {
                Ok(bus) => {
                    crate::log("desktop: on a session bus");
                    bus
                }
                Err(error) => {
                    crate::log(format!("desktop: no session bus: {error}"));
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
                &("Lantern", WHY_AWAKE),
            ),
            Ask::Quiet => {
                let hints = std::collections::HashMap::<&str, zbus::zvariant::Value<'_>>::new();
                bus.call_method(
                    Some(name),
                    path,
                    Some(name),
                    "Inhibit",
                    &("lantern", WHY_QUIET, hints),
                )
            }
        };
        match reply.and_then(|reply| reply.body().deserialize::<u32>()) {
            Ok(cookie) => {
                crate::log(format!("desktop: {ask:?} is held"));
                Some(cookie)
            }
            // A notification service without `Inhibit` lands here: the
            // config's commands are the way for those.
            Err(error) => {
                crate::log(format!("desktop: {ask:?} can't be held here: {error}"));
                None
            }
        }
    }

    fn release(bus: &Connection, ask: Ask, cookie: u32) {
        let (name, path) = service(ask);
        match bus.call_method(Some(name), path, Some(name), "UnInhibit", &(cookie,)) {
            Ok(_) => crate::log(format!("desktop: {ask:?} is let go")),
            Err(error) => crate::log(format!("desktop: {ask:?} was not let go: {error}")),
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
