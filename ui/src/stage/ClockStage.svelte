<!--
  The time of day, a timer counting up, or a countdown, in large tabular
  figures, under its heading if it has one. A timer or countdown runs from
  the scene's timed position; a countdown to a time of day, from the clock.
-->
<script lang="ts">
  import type { LookDto, Scene } from '../lib/types';
  import { clockSpec, length, textFont } from './scene';

  interface Props {
    kind: 'clock' | 'timer' | 'countdown';
    scene: Scene;
    look: LookDto;
    unit: number;
    /** A line set above it, such as "We start in". */
    heading?: string | null;
  }
  let { kind, scene, look, unit, heading = null }: Props = $props();

  const DAY = 24 * 60 * 60 * 1000;
  const spec = $derived(clockSpec(scene) ?? '');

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
    if (spec.startsWith('until:')) {
      // As the backend counts it: past midnight wraps, over half a day away it has passed.
      const at = new Date(now);
      const midnight = new Date(at.getFullYear(), at.getMonth(), at.getDate()).getTime();
      const left = (Number(spec.slice('until:'.length)) * 60_000 - (now - midnight) + DAY) % DAY;
      return length(left > DAY / 2 ? 0 : Math.ceil(left / 1000) * 1000);
    }
    const timed = scene.media.type === 'timed' ? scene.media.durationMs : null;
    const total = timed ?? (spec.startsWith('down:') ? Number(spec.slice('down:'.length)) * 1000 : 0);
    return length(Math.ceil((total - elapsed) / 1000) * 1000);
  });
</script>

<div
  class="clock"
  style:color={look.text}
  style:font-size="{look.maxSize * SCALE * unit}px"
  style:font-family={textFont(look)}
>
  {#if heading}
    <span class="hd" style:font-size="{look.maxSize * 0.36 * unit}px">{heading}</span>
  {/if}
  <span>{shown}</span>
</div>

<style>
  .clock {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    text-shadow: 0 2px 18px rgba(0, 0, 0, 0.85);
  }
  .hd {
    margin-bottom: 0.5em;
    font-weight: 600;
    letter-spacing: 0.22em;
    text-transform: uppercase;
    font-variant-numeric: normal;
    opacity: 0.78;
  }
</style>
