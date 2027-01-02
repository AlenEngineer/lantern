//! The Lantern desktop app: the operator's dashboard and the audience's
//! stage, two webviews over the engine.

#![forbid(unsafe_code)]

mod commands;
mod config;
mod desktop;
mod guarded;
mod ipc;
mod media;
mod plans;
mod remote;
mod snapshot;
mod sources;
mod state;

use std::io::Write;
use std::sync::OnceLock;
use std::time::Instant;

use tauri::{Manager, WindowEvent};

use crate::state::AppState;

/// A line in the log, on stderr, with the seconds since start.
/// `scripts/isolated.sh` reads it to prove a run stayed off the desktop.
pub(crate) fn log(message: impl AsRef<str>) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    let _ = writeln!(std::io::stderr(), "[{elapsed:8.3}] {}", message.as_ref());
}

/// What writing a file of the user's asks for, so that no two are written
/// at once: each write finds the file as the last one left it. The app has
/// one, behind `AppState`'s `saving` lock.
#[derive(Debug, Default)]
pub(crate) struct Saving(());

/// Opens the dashboard and runs until it is closed.
pub fn run() {
    let ran = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(AppState::new(app.handle().clone()));
            app.state::<AppState>().start();
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("dashboard", WindowEvent::CloseRequested { api, .. }) => {
                if !window.app_handle().state::<AppState>().may_close() {
                    api.prevent_close();
                }
            }
            // The stage window may still be open: closing the dashboard
            // ends the app either way.
            ("dashboard", WindowEvent::Destroyed) => {
                let app = window.app_handle();
                app.state::<AppState>().retry_devices();
                app.exit(0);
            }
            // Closed from outside: the dashboard's toggle follows.
            ("stage", WindowEvent::Destroyed) => window
                .app_handle()
                .state::<AppState>()
                .stage_window_closed(),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_stage,
            commands::set_mode,
            commands::next,
            commands::prev,
            commands::take,
            commands::cue_step,
            commands::cue_resource,
            commands::play_now,
            commands::return_to_plan,
            commands::set_cover,
            commands::undo,
            commands::end_show,
            commands::keep_show_as_plan,
            commands::go_frame,
            commands::media_control,
            commands::report_media,
            commands::queue_add,
            commands::queue_remove,
            commands::queue_move,
            commands::spare_add,
            commands::spare_remove,
            commands::list_plans,
            commands::open_plan,
            commands::new_plan,
            commands::plan_add_step,
            commands::plan_remove_step,
            commands::plan_move_step,
            commands::set_section,
            commands::plan_add_section,
            commands::plan_add_text,
            commands::plan_edit_text,
            commands::plan_add_clock,
            commands::plan_edit_clock,
            commands::set_step_advance,
            commands::set_step_sound,
            commands::set_look,
            commands::list_folder_files,
            commands::list_audio_files,
            commands::search,
            commands::folder_tree,
            commands::set_quick_settings,
            commands::set_overlays,
            commands::set_stage_window,
            commands::get_config,
            commands::save_config,
            commands::renew_remote_code,
            commands::remove_remote_device,
            commands::set_remote_device_role,
            commands::pick_folder,
            commands::pick_file,
        ])
        .run(tauri::generate_context!());
    if let Err(err) = ran {
        log(format!("lantern: the window system failed: {err}"));
        std::process::exit(1);
    }
}
