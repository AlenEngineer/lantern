// The IPC contract between the Svelte windows and the Tauri backend.
// crates/app/src/ipc.rs mirrors every type here 1:1: fields are camelCase,
// enum values snake_case. Change both files together.

export type Mode = 'show' | 'plan';

/** Where the show stands. Derived by the backend, never stored by the UI. */
export type ShowState = 'no_plan' | 'ready' | 'on_air' | 'detour' | 'covered' | 'crash_pickup';

export type CoverScope = 'both' | 'visual' | 'audio';
export type Backdrop = 'black' | 'image';
export type SearchDefault = 'queue' | 'play_now';

/** Where the service is against a step. */
export type Place = 'done' | 'current' | 'ahead';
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
  /** A small picture of it for lists: absent for sound, text, clocks,
   * and a video whose frame is still being pulled. */
  thumb?: string | null;
}

/** A plan section: a heading and the steps under it. */
export interface Section {
  /** The heading step's id. */
  id: number;
  title: string;
  /** Index into `PlanDto.steps` of its first step. */
  firstStep: number;
  stepCount: number;
  auto: boolean;
  loop: boolean;
  shuffle: boolean;
  plannedMs: number | null;
  elapsedMs: number | null;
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
  auto: boolean;
  /** Why it can't be shown, if it can't. */
  problem: string | null;
}

export interface PlanDto {
  id: string;
  name: string;
  sections: Section[];
  steps: Step[];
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
}

export interface Scene {
  id: number;
  resource: ResourceRef;
  /** An asset-protocol URL the webview can load, for files and links. */
  src: string | null;
  media: MediaState;
  frames: Frame[];
  layout: LayoutDto;
  fadeInMs: number | null;
  /** The plan step it came from; null for a search or queue pick. */
  stepId: number | null;
  queued: boolean;
}

/** How the stage looks. Colours are `#rrggbb`. */
export interface LookDto {
  background: string;
  /** An asset-protocol URL. */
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
  /** The picture is hidden: not by a cover of the sound alone. */
  covered: boolean;
  /** The Cover is on, whatever it covers. */
  cover: boolean;
  muted: boolean;
  look: LookDto;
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
  /** The address a phone opens. */
  url: string | null;
  error: string | null;
}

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

/** Everything the dashboard draws. Pushed as the `snapshot` event. */
export interface AppSnapshot {
  mode: Mode;
  showState: ShowState;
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
  /** The remote's address as an SVG QR code. */
  qrSvg: string | null;
  /** What to fix before the show, such as a missing file. */
  preflightWarning: string | null;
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
  muted: boolean;
  fadeMs: number;
  textScale: number;
  look: LookDto;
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

export interface Events {
  snapshot: AppSnapshot;
  stage: StagePayload;
  search: SearchResponse;
}
