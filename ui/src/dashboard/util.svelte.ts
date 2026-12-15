// Shared helpers for the dashboard: time formatting, resource icons, and
// one place where a failed backend call becomes a visible toast.

import { ipc, on } from '../lib/ipc';
import type { ResourceKind, SearchResponse } from '../lib/types';

export const toast = $state<{ text: string | null }>({ text: null });
let toastTimer: ReturnType<typeof setTimeout> | undefined;

/** Runs a backend call; a failure shows as a toast instead of vanishing. */
export function call(p: Promise<unknown>): void {
  p.catch((e) => {
    toast.text = String(e);
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast.text = null), 4000);
  });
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

export function kindIcon(kind: ResourceKind): string {
  switch (kind) {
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
    case 'document':
    case 'presentation':
      return 'doc';
    default:
      return kind.includes('bible') ? 'book' : 'doc';
  }
}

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
