// The IPC contract between the Svelte windows and the Tauri backend.
// crates/app/src/ipc.rs mirrors every type here 1:1: fields are camelCase,
// enum values snake_case. Change both files together.

export type Mode = 'show' | 'plan';

/** Where the show stands. Derived by the backend, never stored by the UI. */
export type ShowState = 'no_plan' | 'ready' | 'on_air' | 'detour' | 'covered' | 'crash_pickup';

export type CoverScope = 'both' | 'visual' | 'audio';
export type Backdrop = 'black' | 'image';
export type SearchDefault = 'queue' | 'play_now';

/** Where the service is against a step; `skipped` is one jumped over, never shown. */
export type Place = 'done' | 'skipped' | 'current' | 'ahead';
export type StepKind = 'show' | 'live' | 'blank';
export type Pace = 'on_track' | 'tight' | 'over';
export type Playback = 'paused' | 'playing' | 'ended';
export type RemoteState = 'off' | 'starting' | 'on' | 'failed';
export type YoutubeMode = 'official' | 'yt-dlp-first' | 'official-first';
export type BibleLang = 'es' | 'en';

/** A resource kind. Sources may name kinds of their own. */
export type ResourceKind =
  | 'image'
  | 'video'
  | 'audio'
  | 'document'
  | 'presentation'
  | 'web'
  | 'text'
  | (string & {});

/** One thing a source can show. */
export interface ResourceRef {
  id: string;
  title: string;
  kind: ResourceKind;
  /** Where it is from and what it is: "Himnario · video". */
  facts: string;
  /** A small picture of it for lists: absent for sound, text and clocks.
   * A local file's is made when first loaded, and answers 404 when it
   * can't be: show the kind's icon then. */
  thumb?: string | null;
  /** What to play or show it from: a local picture, video or sound by the
   * loopback server, a URL, or YouTube's player. Absent for documents,
   * text and clocks. */
  src?: string | null;
}

/** How many rounds a section makes: `count` is `Section.loopCount` in all. */
export type LoopMode = 'once' | 'forever' | 'count';

/** How a text step is set on stage. Kept in its resource's `layout` meta. */
export type TextLayout = 'centered' | 'title_subtitle' | 'lower_third' | 'split';

export type ClockMode = 'now' | 'up' | 'down' | 'until';

/** A clock step: the time of day, a timer, a countdown of `seconds`, or
 * one to `minutesOfDay` (minutes after midnight). Sent back as it is to
 * add or edit one. */
export interface ClockDto {
  mode: ClockMode;
  seconds?: number | null;
  minutesOfDay?: number | null;
  /** A line set above it, such as "We start in". */
  heading?: string | null;
}

/** A sound that plays with a step. */
export interface StepSoundDto {
  resource: ResourceRef;
  /** It goes on under the steps after it, to its section's end. */
  keepPlaying: boolean;
  /** Under a step with a sound of its own it is lowered, not faded out. */
  duck: boolean;
}

export interface StepSoundInput {
  /** A resource id from search, the library or the plan. */
  resourceId: string;
  keepPlaying?: boolean;
  duck?: boolean;
}

/** What one level (the plan, a section, a step) changes of the look; an
 * unset field comes from the level above. Colours are `#rrggbb`. */
export interface LookOverrideDto {
  background: string | null;
  /** The image's path as typed, home as `~`. */
  image: string | null;
  /** The image as a URL the webview loads. */
  imageUrl: string | null;
  /** Takes away the image the levels above give. */
  noImage: boolean;
  /** How far the image is dimmed under text, in percent (0–100). */
  dim: number | null;
  text: string | null;
  font: string | null;
  /** The largest text is set, in points on a 1080-line stage. */
  maxSize: number | null;
}

export type LookTarget =
  | { scope: 'plan' }
  | { scope: 'section'; id: number }
  | { scope: 'step'; id: number };

/** A change to one level's look: a field left out stays, `null` clears it
 * (it comes from above again), a value sets it. */
export interface LookPatch {
  background?: string | null;
  /** A path; `~` is home. */
  image?: string | null;
  noImage?: boolean;
  dim?: number | null;
  text?: string | null;
  font?: string | null;
  maxSize?: number | null;
}

