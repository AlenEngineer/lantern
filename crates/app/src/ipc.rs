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
    /// Jumped over: the service went past it without reaching it.
    Skipped,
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
    /// What a webview plays or shows it from: a local picture, video or
    /// sound by the loopback server, a URL, or YouTube's player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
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
    pub loop_mode: LoopMode,
    pub loop_count: Option<u32>,
    pub look: Option<LookOverrideDto>,
    pub effective_look: LookDto,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Once,
    Forever,
    Count,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextLayout {
    #[default]
    Centered,
    TitleSubtitle,
    LowerThird,
    Split,
}

impl TextLayout {
    /// The meta key a text resource keeps its layout under.
    pub const META: &'static str = "layout";

    /// The layout `value` names; anything else is centered.
    pub fn named(value: Option<&str>) -> TextLayout {
        match value {
            Some("title_subtitle") => TextLayout::TitleSubtitle,
            Some("lower_third") => TextLayout::LowerThird,
            Some("split") => TextLayout::Split,
            _ => TextLayout::Centered,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TextLayout::Centered => "centered",
            TextLayout::TitleSubtitle => "title_subtitle",
            TextLayout::LowerThird => "lower_third",
            TextLayout::Split => "split",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockMode {
    #[default]
    Now,
    Up,
    Down,
    Until,
}

/// A clock step as the dashboard edits it, and as it sends one back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockDto {
    pub mode: ClockMode,
    #[serde(default)]
    pub seconds: Option<u64>,
    #[serde(default)]
    pub minutes_of_day: Option<u64>,
    #[serde(default)]
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepSoundDto {
    pub resource: ResourceRef,
    pub keep_playing: bool,
    pub duck: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepSoundInput {
    pub resource_id: String,
    #[serde(default)]
    pub keep_playing: bool,
    #[serde(default)]
    pub duck: bool,
}

/// What one level changes of the look: unset fields come from above.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookOverrideDto {
    pub background: Option<String>,
    pub image: Option<String>,
    pub image_url: Option<String>,
    pub no_image: bool,
    pub dim: Option<u8>,
    pub text: Option<String>,
    pub font: Option<String>,
    pub max_size: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum LookTarget {
    Plan,
    Section { id: u64 },
    Step { id: u64 },
}

/// A change to one level's look. Each field: absent leaves it, `null`
/// clears it (it comes from the level above again), a value sets it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookPatch {
    #[serde(default, deserialize_with = "present")]
    pub background: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub image: Option<Option<String>>,
    #[serde(default)]
    pub no_image: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    pub dim: Option<Option<u8>>,
    #[serde(default, deserialize_with = "present")]
    pub text: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub font: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub max_size: Option<Option<u16>>,
}

/// A field that is there, `null` or not: absent is the outer `None`.
fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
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
    /// The step's own "goes on by itself", apart from its section's.
    pub own_auto: bool,
    pub problem: Option<String>,
    pub text_body: Option<String>,
    pub text_layout: TextLayout,
    pub clock: Option<ClockDto>,
    pub sound: Option<StepSoundDto>,
    pub look: Option<LookOverrideDto>,
    pub effective_look: LookDto,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    pub id: String,
    pub name: String,
    pub sections: Vec<Section>,
    pub steps: Vec<Step>,
    pub look: Option<LookOverrideDto>,
    pub effective_look: LookDto,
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
    /// What it is called: its step's name, which a rename changes, or its
    /// resource's title.
    pub title: String,
    pub resource: ResourceRef,
    pub src: Option<String>,
    pub media: MediaState,
    /// Where it is in its slides or pages, "2 / 5", when it has several.
    pub page: Option<String>,
    pub frames: Vec<Frame>,
    pub layout: LayoutDto,
    pub fade_in_ms: Option<u64>,
    pub step_id: Option<u64>,
    pub queued: bool,
    pub text_layout: TextLayout,
    pub clock_heading: Option<String>,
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
    /// What TAKE puts on, whether or not it has a picture to preview.
    pub up_next: Option<UpNext>,
    /// Whether the picture is hidden: not by a cover of the sound alone.
    pub covered: bool,
    /// Whether the Cover is on, whatever it covers.
    pub cover: bool,
    pub muted: bool,
    pub look: LookDto,
    /// The look the stage will have once `up_next` is on.
    pub preview_look: LookDto,
    pub overlays: OverlaysDto,
}

/// What TAKE puts on: a step of the plan (a live slot or a blank one too),
/// the front of the queue, or something lined up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpNext {
    pub title: String,
    pub step_id: Option<u64>,
    pub queued: bool,
}

/// A corner of the stage an overlay sits in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where the alert banner sits: a bar at the top, or a lower third.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerPosition {
    #[default]
    Top,
    BottomLeft,
}

