<!--
  The sound the plan plays apart from the program, unseen: lowered while
  another sound is on, and out with the program when the plan fades both.
  Taken off, it stays until it has faded over `fadeMs`.
-->
<script lang="ts">
  import type { CompanionSoundDto } from '../lib/types';
  import { fader, type Fader } from './playback';

  interface Props {
    sound: CompanionSoundDto;
    muted: boolean;
    /** It is fading out with the program, over this long. */
    leavingMs: number | null;
    fadeMs: number;
  }
  let { sound, muted, leavingMs, fadeMs }: Props = $props();

  const DUCK = 0.25;
  const RAMP_MS = 400;

  let el = $state<HTMLAudioElement>();
  let volume: Fader | undefined;
  /** What it is heard at when it isn't leaving. */
  let full = 1;

  $effect(() => {
    const m = el;
    if (!m) return;
    m.muted = muted;
    if (!muted) m.play().catch(() => {});
    full = sound.ducked ? DUCK : 1;
    const target = leavingMs === null ? full : 0;
    // A fresh sound starts at its level; a playing one glides to the new one.
    volume ??= fader((v) => (m.volume = v), target);
    volume.to(target, leavingMs ?? RAMP_MS);
  });
  $effect(() => () => volume?.stop());

  // `leave` counts its time from full volume: a lowered sound takes as long.
  const leave = (_: Element) => volume?.leave(fadeMs / full) ?? {};
</script>

<audio bind:this={el} src={sound.src} autoplay {muted} out:leave|global></audio>