/** A plan section: a heading and the steps under it. */
export interface Section {
  /** The heading step's id. */
  id: number;
  /** What a phone kept to it names it by (`RemoteRole`); null in a plan with no file. */
  lock: string | null;
  title: string;
  /** Index into `PlanDto.steps` of its first step. */
  firstStep: number;
  stepCount: number;
  auto: boolean;
  loop: boolean;
  shuffle: boolean;
  plannedMs: number | null;
  elapsedMs: number | null;
  loopMode: LoopMode;
  /** The rounds in all when `loopMode` is `count`. */
  loopCount: number | null;
  /** What the section changes of the plan's look. */
  look: LookOverrideDto | null;
  /** The look its steps get, before their own changes. */
  effectiveLook: LookDto;
}

export interface Step {
  id: number;
  /** Index into `PlanDto.sections`, or null before the first section. */
  section: number | null;
  kind: StepKind;
  title: string;
  resource: ResourceRef | null;
  place: Place;
  /** A few words at the row's end: its length, "live", "black". */
  detail: string;
  durationMs: number | null;
  /** It goes on by itself when done: its own or its section's. */
  auto: boolean;
  /** Its own setting, apart from its section's: what `setStepAdvance` sets. */
  ownAuto: boolean;
  /** Why it can't be shown, if it can't. */
  problem: string | null;
  /** The words of an editable text step (not a clock): slides apart by a blank line. */
  textBody: string | null;
  textLayout: TextLayout;
  clock: ClockDto | null;
  sound: StepSoundDto | null;
  /** What the step changes of its section's look. */
  look: LookOverrideDto | null;
  /** The look it goes on stage with: plan, then section, then step. */
  effectiveLook: LookDto;
}

export interface PlanDto {
  id: string;
  name: string;
  sections: Section[];
  steps: Step[];
  /** What the plan's own look changes of the look for all plans. */
  look: LookOverrideDto | null;
  effectiveLook: LookDto;
}

/** Something lined up to play next, ahead of the plan. */
export interface QueueItem {
  /** Unique within the queue; the same resource may be queued twice. */
  key: number;
  resource: ResourceRef;
}

export type MediaState =
  | { type: 'frames'; frame: number; count: number | null }
  | { type: 'timed'; playback: Playback; positionMs: number; durationMs: number | null }
  | { type: 'failed'; reason: string };

export type LayoutDto =
  | { type: 'one' }
  | { type: 'beside'; second: ResourceRef }
  | { type: 'lower_third'; second: ResourceRef };

/** One stanza, page or slide. */
export interface Frame {
  label: string;
  /** The text set on stage; null for a picture or a page. */
  text: string | null;
  /** Its first line is set as a title, in a layout that has one: as `Scene::titled` in `scene.rs` decides. */
  titled: boolean;
}

export interface Scene {
  id: number;
  /** What it is called: its step's name, or its resource's title. */
  title: string;
  resource: ResourceRef;
  /** The URL the webview loads it from, for files and links. */
  src: string | null;
  media: MediaState;
  /** Where it is in its slides or pages, "2 / 5"; null when it has only one. */
  page: string | null;
  frames: Frame[];
  layout: LayoutDto;
  fadeInMs: number | null;
  /** The plan step it came from; null for a search or queue pick. */
  stepId: number | null;
  queued: boolean;
  textLayout: TextLayout;
  /** A clock's line above it. */
  clockHeading: string | null;
}

/** How the stage looks. Colours are `#rrggbb`. */
export interface LookDto {
  background: string;
  /** The image as a URL the webview loads. */
  image: string | null;
  text: string;
  font: string | null;
  maxSize: number;
  minSize: number;
  dim: number;
  noReference: boolean;
  band: string | null;
}

export interface StageSnapshot {
  program: Scene | null;
  preview: Scene | null;
  /** What TAKE puts on, with or without a picture to preview; null when there is nothing to take. */
  upNext: UpNext | null;
  /** The picture is hidden: not by a cover of the sound alone. */
  covered: boolean;
  /** The Cover is on, whatever it covers. */
  cover: boolean;
  muted: boolean;
  look: LookDto;
  /** The look the stage will have once `upNext` is on. */
  previewLook: LookDto;
  overlays: OverlaysDto;
}

/** What TAKE puts on: a plan step, the front of the queue, or something lined up. */
export interface UpNext {
  title: string;
  stepId: number | null;
  queued: boolean;
}

/** A corner of the stage an overlay sits in. */
export type OverlayCorner = 'top_left' | 'top_right' | 'bottom_left' | 'bottom_right';
/** Where the alert sits: a bar at the top, or a lower third. */
export type BannerPosition = 'top' | 'bottom_left';