/// A picture kept in a corner over whatever is on, such as the church's logo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogoOverlay {
    pub enabled: bool,
    /// As the operator chose it, home written as `~`.
    pub path: Option<String>,
    /// What the webviews load it from: set by the app, never by the UI.
    pub url: Option<String>,
    pub corner: OverlayCorner,
    /// Percent, 10 to 100.
    pub opacity: u8,
}

impl Default for LogoOverlay {
    fn default() -> Self {
        Self {
            enabled: false,
            path: None,
            url: None,
            corner: OverlayCorner::TopRight,
            opacity: 85,
        }
    }
}

/// An alert bar or lower third with a title and an optional subtitle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BannerOverlay {
    pub enabled: bool,
    pub title: String,
    pub subtitle: Option<String>,
    pub position: BannerPosition,
}

/// The time of day, small, in a corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockOverlay {
    pub enabled: bool,
    pub corner: OverlayCorner,
}

impl Default for ClockOverlay {
    fn default() -> Self {
        Self {
            enabled: false,
            corner: OverlayCorner::BottomRight,
        }
    }
}

/// What sits over the program, above the picture and under the Cover.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaysDto {
    pub logo: LogoOverlay,
    pub banner: BannerOverlay,
    pub clock: ClockOverlay,
}

/// A sound playing apart from the program ([`StagePayload::bed`] and
/// [`StagePayload::track`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionSoundDto {
    /// Another when it is put on again. The stage reports its end by it.
    pub scene_id: u64,
    pub src: String,
    /// From 0 to 1: less while it is lowered under another sound.
    pub volume: f32,
    /// How long it takes to come up; 0 is at once.
    pub fade_in_ms: u32,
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

/// All a window shows, as it is sent: pushed, or asked for as it opens.
#[derive(Debug, Clone, Serialize)]
pub struct Push<T> {
    /// Higher in each newer one a window is sent. They can arrive in another
    /// order, as Tauri delivers one from the main thread at once and queues
    /// one from any other, so the window drops one older than what it has.
    pub seq: u64,
    #[serde(flatten)]
    pub payload: T,
}

impl<T> Push<T> {
    pub fn new(seq: u64, payload: T) -> Push<T> {
        Push { seq, payload }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub mode: Mode,
    pub show_state: ShowState,
    pub in_show: bool,
    pub planned_show: bool,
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
    pub recovery_notices: Vec<String>,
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
    /// The stage plays no sound at all: the operator's mute, or a cover
    /// that takes the sound.
    pub muted: bool,
    /// The program alone isn't heard: its step is silent, or plays another
    /// sound in its place.
    pub program_muted: bool,
    pub fade_ms: u32,
    pub text_scale: f64,
    pub look: LookDto,
    /// What is on is fading out, for the plan to go on once it has.
    pub fading_out: Option<FadeOutDto>,
    /// A step's own sound in place of what it shows, or one an earlier step
    /// left going.
    pub bed: Option<CompanionSoundDto>,
    /// The background track: it plays on, lowered, under another sound.
    pub track: Option<CompanionSoundDto>,
    /// How long the last `bed` to go takes; 0 is at once. Beside it, as it
    /// is only known once that one is gone.
    pub bed_fade_ms: u32,
    /// The same, for `track`.
    pub track_fade_ms: u32,
    /// None while planning, whatever is set up for the show.
    pub overlays: OverlaysDto,
}

/// How what is on fades out: the program's sound always does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FadeOutDto {
    /// From when the stage was told.
    pub duration_ms: u32,
    /// What is seen fades too, and the background track with it.
    pub picture: bool,
    /// The bed fades with it.
    pub bed: bool,
}

/// The program's timeline moved on and nothing else about it changed:
/// all the dashboard is sent, in place of a whole snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTick {
    pub scene_id: u64,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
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
