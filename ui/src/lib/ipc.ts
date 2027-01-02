// Typed calls to the backend's commands (crates/app/src/commands.rs) and
// its events. Argument names are camelCase here; Tauri maps them to the
// commands' snake_case parameters.

import { invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppSnapshot,
  ClockDto,
  ConfigDto,
  Events,
  FolderTreeNode,
  LookPatch,
  LookTarget,
  MediaControl,
  MediaReport,
  Mode,
  OverlaysDto,
  PlanListItem,
  Push,
  RemoteRole,
  ResourceRef,
  ShowQuickSettings,
  StagePayload,
  StepSoundInput,
  TextLayout,
} from './types';

/** What `setSection` may change besides how the section runs. */
export interface SectionExtras {
  /** With `looping`, the rounds in all; left out, it loops for ever. */
  loopCount?: number | null;
  /** A new title. */
  title?: string | null;
  /** Its budget; 0 takes it away. */
  plannedMs?: number | null;
}

/** What Plan does as it is left, while it is open. */
interface Leaving {
  /** Saves what is being typed. Each promise is done once its saves so far
   * are answered, and is the same one until another save is sent. */
  save: () => Promise<unknown>[];
  /** Another plan has opened. */
  opened?: () => void;
}
let leaving: Leaving | null = null;
/** Done once the last `inOrder` command is sent. */
let sent: Promise<unknown> = Promise.resolve();

/**
 * Has Plan's edits saved before a show starts or another plan opens, until the
 * function returned is called: an edit that lands after that goes to the
 * show's copy, or to the other plan.
 */
export function beforeLeavingPlan(plan: Leaving): () => void {
  leaving = plan;
  return () => (leaving = null);
}

/** Saves until nothing more was typed while the last save was answered. */
async function saveTyped(): Promise<void> {
  let answered: Promise<unknown>[] = [];
  for (;;) {
    const saves = leaving?.save() ?? [];
    if (saves.every((save, i) => save === answered[i])) return;
    await Promise.all(saves);
    answered = saves;
  }
}

/** `invoke`, for what changes the mode or opens another plan: in the order
 * asked for and, with `save`, once what is typed is saved. */
function inOrder<T>(cmd: string, args: InvokeArgs, save = true): Promise<T> {
  const ready = save ? sent.then(saveTyped) : sent;
  const answer = ready.then(() => invoke<T>(cmd, args));
  sent = ready.catch(() => {});
  return answer;
}

/** `inOrder`, for what opens another plan; one refused leaves Plan as it is. */
async function leaveForPlan(cmd: string, args: InvokeArgs): Promise<string | null> {
  const left = await inOrder<string | null>(cmd, args);
  leaving?.opened?.();
  return left;
}