/** A picture kept in a corner over whatever is on, such as the church's logo. */
export interface LogoOverlay {
  enabled: boolean;
  /** As the operator chose it, home written as `~`. */
  path: string | null;
  /** What the webviews load it from: set by the app from `path`, never by the UI. */
  url: string | null;
  corner: OverlayCorner;
  /** Percent, 10 to 100. */
  opacity: number;
}

/** An alert bar or lower third: a title and an optional subtitle. */
export interface BannerOverlay {
  enabled: boolean;
  title: string;
  subtitle: string | null;
  position: BannerPosition;
}

/** The time of day, small, in a corner. */
export interface ClockOverlay {
  enabled: boolean;
  corner: OverlayCorner;
}

/** What sits over the program: above the picture, under the Cover. */
export interface OverlaysDto {
  logo: LogoOverlay;
  banner: BannerOverlay;
  clock: ClockOverlay;
}

/** A sound the plan plays apart from the program. */
export interface CompanionSoundDto {
  /** Another when it is put on again. Its end is reported by it. */
  sceneId: number;
  src: string;
  /** 0 to 1: less while it is lowered under another sound. */
  volume: number;
  /** 0 is at once. */
  fadeInMs: number;
}

export interface Timing {
  /** The plan's start, "10:30". */
  startsAt: string | null;
  /** The plan's planned end. */
  endsAt: string | null;
  /** When it is now expected to end. */
  expectedEndAt: string | null;
  /** Epoch ms when the program went on air. */
  liveSinceMs: number | null;
  pace: Pace | null;
  /** "+0:40", "on time". */
  paceLabel: string | null;
}

export interface ShowQuickSettings {
  coverScope: CoverScope;
  backdrop: Backdrop;
  fadeMs: number;
  textScale: number;
  muted: boolean;
  searchDefault: SearchDefault;
}

export interface RemoteStatus {
  state: RemoteState;
  /** The address that pairs one phone. */
  url: string | null;
  error: string | null;
  /** The paired phones, the last paired last. */
  devices: RemoteDevice[];
}

/** A paired phone. */
export interface RemoteDevice {
  id: string;
  name: string;
  role: RemoteRole;
}

/** What a phone may do: everything, or only Next and Previous, anywhere or
 * within one section (its `Section.lock`). */
export type RemoteRole = { kind: 'owner' } | { kind: 'clicker'; section: string | null };

export interface ConfigSummary {
  folderCount: number;
  bibleCount: number;
  remote: boolean;
  youtube: YoutubeMode;
  braveConfigured: boolean;
  /** The config file's path. */
  path: string;
  /** Why the config file couldn't be read, if it couldn't. */
  error: string | null;
}

/** The desktop's Matugen roles, as `#rrggbb`. Applied over theme.css. */
export interface MatugenColors {
  surfaceContainerLowest: string;
  surfaceDim: string;
  surface: string;
  surfaceContainerLow: string;
  surfaceContainer: string;
  surfaceContainerHigh: string;
  surfaceContainerHighest: string;
  onSurface: string;
  onSurfaceVariant: string;
  outline: string;
  outlineVariant: string;
  primary: string;
  onPrimary: string;
  primaryContainer: string;
  onPrimaryContainer: string;
}

/** All a window shows, as it is sent. `seq` is higher in each newer one. */
export type Push<T> = T & { seq: number };

/** Everything the dashboard draws. Pushed as the `snapshot` event. */
export interface AppSnapshot {
  mode: Mode;
  showState: ShowState;
  /** A show runs, begun or not: it always does in Show, never in Plan. */
  inShow: boolean;
  /** The show runs a plan made before it, so no other opens over it; one
   * without grows a step for each thing shown. */
  plannedShow: boolean;
  plan: PlanDto | null;
  queue: QueueItem[];
  spares: ResourceRef[];
  stage: StageSnapshot;
  timing: Timing | null;
  /** What Undo would take back, for its tooltip; null when nothing. */
  undoLabel: string | null;
  showQuickSettings: ShowQuickSettings;
  stageWindowOpen: boolean;
  remoteStatus: RemoteStatus;
  /** `remoteStatus.url` as an SVG QR code. */
  qrSvg: string | null;
  /** What to fix before the show, such as a missing file. */
  preflightWarning: string | null;
  /** The shows that couldn't be picked up or read as Lantern opened, and why. */
  recoveryNotices: string[];
  configSummary: ConfigSummary;
  matugenColors: MatugenColors | null;
}

