// Typed calls to the backend's commands (crates/app/src/commands.rs) and
// its events. Argument names are camelCase here; Tauri maps them to the
// commands' snake_case parameters.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppSnapshot,
  ConfigDto,
  Events,
  FolderTreeNode,
  MediaControl,
  MediaReport,
  Mode,
  PlanListItem,
  ShowQuickSettings,
  StagePayload,
} from './types';

export const ipc = {
  getSnapshot: () => invoke<AppSnapshot>('get_snapshot'),
  getStage: () => invoke<StagePayload>('get_stage'),
  setMode: (mode: Mode) => invoke<void>('set_mode', { mode }),

  take: () => invoke<void>('take'),
  cueStep: (stepId: number) => invoke<void>('cue_step', { stepId }),
  cueResource: (resourceId: string) => invoke<void>('cue_resource', { resourceId }),
  playNow: (resourceId: string) => invoke<void>('play_now', { resourceId }),
  returnToPlan: () => invoke<void>('return_to_plan'),
  setCover: (on: boolean) => invoke<void>('set_cover', { on }),
  undo: () => invoke<void>('undo'),
  endShow: () => invoke<void>('end_show'),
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
  openPlan: (id: string) => invoke<void>('open_plan', { id }),
  newPlan: (name: string) => invoke<void>('new_plan', { name }),
  planAddStep: (resourceId: string, at: number) =>
    invoke<void>('plan_add_step', { resourceId, at }),
  planRemoveStep: (stepId: number) => invoke<void>('plan_remove_step', { stepId }),
  planMoveStep: (stepId: number, to: number) => invoke<void>('plan_move_step', { stepId, to }),
  setSection: (sectionId: number, auto: boolean, looping: boolean, shuffle: boolean) =>
    invoke<void>('set_section', { sectionId, auto, looping, shuffle }),

  /** Starts a search; results arrive as `search` events carrying the returned seq. */
  search: (text: string, enter: boolean) => invoke<number>('search', { text, enter }),
  folderTree: () => invoke<FolderTreeNode[]>('folder_tree'),

  setQuickSettings: (settings: ShowQuickSettings) =>
    invoke<void>('set_quick_settings', { settings }),
  setStageWindow: (open: boolean) => invoke<void>('set_stage_window', { open }),
  getConfig: () => invoke<ConfigDto>('get_config'),
  saveConfig: (config: ConfigDto) => invoke<void>('save_config', { config }),
  /** A folder from the desktop's picker, opened at `start`; null if cancelled. */
  pickFolder: (start?: string | null) =>
    invoke<string | null>('pick_folder', { start: start ?? null }),
  /** A file from the desktop's picker, opened beside `start`; null if cancelled. */
  pickFile: (kind: 'bible' | 'json', start?: string | null) =>
    invoke<string | null>('pick_file', { kind, start: start ?? null }),
};

export function on<K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void,
): Promise<UnlistenFn> {
  return listen<Events[K]>(event, (e) => handler(e.payload));
}
