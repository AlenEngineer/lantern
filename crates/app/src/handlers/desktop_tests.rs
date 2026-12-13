//! What is held from the desktop while the stage is up in front of the
//! room, through the app: the screens kept on, notifications held, a close
//! of the dashboard asked twice, and the commands the config names for it.

use super::tests::{booted, end, feed, settle, started, with_projector};
use crate::keys::Op;
use crate::mode::{Mode, ModeMsg};
use crate::output::outputs::Place;
use crate::{App, Message};

/// What is held from the desktop: notifications, and the screens on.
fn held(app: &App) -> (bool, bool) {
    (app.windows.desktop.quiet(), app.windows.desktop.awake())
}

/// F7, as a hand would press it: the stage opens, or closes.
fn f7(app: &mut App) {
    let _ = app.update(Message::Key {
        op: Op::Stage,
        waits: crate::keys::Waits::No,
    });
}

/// Whether one close of the dashboard quits, rather than asking again.
fn one_close_quits(app: &mut App) -> bool {
    let dashboard = app.windows.dashboard;
    let _ = app.update(Message::Window(crate::windows::WindowMsg::CloseAsked(
        dashboard,
    )));
    app.windows.leaving
}

#[test]
fn the_stage_left_up_after_a_service_is_in_front_of_the_room_until_it_is_closed() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    assert_eq!(held(&app), (false, false), "planning, no stage");
    started(&mut app);
    assert_eq!(held(&app), (true, true), "a service");
    // End: Lantern goes on in Show with no plan, the stage up and empty.
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    feed(&mut app);
    settle(&mut app);
    assert!(app.windows.stage.is_some() && app.stage.program.is_none());
    assert_eq!(
        (held(&app), one_close_quits(&mut app)),
        ((true, true), false),
        "after End: notifications wait, the screens stay on, one close asks again"
    );
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert_eq!(held(&app), (true, true), "planning, its stage still up");
    // Closing it is asked twice, as in a show.
    for _ in 0..2 {
        f7(&mut app);
    }
    assert_eq!(
        (app.windows.stage, held(&app)),
        (None, (false, false)),
        "the stage closed by hand"
    );
    // Opened again while planning, it is a stage no show has used.
    f7(&mut app);
    assert!(app.windows.stage.is_some());
    assert_eq!(
        held(&app),
        (false, false),
        "opened again while planning, nobody is watching it"
    );
}

/// The screens changed, as [`App::check_outputs`] finds: what was done
/// by hand for the old ones is forgotten, and the stage goes to `place`.
fn screens_changed(app: &mut App, place: Place) {
    app.windows.stage_wish = None;
    app.windows.place = Some(place);
    settle(app);
}

#[test]
fn a_stage_that_comes_back_with_its_screen_is_still_in_front_of_the_room() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    let projector = Place::Preferred("HDMI-A-1".into());
    app.windows.place = Some(projector.clone());
    started(&mut app);
    end(&mut app);
    assert_eq!(held(&app), (true, true), "planning, its stage up");
    // The projector drops out and comes back: Lantern closes the stage,
    // then opens it again on its screen.
    screens_changed(&mut app, Place::Nowhere);
    assert!(app.windows.stage.is_none());
    screens_changed(&mut app, projector);
    assert!(app.windows.stage.is_some());
    assert_eq!(
        (held(&app), one_close_quits(&mut app)),
        ((true, true), false),
        "back on its screen, it is the room's stage still"
    );
}

#[test]
fn a_stage_no_show_has_used_is_not_in_front_of_the_room_while_planning() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    // The preferred screen is connected: the stage is up from the start.
    app.windows.place = Some(Place::Preferred("HDMI-A-1".into()));
    settle(&mut app);
    assert!(app.windows.stage.is_some());
    assert!(app.windows.desktop.quiet(), "in Show it is");
    // Planning on a weekday, with nothing ever shown on it.
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert!(
        app.windows.stage.is_some(),
        "the preferred screen keeps it up"
    );
    assert_eq!(
        (held(&app), one_close_quits(&mut app)),
        ((false, false), true),
        "nothing held for planning, and one close quits"
    );
}

