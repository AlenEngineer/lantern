// What a <video>/<audio> element and a YouTube player share: following the
// backend's timed state, and ramping volume so a cover or mute never clicks.

import type { TransitionConfig } from 'svelte/transition';
import type { MediaState } from '../lib/types';

export interface Player {
  /** Playing, or at its end: either way a "playing" state needs no play. */
  playing(): boolean;
  play(): void;
  pause(): void;
  positionMs(): number;
  seek(ms: number): void;
}

/** Further apart than this, the backend asked for a seek; closer is report lag. */
const DRIFT_MS = 2000;
/** Even a cut fades sound this long, so it never clicks. */
export const AUDIO_MIN_MS = 150;

export function follow(player: Player, media: MediaState): void {
  if (media.type !== 'timed') return;
  const sought = Math.abs(player.positionMs() - media.positionMs) > DRIFT_MS;
  if (sought) player.seek(media.positionMs);
  const play = media.playback === 'playing';
  if (play && (sought || !player.playing())) player.play();
  else if (!play && player.playing()) player.pause();
}

/** Plays `m`, and says why where it can't. */
export function play(m: HTMLMediaElement, failed: (reason: string) => void): void {
  m.play().catch((e: unknown) => {
    if (e instanceof DOMException && e.name === 'AbortError') return;
    failed(e instanceof Error ? e.message : String(e));
  });
}

export interface Fader {
  to(level: number, ms: number): void;
  /** It is playing: a fade in starts now, not while it was still loading. */
  start(): void;
  /** An `out:` transition that keeps a player until what is left of its sound has faded, over `ms` from full. */
  leave(ms: number): TransitionConfig;
  stop(): void;
}

/** Ramps a 0–1 level, from silence over `inMs` when that is set, once started.
 * Timers, not animation frames, so it runs in a hidden window too. */
export function fader(apply: (level: number) => void, level: number, inMs = 0): Fader {
  let timer = 0;
  let aim = level;
  let over = inMs;
  /** Held silent until it plays, to come up from there. */
  let held = inMs > 0;
  if (held) level = 0;
  apply(level);
  function ramp() {
    clearTimeout(timer);
    if (aim === level) return;
    const from = level;
    const [target, ms] = [aim, over];
    const start = performance.now();
    const step = () => {
      const t = Math.min(1, (performance.now() - start) / Math.max(ms, AUDIO_MIN_MS));
      level = from + (target - from) * t;
      apply(level);
      if (t < 1) timer = window.setTimeout(step, 16);
    };
    step();
  }
  return {
    to(target, ms) {
      // Asked again for the level it is on its way to, it goes on: starting over would draw
      // it out, or cut its fade in short. Only silence may be wanted sooner than it was.
      if (target === aim && (target > 0 || ms === over)) return;
      aim = target;
      if (held) return;
      over = ms;
      ramp();
    },
    start() {
      if (!held) return;
      held = false;
      ramp();
    },
    leave(ms) {
      held = false;
      aim = 0;
      clearTimeout(timer);
      const from = level;
      return {
        duration: from > 0 ? Math.max(ms * from, AUDIO_MIN_MS) : 0,
        tick: (t) => apply((level = from * t)),
      };
    },
    stop: () => clearTimeout(timer),
  };
}
