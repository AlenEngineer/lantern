// Show, don't tell: what the Style tab changes lights up in the outline, and
// a change that saved pulses where it landed. Plan Mode holds one of these
// and hands it to its panels.

import { call } from '../util.svelte';

export type StyleScope = 'slide' | 'section' | 'plan';
export type Flash = { scope: StyleScope; targetId?: number; seq: number };

export class PlanFeedback {
  /** What the Style tab dresses while it is open, else null. */
  styleScope = $state<StyleScope | null>(null);
  /** The last change that saved. */
  flash = $state<Flash | null>(null);
  /** The last save of a text step's words or layout. */
  textSaved = $state<{ stepId: number; seq: number } | null>(null);
  /** Done once every change tracked so far is answered. */
  settled: Promise<void> = Promise.resolve();

  saved(scope: StyleScope, targetId?: number) {
    this.flash = { scope, targetId, seq: (this.flash?.seq ?? 0) + 1 };
  }

  /** `call(p)`, then pulse `scope` once it succeeds. */
  track(p: Promise<unknown>, scope: StyleScope, targetId?: number) {
    this.settled = Promise.all([this.settled, call(p.then(() => this.saved(scope, targetId)))]).then(() => {});
  }
}

/** Replays `cls`'s CSS animation each time `key` changes to a value; null does nothing. */
export function replay(node: HTMLElement, [cls, key]: [string, string | number | null]) {
  const end = (e: AnimationEvent) => e.target === node && node.classList.remove(cls);
  node.addEventListener('animationend', end);
  // A key already set when the element appears is old news: no replay.
  let last = key;
  const run = (k: string | number | null) => {
    if (k == null || k === last) return;
    last = k;
    node.classList.remove(cls);
    void node.offsetWidth; // restart the animation
    node.classList.add(cls);
  };
  return {
    update([, k]: [string, string | number | null]) {
      run(k);
    },
    destroy() {
      node.removeEventListener('animationend', end);
    },
  };
}
