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

export interface Fader {
  to(level: number, ms: number): void;
  /** An `out:` transition that keeps a player until what is left of its sound has faded, over `ms` from full. */
  leave(ms: number): TransitionConfig;
  stop(): void;
}

/** Ramps a 0–1 level. Timers, not animation frames, so it runs in a hidden window too. */
export function fader(apply: (level: number) => void, level: number): Fader {
  let timer = 0;
  let aim = level;
  let over = 0;
  apply(level);
  return {
    to(target, ms) {
      // Asked again for the ramp it is on, it goes on: starting over would draw it out.
      if (target === aim && ms === over) return;
      aim = target;
      over = ms;
      clearTimeout(timer);
      if (target === level) return;
      const from = level;
      const start = performance.now();
      const step = () => {
        const t = Math.min(1, (performance.now() - start) / Math.max(ms, AUDIO_MIN_MS));
        level = from + (target - from) * t;
        apply(level);
        if (t < 1) timer = window.setTimeout(step, 16);
      };
      step();
    },
    leave(ms) {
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