/// The lines `file` holds once it holds `count`, or after ten seconds.
#[cfg(unix)]
fn lines_once(file: &std::path::Path, count: usize) -> Vec<String> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if text.lines().count() >= count || std::time::Instant::now() > until {
            return text.lines().map(str::to_string).collect();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn the_showing_commands_take_effect_in_the_order_they_were_asked_for() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    let said = home.path().join("said");
    // The end command is the slower: run side by side, the start asked
    // right after it would land first, and the end would undo it.
    app.config.on_service_start = Some(format!("echo start >> '{}'", said.display()));
    app.config.on_service_end = Some(format!("sleep 0.5; echo end >> '{}'", said.display()));
    started(&mut app);
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    // F7 three times at once: closed, as asked twice in Show, then open.
    for _ in 0..3 {
        f7(&mut app);
    }
    assert!(app.windows.desktop.quiet(), "held again, the stage up");
    assert_eq!(lines_once(&said, 3), ["start", "end", "start"]);
}

/// Where the quitting test's Lantern keeps its home, set only in the
/// process the test runs it in.
#[cfg(unix)]
const QUITS_IN: &str = "LANTERN_TEST_QUITS_IN";
/// Set when that Lantern closes the stage before quitting.
#[cfg(unix)]
const STAGE_CLOSED_FIRST: &str = "LANTERN_TEST_STAGE_CLOSED_FIRST";

/// Lantern quitting while its start command still runs, with the end
/// command asked for before (the stage closed first) or by quitting (the
/// stage still up). Its process then ends as the binary's does, and the
/// threads that run commands end with it.
#[cfg(unix)]
fn quit_while_the_start_command_runs(home: &std::path::Path, stage_closed_first: bool) -> ! {
    let mut app = with_projector(home);
    let said = home.join("said");
    app.config.on_service_start = Some(format!("sleep 2; echo start >> '{}'", said.display()));
    app.config.on_service_end = Some(format!("echo end >> '{}'", said.display()));
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
    assert!(app.windows.desktop.quiet(), "the stage is up: start runs");
    if stage_closed_first {
        for _ in 0..2 {
            f7(&mut app);
        }
        assert!(!app.windows.desktop.quiet(), "closed: end waits its turn");
    } else {
        assert!(!one_close_quits(&mut app), "the stage up: asked again");
    }
    let quitting = std::time::Instant::now();
    assert!(one_close_quits(&mut app));
    assert!(
        quitting.elapsed() < std::time::Duration::from_secs(1),
        "the windows waited {:?} to go",
        quitting.elapsed()
    );
    drop(app);
    let _ = crate::ended(Ok(()));
    std::process::exit(0)
}

#[cfg(unix)]
#[test]
fn quitting_with_the_start_command_running_goes_at_once_and_still_runs_the_end_command() {
    if let Some(home) = std::env::var_os(QUITS_IN) {
        let stage_closed_first = std::env::var_os(STAGE_CLOSED_FIRST).is_some();
        quit_while_the_start_command_runs(std::path::Path::new(&home), stage_closed_first);
    }
    let (_, here) = module_path!().split_once("::").unwrap();
    let name = format!(
        "{here}::quitting_with_the_start_command_running_goes_at_once_and_still_runs_the_end_command"
    );
    for stage_closed_first in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let mut lantern = std::process::Command::new(std::env::current_exe().unwrap());
        lantern.args(["--exact", &name]).env(QUITS_IN, home.path());
        if stage_closed_first {
            lantern.env(STAGE_CLOSED_FIRST, "1");
        }
        let ran = lantern.output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success(),
            "stage closed first: {stage_closed_first}\n{said}"
        );
        assert_eq!(
            lines_once(&home.path().join("said"), 2),
            ["start", "end"],
            "stage closed first: {stage_closed_first}"
        );
    }
}
