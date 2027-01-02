// What Plan Mode's panels share: the selection, the drag payload, and the
// scene a step would make, drawn on the editing monitor before it is saved.

import type { AppSnapshot, ClockDto, ResourceRef, Scene, Step, TextLayout } from '../../lib/types';

/** The drag payload's type, for steps and library items alike. */
export const DRAG = 'application/x-lantern';

export type Selection = { kind: 'step'; id: number } | { kind: 'section'; id: number } | null;

/** A step moved in the outline, or a library item dragged out of Backstage. */
export interface DragPayload {
  step?: number;
  resource?: string;
  resourceKind?: string;
  /** The file on disk, when the item is one: what a backdrop is set to. */
  path?: string | null;
}

export function setDrag(e: DragEvent, d: DragPayload) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData(DRAG, JSON.stringify(d));
  // The data is hidden until the drop, the types are not: a drop target
  // reads the kind from here while the drag is over it.
  if (d.resourceKind) e.dataTransfer.setData(`${KIND}${d.resourceKind.toLowerCase()}`, '');
  e.dataTransfer.effectAllowed = d.step != null ? 'move' : 'copy';
}

/** The payload of a drop, or null when it isn't one of ours. */
export function readDrag(e: DragEvent): DragPayload | null {
  const raw = e.dataTransfer?.getData(DRAG);
  if (!raw) return null;
  try {
    return JSON.parse(raw) as DragPayload;
  } catch {
    return null;
  }
}

const KIND = `${DRAG}-kind-`;

/** The resource kind of a library item being dragged; null for a step or anything else. */
export function dragKind(e: DragEvent): string | null {
  const t = [...(e.dataTransfer?.types ?? [])].find((t) => t.startsWith(KIND));
  return t ? t.slice(KIND.length) : null;
}

/** True while a drag of ours is over the target (its data is hidden until the drop). */
export function dragsOurs(e: DragEvent): boolean {
  return !!e.dataTransfer?.types.includes(DRAG);
}

/** A local file's path, from its `source:/abs/path` id; null for anything else.
 * Names the file to the backend and tells whether a step's media is local:
 * what a page loads is the resource's `src`. */
export function resourcePath(r: Pick<ResourceRef, 'id'>): string | null {
  const rest = r.id.slice(r.id.indexOf(':') + 1);
  return rest.startsWith('/') || rest.startsWith('~') ? rest : null;
}

/** The slides of a text body: apart by a blank line, empty ones dropped. */
export function slidesOf(text: string): string[] {
  return text
    .split(/\n[ \t]*\n/)
    .map((s) => s.trim())
    .filter(Boolean);
}

/** A show is on: the look of the whole plan stays as it is. */
export function showRunning(s: AppSnapshot): boolean {
  return s.inShow;
}

/** `m:ss` for seconds; `h:mm:ss` past an hour. */
export function mmss(seconds: number): string {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = String(seconds % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

/** `5`, `5:00`, `1:05:00` as seconds (a bare number is minutes); null when unreadable. */
export function parseMmss(text: string): number | null {
  const parts = text.trim().split(':');
  if (!parts[0] || parts.some((p) => !/^\d+$/.test(p)) || parts.length > 3) return null;
  const n = parts.map(Number);
  if (n.length === 1) return n[0] * 60;
  if (n.length === 2) return n[0] * 60 + n[1];
  return n[0] * 3600 + n[1] * 60 + n[2];
}

/** `HH:MM` for minutes after midnight. */
export function hhmm(minutes: number): string {
  return `${String(Math.floor(minutes / 60) % 24).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;
}

/** Minutes after midnight from `HH:MM`; null when unreadable. */
export function parseHhmm(text: string): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
  if (!m || +m[1] > 23 || +m[2] > 59) return null;
  return +m[1] * 60 + +m[2];
}

/** The clock source's spec for a clock: what its resource id carries. */
function clockSpec(c: ClockDto): string {
  if (c.mode === 'down') return `down:${c.seconds ?? 0}`;
  if (c.mode === 'until') return `until:${c.minutesOfDay ?? 0}`;
  return c.mode;
}

/** What the editing monitor shows for a step, with the edits not yet saved. */
export interface StepDraft {
  text?: string;
  layout?: TextLayout;
  clock?: ClockDto | null;
  /** The slide shown, of a text step. */
  frame?: number;
}

/**
 * The scene `step` would put on stage, built here so the editing monitor
 * follows every keystroke. A file or link is drawn from its `src`; what only the
 * backend can read (a Bible passage's words, a document's pages) is named,
 * not drawn.
 */
export function stepScene(step: Step, draft: StepDraft = {}): Scene {
  const base: ResourceRef = step.resource ?? {
    id: `step:${step.id}`,
    title: step.title,
    kind: 'text',
    facts: step.kind,
  };
  const scene: Scene = {
    id: step.id,
    title: step.title,
    resource: base,
    src: null,
    media: { type: 'frames', frame: 0, count: 1 },
    page: null,
    frames: [],
    layout: { type: 'one' },
    fadeInMs: null,
    stepId: step.id,
    queued: false,
    textLayout: draft.layout ?? step.textLayout,
    clockHeading: null,
  };
  const clock = draft.clock !== undefined ? draft.clock : step.clock;
  if (clock) {
    scene.resource = { ...base, id: `clock:${clockSpec(clock)}`, kind: 'text' };
    scene.clockHeading = clock.heading ?? null;
    // Held at its start: the monitor shows what the audience first sees.
    scene.media = {
      type: 'timed',
      playback: 'paused',
      positionMs: 0,
      durationMs: clock.mode === 'down' ? (clock.seconds ?? 0) * 1000 : null,
    };
    return scene;
  }
  const text = draft.text ?? step.textBody;
  if (text != null) {
    const slides = slidesOf(text);
    scene.frames = (slides.length ? slides : ['']).map((t, i) => ({ label: String(i + 1), text: t, titled: true }));
    const frame = Math.min(Math.max(draft.frame ?? 0, 0), scene.frames.length - 1);
    scene.media = { type: 'frames', frame, count: scene.frames.length };
    return scene;
  }
  if (base.kind === 'image' || base.kind === 'video' || base.kind === 'web') scene.src = base.src ?? null;
  return scene;
}
