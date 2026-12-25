// Shared helpers for the dashboard: time formatting, resource icons, and
// one place where a failed backend call becomes a visible toast.

import { ipc, on } from '../lib/ipc';
import type { ResourceRef, SearchGroup, SearchHit, SearchResponse } from '../lib/types';

export const toast = $state<{ text: string | null }>({ text: null });
let toastTimer: ReturnType<typeof setTimeout> | undefined;

function say(text: string, ms: number): void {
  toast.text = text;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toast.text = null), ms);
}

/** Runs a backend call; a failure shows as a toast instead of vanishing. */
export function call(p: Promise<unknown>): void {
  p.catch((e) => say(String(e), 4000));
}

/** Ends the show, and says where its changes are when no plan has them. */
export function endShow(): void {
  call(
    ipc.endShow().then((left: unknown) => {
      if (typeof left === 'string') say(left, 12_000);
    }),
  );
}

/** 125000 → "2:05"; 3725000 → "1:02:05". */
export function fmtMs(ms: number | null | undefined): string {
  if (ms == null) return '—';
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

/** The glyph for a resource: its source's for the clock and the Bibles
 * (both are text), else its kind's. */
export function resourceIcon(r: Pick<ResourceRef, 'id' | 'kind'>): string {
  const source = r.id.slice(0, r.id.indexOf(':'));
  if (source === 'clock') return 'clock';
  if (source.startsWith('bible')) return 'book';
  switch (r.kind) {
    case 'image':
      return 'image';
    case 'video':
      return 'film';
    case 'audio':
      return 'music';
    case 'text':
      return 'text';
    case 'web':
      return 'globe';
    default:
      return 'doc';
  }
}

const builtinBangs: Record<string, { icon: string; label: string }> = {
  b: { icon: 'book', label: 'Bible' },
  f: { icon: 'folder', label: 'All folders' },
  yt: { icon: 'youtube', label: 'YouTube' },
  gi: { icon: 'image', label: 'Images' },
  t: { icon: 'clock', label: 'Time' },
  x: { icon: 'pencil', label: 'Text' },
};

/** How a bang (without its `!`) is drawn: a built-in's glyph and short
 * name, or a folder's glyph and the bang itself. */
export function bangGlyph(bang: string): { icon: string; label: string } {
  return builtinBangs[bang] ?? { icon: 'folder', label: `!${bang}` };
}

/**
 * A typed `!bang` at the start of `text`, made a chip: at once when no
 * other bang starts with it, else once a space (or `confirm`, a Tab) ends
 * it, so `!g` still lets `!gi` be typed. Null when there is none to make.
 */
export function promoteBang(text: string, bangs: readonly string[], confirm: boolean): { bang: string; rest: string } | null {
  const m = /^!(\S+)(\s[\s\S]*)?$/.exec(text);
  if (!m) return null;
  const bang = m[1].toLowerCase();
  if (!bangs.includes(bang)) return null;
  const ended = m[2] !== undefined || confirm;
  if (!ended && bangs.some((b) => b !== bang && b.startsWith(bang))) return null;
  return { bang, rest: (m[2] ?? '').trimStart() };
}

/** A bang's tooltip: `Bible (!b)`, or a folder's name, `himnario (!h)`. */
export function bangTitle(bang: string, response: SearchResponse | null): string {
  const name = builtinBangs[bang]?.label ?? response?.bangs.find((b) => b.bang === bang)?.name ?? '';
  return name ? `${name} (!${bang})` : `!${bang}`;
}

/** Whether a bang is one of the built-ins, drawn by its icon alone. */
export function builtinBang(bang: string): boolean {
  return bang in builtinBangs;
}

/** The bangs to offer before the backend has named its own. */
export const FALLBACK_BANGS = ['b', 'f', 'yt', 'gi', 't', 'x'];

/** "1 step", "4 steps". */
export function stepCount(n: number): string {
  return `${n} ${n === 1 ? 'step' : 'steps'}`;
}

/** True when keys typed now belong to a text field, not to the show. */
export function typing(): boolean {
  const el = document.activeElement;
  return (
    el instanceof HTMLInputElement ||
    el instanceof HTMLTextAreaElement ||
    el instanceof HTMLSelectElement ||
    (el instanceof HTMLElement && el.isContentEditable)
  );
}

/**
 * One caller's view of the shared `search` event: it keeps only the
 * responses to its own calls, so the palette and the library never see
 * each other's results. An event may land before its call returns the seq.
 */
export function searchFeed() {
  let seq = -1;
  const early = new Map<number, SearchResponse>();
  const feed = $state<{ response: SearchResponse | null }>({ response: null });
  const unlisten = on('search', (r) => {
    if (r.seq === seq) feed.response = r;
    else if (r.seq > seq) early.set(r.seq, r);
  });
  return {
    feed,
    run(text: string, enter: boolean) {
      ipc.search(text, enter).then((s) => {
        seq = s;
        const r = early.get(s);
        if (r) feed.response = r;
        for (const k of early.keys()) if (k <= s) early.delete(k);
      }, (e) => call(Promise.reject(e)));
    },
    stop: () => void unlisten.then((f) => f()),
  };
}

/** The year in a translation's name, "RVG 2004", or -1. */
function year(name: string): number {
  return Number(/\b(1[5-9]|20)\d\d\b/.exec(name)?.[0] ?? -1);
}

const ALL = '*';

/**
 * Which Bible translation a `!b` search shows: with more than one, the
 * newest (by the year in its name, else the first listed) until the
 * operator picks another, or all of them. One per caller; call while a
 * component initializes.
 */
export function translationFilter(response: () => SearchResponse | null) {
  let picked = $state<string | null>(null);
  const list = $derived.by((): SearchGroup[] => {
    const r = response();
    if (r?.parsedScope.type !== 'bang' || r.parsedScope.bang !== 'b' || r.groups.length < 2) return [];
    return [...r.groups].sort((a, b) => year(b.name) - year(a.name));
  });
  /** The source shown, or null for all. */
  const active = $derived(
    !list.length || picked === ALL ? null : list.some((g) => g.sourceId === picked) ? picked : list[0].sourceId,
  );
  return {
    /** The translations to choose from; empty when there is no choice. */
    get list() {
      return list;
    },
    get active() {
      return active;
    },
    /** A translation's source, or null for all. */
    pick(sourceId: string | null) {
      picked = sourceId ?? ALL;
    },
    keeps(hit: SearchHit): boolean {
      return !active || hit.sourceId === active;
    },
  };
}
