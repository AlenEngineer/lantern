//! The IPC contract with the web UI. Mirrors `ui/src/lib/types.ts` 1:1,
//! which documents each field: fields are camelCase on the wire, enum values
//! snake_case. Change both files together.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Show,
    #[default]
    Plan,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowState {
    #[default]
    NoPlan,
    Ready,
    OnAir,
    Detour,
    Covered,
    CrashPickup,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverScope {
    #[default]
    Both,
    Visual,
    Audio,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    #[default]
    Black,
    Image,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchDefault {
    #[default]
    Queue,
    PlayNow,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Done,
    Current,
    #[default]
    Ahead,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    #[default]
    Show,
    Live,
    Blank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    OnTrack,
    Tight,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Playback {
    Paused,
    Playing,
    Ended,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteState {
    #[default]
    Off,
    Starting,
    On,
    Failed,
}

/// Kebab-case, as the config file spells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum YoutubeMode {
    #[default]
    Official,
    YtDlpFirst,
    OfficialFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BibleLang {
    Es,
    En,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRef {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub facts: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: u64,
    pub title: String,
    pub first_step: usize,
    pub step_count: usize,
    pub auto: bool,
    pub r#loop: bool,
    pub shuffle: bool,
    pub planned_ms: Option<u64>,
    pub elapsed_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: u64,
    pub section: Option<usize>,
    pub kind: StepKind,
    pub title: String,
    pub resource: Option<ResourceRef>,
    pub place: Place,
    pub detail: String,
    pub duration_ms: Option<u64>,
    pub auto: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    pub id: String,
    pub name: String,
    pub sections: Vec<Section>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub key: u64,
    pub resource: ResourceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum MediaState {
    Frames {
        frame: usize,
        count: Option<usize>,
    },
    Timed {
        playback: Playback,
        position_ms: u64,
        duration_ms: Option<u64>,
    },
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum LayoutDto {
    #[default]
    One,
    Beside {
        second: ResourceRef,
    },
    LowerThird {
        second: ResourceRef,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub label: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: u64,
    pub resource: ResourceRef,
    pub src: Option<String>,
    pub media: MediaState,
    pub frames: Vec<Frame>,
    pub layout: LayoutDto,
    pub fade_in_ms: Option<u64>,
    pub step_id: Option<u64>,
    pub queued: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookDto {
    pub background: String,
    pub image: Option<String>,
    pub text: String,
    pub font: Option<String>,
    pub max_size: u16,
    pub min_size: u16,
    pub dim: u8,
    pub no_reference: bool,
    pub band: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSnapshot {
    pub program: Option<Scene>,
    pub preview: Option<Scene>,
    /// Whether the picture is hidden: not by a cover of the sound alone.
    pub covered: bool,
    /// Whether the Cover is on, whatever it covers.
    pub cover: bool,
    pub muted: bool,
    pub look: LookDto,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub expected_end_at: Option<String>,
    pub live_since_ms: Option<u64>,
    pub pace: Option<Pace>,
    pub pace_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowQuickSettings {
    pub cover_scope: CoverScope,
    pub backdrop: Backdrop,
    pub fade_ms: u32,
    pub text_scale: f64,
    pub muted: bool,
    pub search_default: SearchDefault,
}

impl Default for ShowQuickSettings {
    fn default() -> Self {
        Self {
            cover_scope: CoverScope::Both,
            backdrop: Backdrop::Black,
            fade_ms: 500,
            text_scale: 1.0,
            muted: false,
            search_default: SearchDefault::Queue,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    pub state: RemoteState,
    pub url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSummary {
    pub folder_count: usize,
    pub bible_count: usize,
    pub remote: bool,
    pub youtube: YoutubeMode,
    pub brave_configured: bool,
    pub path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatugenColors {
    pub surface_container_lowest: String,
    pub surface_dim: String,
    pub surface: String,
    pub surface_container_low: String,
    pub surface_container: String,
    pub surface_container_high: String,
    pub surface_container_highest: String,
    pub on_surface: String,
    pub on_surface_variant: String,
    pub outline: String,
    pub outline_variant: String,
    pub primary: String,
    pub on_primary: String,
    pub primary_container: String,
    pub on_primary_container: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub mode: Mode,
    pub show_state: ShowState,
    pub plan: Option<PlanDto>,
    pub queue: Vec<QueueItem>,
    pub spares: Vec<ResourceRef>,
    pub stage: StageSnapshot,
    pub timing: Option<Timing>,
    pub undo_label: Option<String>,
    pub show_quick_settings: ShowQuickSettings,
    pub stage_window_open: bool,
    pub remote_status: RemoteStatus,
    pub qr_svg: Option<String>,
    pub preflight_warning: Option<String>,
    pub config_summary: ConfigSummary,
    pub matugen_colors: Option<MatugenColors>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bang {
    pub bang: String,
    pub name: String,
    pub on_request: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ParsedScope {
    #[default]
    Everything,
    Bang {
        bang: String,
        sources: Vec<String>,
    },
    Unknown {
        bang: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchGroup {
    pub source_id: String,
    pub name: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub resource: ResourceRef,
    pub source_id: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub seq: u64,
    pub text: String,
    pub parsed_scope: ParsedScope,
    pub bangs: Vec<Bang>,
    pub groups: Vec<SearchGroup>,
    pub results: Vec<SearchHit>,
    pub busy: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub path: String,
    pub label: Option<String>,
    pub bang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BibleEntry {
    pub lang: BibleLang,
    pub path: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigDto {
    pub brave_api_key: Option<String>,
    pub youtube: YoutubeMode,
    pub youtube_api_key: Option<String>,
    pub colors: Option<String>,
    pub stage_output: Option<String>,
    pub no_motion: bool,
    pub no_keep_awake: bool,
    pub always_download: bool,
    pub remote: bool,
    pub remote_port: Option<u16>,
    pub on_service_start: Option<String>,
    pub on_service_end: Option<String>,
    pub folders: Vec<FolderEntry>,
    pub bibles: Vec<BibleEntry>,
    pub keys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanListItem {
    pub id: String,
    pub name: String,
    pub modified_ms: u64,
    pub step_count: usize,
    pub starts_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderTreeNode {
    pub path: String,
    pub name: String,
    pub own: usize,
    pub total: usize,
    pub children: Vec<FolderTreeNode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagePayload {
    pub program: Option<Scene>,
    pub under: Option<Scene>,
    pub covered: bool,
    pub cover_scope: CoverScope,
    pub backdrop: Backdrop,
    pub muted: bool,
    pub fade_ms: u32,
    pub text_scale: f64,
    pub look: LookDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum MediaReport {
    Frames { count: usize },
    Timeline { duration_ms: Option<u64> },
    Position { position_ms: u64 },
    Ended,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum MediaControl {
    Play,
    Pause,
    Seek { position_ms: u64 },
}