export const ipc = {
  getSnapshot: () => invoke<Push<AppSnapshot>>('get_snapshot'),
  getStage: () => invoke<Push<StagePayload>>('get_stage'),
  /** Plan ends a running show; like `endShow`, it says what isn't kept.
   * Asked for in Plan it leaves nothing, so what is being typed keeps the focus. */
  setMode: (mode: Mode) => inOrder<string | null>('set_mode', { mode }, mode !== 'plan'),

  /** The clicker's next: the cover off, the next slide, or what comes up. */
  next: () => invoke<void>('next'),
  /** The clicker's back: the cover off, the slide before, or the step before. */
  prev: () => invoke<void>('prev'),
  take: () => invoke<void>('take'),
  cueStep: (stepId: number) => invoke<void>('cue_step', { stepId }),
  cueResource: (resourceId: string) => invoke<void>('cue_resource', { resourceId }),
  playNow: (resourceId: string) => invoke<void>('play_now', { resourceId }),
  returnToPlan: () => invoke<void>('return_to_plan'),
  setCover: (on: boolean) => invoke<void>('set_cover', { on }),
  undo: () => invoke<void>('undo'),
  /** What of the show is in no plan, and where it is; null when all is. */
  endShow: () => invoke<string | null>('end_show'),
  /** Keeps what a show without a plan has shown as a plan; the show goes on.
   *  Says where when its file changed outside Lantern; else null. */
  keepShowAsPlan: (name: string) => invoke<string | null>('keep_show_as_plan', { name }),
  goFrame: (frame: number) => invoke<void>('go_frame', { frame }),
  mediaControl: (control: MediaControl) => invoke<void>('media_control', { control }),
  reportMedia: (sceneId: number, report: MediaReport) =>
    invoke<void>('report_media', { sceneId, report }),

  queueAdd: (resourceId: string) => invoke<void>('queue_add', { resourceId }),
  queueRemove: (key: number) => invoke<void>('queue_remove', { key }),
  queueMove: (key: number, to: number) => invoke<void>('queue_move', { key, to }),
  spareAdd: (resourceId: string) => invoke<void>('spare_add', { resourceId }),
  spareRemove: (resourceId: string) => invoke<void>('spare_remove', { resourceId }),

  listPlans: () => invoke<PlanListItem[]>('list_plans'),
  /** Refused while a show runs a plan. A show without one ends, and it says
   * what of it isn't kept, as `endShow` does. */
  openPlan: (id: string) => leaveForPlan('open_plan', { id }),
  /** As `openPlan`. */
  newPlan: (name: string) => leaveForPlan('new_plan', { name }),
  planAddStep: (resourceId: string, at: number) =>
    invoke<void>('plan_add_step', { resourceId, at }),
  planRemoveStep: (stepId: number) => invoke<void>('plan_remove_step', { stepId }),
  planMoveStep: (stepId: number, to: number) => invoke<void>('plan_move_step', { stepId, to }),
  setSection: (
    sectionId: number,
    auto: boolean,
    looping: boolean,
    shuffle: boolean,
    extras: SectionExtras = {},
  ) =>
    invoke<void>('set_section', {
      sectionId,
      auto,
      looping,
      shuffle,
      loopCount: extras.loopCount ?? null,
      title: extras.title ?? null,
      plannedMs: extras.plannedMs ?? null,
    }),
  /** `at` counts listed steps, as `planAddStep`'s does: sections aren't listed. */
  planAddSection: (title: string, at: number) =>
    invoke<void>('plan_add_section', { title, at }),
  planAddText: (text: string, layout: TextLayout, at: number) =>
    invoke<void>('plan_add_text', { text, layout, at }),
  planEditText: (stepId: number, text: string, layout: TextLayout) =>
    invoke<void>('plan_edit_text', { stepId, text, layout }),
  planAddClock: (clock: ClockDto, at: number) => invoke<void>('plan_add_clock', { clock, at }),
  planEditClock: (stepId: number, clock: ClockDto) =>
    invoke<void>('plan_edit_clock', { stepId, clock }),
  setStepAdvance: (stepId: number, auto: boolean) =>
    invoke<void>('set_step_advance', { stepId, auto }),
  /** null takes the step's sound away. */
  setStepSound: (stepId: number, sound: StepSoundInput | null) =>
    invoke<void>('set_step_sound', { stepId, sound }),
  setLook: (target: LookTarget, patch: LookPatch) => invoke<void>('set_look', { target, patch }),
  /** The files in a library folder (a `FolderTreeNode.path`) or a folder on
   * disk (`~/Music`), by name, at most 200. */
  listFolderFiles: (path: string) => invoke<ResourceRef[]>('list_folder_files', { path }),
  /** The library's sound files, by name, at most 100. */
  listAudioFiles: () => invoke<ResourceRef[]>('list_audio_files'),

  /** Starts a search; results arrive as `search` events carrying the returned seq. */
  search: (text: string, enter: boolean) => invoke<number>('search', { text, enter }),
  folderTree: () => invoke<FolderTreeNode[]>('folder_tree'),

  setQuickSettings: (settings: ShowQuickSettings) =>
    invoke<void>('set_quick_settings', { settings }),
  /** The logo's `url` is the app's to set: it is worked out from `path`. */
  setOverlays: (overlays: OverlaysDto) => invoke<void>('set_overlays', { overlays }),
  setStageWindow: (open: boolean) => invoke<void>('set_stage_window', { open }),
  getConfig: () => invoke<ConfigDto>('get_config'),
  saveConfig: (config: ConfigDto) => invoke<void>('save_config', { config }),
  /** Replaces the code that pairs a phone; those paired stay so. */
  renewRemoteCode: () => invoke<void>('renew_remote_code'),
  /** Lets a paired phone go, and refuses it from then on. */
  removeRemoteDevice: (id: string) => invoke<void>('remove_remote_device', { id }),
  setRemoteDeviceRole: (id: string, role: RemoteRole) =>
    invoke<void>('set_remote_device_role', { id, role }),
  /** A folder from the desktop's picker, opened at `start`; null if cancelled. */
  pickFolder: (start?: string | null) =>
    invoke<string | null>('pick_folder', { start: start ?? null }),
  /** A file from the desktop's picker, opened beside `start`; null if cancelled. */
  pickFile: (kind: 'bible' | 'json' | 'image', start?: string | null) =>
    invoke<string | null>('pick_file', { kind, start: start ?? null }),
};

export function on<K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void,
): Promise<UnlistenFn> {
  return listen<Events[K]>(event, (e) => handler(e.payload));
}

/**
 * Shows all a window is sent, from what it asks for as it opens. It asks once
 * it listens, so no change falls between the two; if it can't listen, it asks
 * all the same.
 */
export function follow<K extends 'snapshot' | 'stage'>(
  event: K,
  ask: () => Promise<Events[K]>,
  show: (push: Events[K]) => void,
  failed: (e: unknown) => void,
): Promise<UnlistenFn> {
  const take = newest(show);
  const listening = on(event, take);
  void listening
    .catch((e: unknown) => console.warn(event, e))
    .then(ask)
    .then(take, failed);
  return listening;
}

/** Drops a push older than the last one taken (`Push::seq` in `ipc.rs`). */
function newest<P extends { seq: number }>(take: (push: P) => void): (push: P) => void {
  let last = 0;
  return (push) => {
    if (push.seq <= last) return;
    last = push.seq;
    take(push);
  };
}