/** A bang: `!b` asks the Bibles alone. */
export interface Bang {
  /** Without its `!`. */
  bang: string;
  /** The sources it searches. */
  name: string;
  onRequest: boolean;
}

export type ParsedScope =
  | { type: 'everything' }
  | { type: 'bang'; bang: string; sources: string[] }
  | { type: 'unknown'; bang: string };

export interface SearchGroup {
  sourceId: string;
  name: string;
  busy: boolean;
  error: string | null;
}

export interface SearchHit {
  resource: ResourceRef;
  /** The `SearchGroup.sourceId` it came from. */
  sourceId: string;
  /** The one warning that matters; shown instead of `facts`. */
  warning: string | null;
}

/** Pushed as the `search` event while sources answer. */
export interface SearchResponse {
  /** Matches the `seq` the search call returned; older ones are dropped. */
  seq: number;
  text: string;
  parsedScope: ParsedScope;
  bangs: Bang[];
  groups: SearchGroup[];
  /** Best first, across groups. */
  results: SearchHit[];
  busy: boolean;
}

export interface FolderEntry {
  path: string;
  label: string | null;
  bang: string | null;
}

export interface BibleEntry {
  lang: BibleLang;
  path: string;
  name: string | null;
}

/** The editable config file. */
export interface ConfigDto {
  braveApiKey: string | null;
  youtube: YoutubeMode;
  youtubeApiKey: string | null;
  colors: string | null;
  stageOutput: string | null;
  noMotion: boolean;
  noKeepAwake: boolean;
  alwaysDownload: boolean;
  remote: boolean;
  remotePort: number | null;
  onServiceStart: string | null;
  onServiceEnd: string | null;
  folders: FolderEntry[];
  bibles: BibleEntry[];
  keys: Record<string, string>;
}

export interface PlanListItem {
  id: string;
  name: string;
  modifiedMs: number;
  stepCount: number;
  startsAt: string | null;
}

export interface FolderTreeNode {
  /** The folder path, `/`-separated. */
  path: string;
  name: string;
  /** Resources right in it. */
  own: number;
  /** Resources in it or below it. */
  total: number;
  children: FolderTreeNode[];
}

/** What the stage window draws. Pushed as the `stage` event on every change. */
export interface StagePayload {
  program: Scene | null;
  /** The picture left on stage while a sound is on program. */
  under: Scene | null;
  covered: boolean;
  coverScope: CoverScope;
  backdrop: Backdrop;
  /** No sound at all: the operator's mute, or a cover that takes the sound. */
  muted: boolean;
  /** The program alone isn't heard: its step is silent, or plays another sound in its place. */
  programMuted: boolean;
  fadeMs: number;
  textScale: number;
  look: LookDto;
  /** What is on is fading out, for the plan to go on once it has. */
  fadingOut: FadeOutDto | null;
  /** A step's own sound in place of what it shows, or one an earlier step left going. */
  bed: CompanionSoundDto | null;
  /** The background track: it plays on, lowered, under another sound. */
  track: CompanionSoundDto | null;
  /** How long the last `bed` to go takes; 0 is at once. */
  bedFadeMs: number;
  /** The same, for `track`. */
  trackFadeMs: number;
  /** None while planning, unlike `StageSnapshot.overlays`. */
  overlays: OverlaysDto;
}

/** How what is on fades out: the program's sound always does. */
export interface FadeOutDto {
  durationMs: number;
  /** What is seen fades too, and the background track with it. */
  picture: boolean;
  /** The bed fades with it. */
  bed: boolean;
}

/** What the stage window learned about a scene's media. */
export type MediaReport =
  | { type: 'frames'; count: number }
  | { type: 'timeline'; durationMs: number | null }
  | { type: 'position'; positionMs: number }
  | { type: 'ended' }
  | { type: 'failed'; reason: string };

export type MediaControl =
  | { type: 'play' }
  | { type: 'pause' }
  | { type: 'seek'; positionMs: number };

/** The program's timeline moved on, and nothing else about it changed. */
export interface MediaTick {
  sceneId: number;
  positionMs: number;
  durationMs: number | null;
}

export interface Events {
  snapshot: Push<AppSnapshot>;
  'media-tick': MediaTick;
  stage: Push<StagePayload>;
  search: SearchResponse;
  /** Something the app says by itself, for a moment. */
  notice: string;
}
