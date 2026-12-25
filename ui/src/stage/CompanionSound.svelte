<!--
  A sound the plan plays apart from the program, unseen: up over its fade
  in, at the level the plan gives it, and out with the program when the plan
  fades both. It tells the backend when it ends or fails, as a step may go on
  then. Taken off, it stays until it has faded over `fadeMs`.
-->
<script lang="ts">
  import type { CompanionSoundDto } from '../lib/types';
  import { fader, play, type Fader } from './playback';
  import type { Report } from './scene';

  interface Props {
    sound: CompanionSoundDto;
    muted: boolean;
    /** It is fading out with the program, over this long. */
    leavingMs: number | null;
    fadeMs: number;
    report: Report;
  }
  let { sound, muted, leavingMs, fadeMs, report: tell }: Props = $props();

  // Once replaced, its props are those of the sound after it: it has nothing more to say.
  let leaving = false;
  const report: Report = (r) => {
    if (!leaving) tell(r);
  };
  const failed = (reason: string) => report({ type: 'failed', reason });

  const RAMP_MS = 400;

  let el = $state<HTMLAudioElement>();
  let volume: Fader | undefined;
  /** What it is heard at when it isn't leaving. */
  let full = 1;

  $effect(() => {
    const m = el;
    if (!m) return;
    m.muted = muted;
    if (!muted) play(m, failed);
    full = sound.volume;
    const target = leavingMs === null ? full : 0;
    // A fresh sound comes up to its level; a playing one glides to the new one.
    volume ??= fader((v) => (m.volume = v), target, sound.fadeInMs);
    volume.to(target, leavingMs ?? RAMP_MS);
  });
  $effect(() => () => volume?.stop());

  function leave(_: Element) {
    leaving = true;
    // It counts its time from full volume: a lowered sound takes as long.
    return volume?.leave(fadeMs / full) ?? {};
  }
</script>

<audio
  bind:this={el}
  src={sound.src}
  autoplay
  {muted}
  onplaying={() => volume?.start()}
  onended={() => report({ type: 'ended' })}
  onerror={() => failed(el?.error?.message || 'the file could not be played')}
  out:leave|global
></audio>
