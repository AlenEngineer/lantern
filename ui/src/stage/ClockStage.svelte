<!--
  The time of day, a timer counting up, or a countdown, in large tabular
  figures. A timer or countdown runs from the scene's timed position.
-->
<script lang="ts">
  import type { LookDto, Scene } from '../lib/types';
  import { length } from './scene';

  interface Props {
    kind: 'clock' | 'timer' | 'countdown';
    scene: Scene;
    look: LookDto;
    unit: number;
  }
  let { kind, scene, look, unit }: Props = $props();

  /** How much larger than the look's largest text the figures are set. */
  const SCALE = 2;
  const time = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });

  let now = $state(Date.now());
  $effect(() => {
    let timer = 0;
    const tick = () => {
      now = Date.now();
      timer = window.setTimeout(tick, 1000 - (now % 1000));
    };
    tick();
    return () => clearTimeout(timer);
  });

  /** Where it stood, and since when: a stage update that leaves it as it was keeps the count running. */
  let anchor = { positionMs: 0, playing: true, at: Date.now() };
  const elapsed = $derived.by(() => {
    const m = scene.media;
    if (m.type === 'timed') {
      const playing = m.playback === 'playing';
      if (m.positionMs !== anchor.positionMs || playing !== anchor.playing)
        anchor = { positionMs: m.positionMs, playing, at: Date.now() };
    }
    return anchor.positionMs + (anchor.playing ? now - anchor.at : 0);
  });

  const shown = $derived.by(() => {
    if (kind === 'clock') return time.format(now);
    if (kind === 'timer') return length(elapsed);
    const total = scene.media.type === 'timed' ? (scene.media.durationMs ?? 0) : 0;
    return length(Math.ceil((total - elapsed) / 1000) * 1000);
  });
</script>

<div
  class="clock"
  style:color={look.text}
  style:font-size="{look.maxSize * SCALE * unit}px"
  style:font-family={look.font ? `"${look.font}", var(--ui)` : null}
>
  {shown}
</div>

<style>
  .clock {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    text-shadow: 0 2px 18px rgba(0, 0, 0, 0.85);
  }
</style>
