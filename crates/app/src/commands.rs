//! The commands the web UI invokes, one per call in `ui/src/lib/ipc.ts`.
//! Each carries the call to [`AppState`], then pushes what changed.

use std::path::{Path, PathBuf};

use tauri::State;
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::config;

use crate::ipc::{
    AppSnapshot, ConfigDto, FolderTreeNode, MediaControl, MediaReport, Mode, PlanListItem,
    ShowQuickSettings, StagePayload,
};
use crate::state::AppState;

type Reply<T = ()> = Result<T, String>;

/// `done`, after pushing the windows what it changed.
fn pushed<T>(state: &AppState, done: Reply<T>) -> Reply<T> {
    state.refresh();
    done
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> AppSnapshot {
    state.snapshot_now()
}

#[tauri::command]
pub fn get_stage(state: State<'_, AppState>) -> StagePayload {
    state.stage_now()
}

#[tauri::command]
pub fn set_mode(state: State<'_, AppState>, mode: Mode) -> Reply {
    pushed(&state, state.set_mode(mode))
}

#[tauri::command]
pub fn take(state: State<'_, AppState>) -> Reply {
    pushed(&state, state.take())
}

#[tauri::command]
pub fn cue_step(state: State<'_, AppState>, step_id: u64) -> Reply {
    pushed(&state, state.cue_step(step_id))
}

#[tauri::command]
pub fn cue_resource(state: State<'_, AppState>, resource_id: String) -> Reply {
    pushed(&state, state.cue_resource(&resource_id))
}

#[tauri::command]
pub fn play_now(state: State<'_, AppState>, resource_id: String) -> Reply {
    pushed(&state, state.play_now(&resource_id))
}

#[tauri::command]
pub fn return_to_plan(state: State<'_, AppState>) -> Reply {
    pushed(&state, state.return_to_plan())
}

#[tauri::command]
pub fn set_cover(state: State<'_, AppState>, on: bool) -> Reply {
    pushed(&state, state.set_cover(on))
}

#[tauri::command]
pub fn undo(state: State<'_, AppState>) -> Reply {
    pushed(&state, state.undo())
}

#[tauri::command]
pub fn end_show(state: State<'_, AppState>) -> Reply {
    pushed(&state, state.end_show())
}

#[tauri::command]
pub fn go_frame(state: State<'_, AppState>, frame: usize) -> Reply {
    pushed(&state, state.go_frame(frame))
}

#[tauri::command]
pub fn media_control(state: State<'_, AppState>, control: MediaControl) -> Reply {
    pushed(&state, state.media_control(control))
}

#[tauri::command]
pub fn report_media(state: State<'_, AppState>, scene_id: u64, report: MediaReport) -> Reply {
    pushed(&state, state.report_media(scene_id, report))
}

#[tauri::command]
pub fn queue_add(state: State<'_, AppState>, resource_id: String) -> Reply {
    pushed(&state, state.queue_add(&resource_id))
}

#[tauri::command]
pub fn queue_remove(state: State<'_, AppState>, key: u64) -> Reply {
    pushed(&state, state.queue_remove(key))
}

#[tauri::command]
pub fn queue_move(state: State<'_, AppState>, key: u64, to: usize) -> Reply {
    pushed(&state, state.queue_move(key, to))
}

#[tauri::command]
pub fn spare_add(state: State<'_, AppState>, resource_id: String) -> Reply {
    pushed(&state, state.spare_add(&resource_id))
}

#[tauri::command]
pub fn spare_remove(state: State<'_, AppState>, resource_id: String) -> Reply {
    pushed(&state, state.spare_remove(&resource_id))
}

#[tauri::command]
pub fn list_plans(state: State<'_, AppState>) -> Vec<PlanListItem> {
    state.list_plans()
}

#[tauri::command]
pub fn open_plan(state: State<'_, AppState>, id: String) -> Reply {
    pushed(&state, state.open_plan(&id))
}

#[tauri::command]
pub fn new_plan(state: State<'_, AppState>, name: String) -> Reply {
    pushed(&state, state.new_plan(&name))
}

#[tauri::command]
pub fn plan_add_step(state: State<'_, AppState>, resource_id: String, at: usize) -> Reply {
    pushed(&state, state.plan_add_step(&resource_id, at))
}

#[tauri::command]
pub fn plan_remove_step(state: State<'_, AppState>, step_id: u64) -> Reply {
    pushed(&state, state.plan_remove_step(step_id))
}

#[tauri::command]
pub fn plan_move_step(state: State<'_, AppState>, step_id: u64, to: usize) -> Reply {
    pushed(&state, state.plan_move_step(step_id, to))
}

#[tauri::command]
pub fn set_section(
    state: State<'_, AppState>,
    section_id: u64,
    auto: bool,
    looping: bool,
    shuffle: bool,
) -> Reply {
    pushed(
        &state,
        state.set_section(section_id, auto, looping, shuffle),
    )
}

#[tauri::command]
pub fn search(state: State<'_, AppState>, text: String, enter: bool) -> Reply<u64> {
    Ok(state.search(text, enter))
}

#[tauri::command]
pub fn folder_tree(state: State<'_, AppState>) -> Vec<FolderTreeNode> {
    state.folder_tree()
}

#[tauri::command]
pub fn set_quick_settings(state: State<'_, AppState>, settings: ShowQuickSettings) -> Reply {
    pushed(&state, state.set_quick_settings(settings))
}

#[tauri::command]
pub fn set_stage_window(state: State<'_, AppState>, open: bool) -> Reply {
    pushed(&state, state.set_stage_window(open))
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> ConfigDto {
    state.get_config()
}

#[tauri::command]
pub fn save_config(state: State<'_, AppState>, config: ConfigDto) -> Reply {
    pushed(&state, state.save_config(config))
}

/// What [`pick_file`] lets the operator choose.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickFileKind {
    Bible,
    Json,
}

/// A folder from the desktop's picker, opened at `start`; `None` if cancelled.
#[tauri::command]
pub async fn pick_folder(app: tauri::AppHandle, start: Option<String>) -> Reply<Option<String>> {
    let home = home();
    let mut dialog = app.dialog().file();
    if let Some(dir) = start_dir(start.as_deref(), home.as_deref()) {
        dialog = dialog.set_directory(dir);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    shown(rx, home.as_deref()).await
}

/// A file of `kind` from the desktop's picker, opened beside `start`;
/// `None` if cancelled.
#[tauri::command]
pub async fn pick_file(
    app: tauri::AppHandle,
    kind: PickFileKind,
    start: Option<String>,
) -> Reply<Option<String>> {
    let home = home();
    let (name, extensions): (&str, &[&str]) = match kind {
        PickFileKind::Bible => ("Bible files", &["json", "tsv"]),
        PickFileKind::Json => ("JSON files", &["json"]),
    };
    let mut dialog = app.dialog().file().add_filter(name, extensions);
    if let Some(dir) = start_dir(start.as_deref(), home.as_deref()) {
        dialog = dialog.set_directory(dir);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |picked| {
        let _ = tx.send(picked);
    });
    shown(rx, home.as_deref()).await
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Where a picker opens for `start`, read as the config reads a path: the
/// folder itself, else the nearest folder that holds it, else home.
fn start_dir(start: Option<&str>, home: Option<&Path>) -> Option<PathBuf> {
    let base = home.unwrap_or(Path::new("/"));
    let start = start
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| config::resolve(Path::new(s), base, home));
    start
        .iter()
        .flat_map(|path| path.ancestors())
        .find(|dir| dir.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| home.map(Path::to_path_buf))
}

/// The picked path, with home written as `~` the way Settings shows paths.
/// Waits off the async runtime, so the picker's own loop is never blocked.
async fn shown(
    rx: std::sync::mpsc::Receiver<Option<FilePath>>,
    home: Option<&Path>,
) -> Reply<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let path = match home {
        Some(home) => config::tilde(&path, home),
        None => path,
    };
    Ok(Some(path.display().to_string()))
}
