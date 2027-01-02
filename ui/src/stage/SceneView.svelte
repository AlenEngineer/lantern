<!--
  One scene as the audience sees it, in its layout: alone, beside its
  second, or under a lower third's band. Says when its first picture is up,
  or that it can't be. A picture that didn't load is reported, and the
  backdrop is drawn in its place, or a second's title.
  On a dashboard monitor it only shows: silent, it reports nothing, and a
  preview holds a video's first frame.
-->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { LookDto, Scene } from '../lib/types';
  import Backdrop from './Backdrop.svelte';
  import ClockStage from './ClockStage.svelte';
  import MediaStage from './MediaStage.svelte';
  import Picture from './Picture.svelte';
  import { drawn, drawnSecond, frame, pictureFailed, reference, type Broken, type Report } from './scene';
  import TextStage from './TextStage.svelte';
  import YouTubeStage from './YouTubeStage.svelte';

  interface Props {
    scene: Scene;
    look: LookDto;
    unit: number;
    fadeMs: number;
    /** How long its sound takes to come or go, where that isn't `fadeMs`. */
    soundMs?: number;
    audible?: boolean;
    report?: Report;
    onready?: (loaded: boolean) => void;
    onbroken?: (broken: Broken) => void;
    /** A dashboard monitor's miniature: never heard, never the authority on playback. */
    monitor?: 'preview' | 'program';
  }
  let { scene, look, unit, fadeMs, soundMs, audible: stageAudible = false, report: stageReport, onready = () => {}, onbroken, monitor }: Props = $props();

  const audible = $derived(!monitor && stageAudible);
  const report: Report = (r) => {
    if (!monitor) stageReport?.(r);
  };
  const how = $derived(drawn(scene));
  const layout = $derived(scene.layout);
  let broken = $state.raw<Broken>({ main: null, second: null });
  const gone = $derived(how === 'picture' && scene.src === broken.main);
  const second = $derived(layout.type === 'one' ? null : drawnSecond(layout.second, broken.second));
  /** A band is a quarter of the stage: its words are set smaller, to fit more of them. */
  const bandLook = $derived({ ...look, minSize: 24, maxSize: Math.min(look.maxSize, 90) });

  function tried(which: keyof Broken, loaded: boolean, src: string) {
    broken = { ...broken, [which]: loaded ? null : src };
    onbroken?.(broken);
  }
  /** Off, though what it was loading may still end. */
  let left = false;
  onDestroy(() => (left = true));
  function mainTried(loaded: boolean, src: string) {
    // The page or scene before, heard of late: the one on now is still to come.
    if (left || src !== scene.src) return;
    tried('main', loaded, src);
    const failed = loaded ? null : pictureFailed(scene);
    if (failed) report(failed);
    onready(loaded);
  }
  const secondTried = (loaded: boolean, src: string) => {
    if (!left) tried('second', loaded, src);
  };

  onMount(() => {
    if (how !== 'picture' && how !== 'video' && how !== 'youtube') onready(true);
  });
</script>

<div class="scene" class:beside={layout.type === 'beside'}>
  <!-- Under all but a lone picture, which has its own ground: what this fades in over never shows past its edges. -->
  {#if layout.type === 'beside' || how !== 'picture' || gone}
    <Backdrop {look} />
  {/if}
  <div class="main">
    {#if how === 'picture'}
      <Picture src={gone ? null : scene.src} {fadeMs} background={look.background} onready={mainTried} />
    {:else if how === 'video'}
      <MediaStage {scene} video {audible} fadeMs={soundMs ?? fadeMs} {report} {onready} {monitor} />
    {:else if how === 'youtube'}
      <YouTubeStage {scene} {audible} fadeMs={soundMs ?? fadeMs} {report} {onready} monitor={!!monitor} />
    {:else if how === 'text'}
      <TextStage
        text={frame(scene)?.text ?? ''}
        titled={frame(scene)?.titled}
        reference={reference(scene)}
        layout={scene.textLayout}
        {look}
        {unit}
        {fadeMs}
        split={layout.type === 'beside' ? 960 : 1920}
      />
    {:else if how === 'clock' || how === 'timer' || how === 'countdown'}
      <ClockStage kind={how} {scene} {look} {unit} heading={scene.clockHeading?.trim() || null} />
    {/if}
  </div>
  {#if second && layout.type === 'beside'}
    <div class="second">
      {#if 'picture' in second}
        <Picture src={second.picture} {fadeMs} background={look.background} onready={secondTried} />
      {:else}
        <TextStage text={second.text} reference={second.reference} {look} {unit} {fadeMs} />
      {/if}
    </div>
  {:else if second}
    <div
      class="band"
      style:--band={look.band ?? 'var(--primary-container)'}
    >
      {#if 'picture' in second}
        <Picture src={second.picture} {fadeMs} background="transparent" onready={secondTried} />
      {:else}
        {@const cite = look.noReference ? null : second.reference}
        <TextStage text={cite ? `${cite}\n${second.text}` : second.text} look={bandLook} {unit} {fadeMs} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .scene,
  .main {
    position: absolute;
    inset: 0;
  }
  .beside .main {
    right: 50%;
  }
  .second {
    position: absolute;
    inset: 0 0 0 50%;
  }
  .band {
    position: absolute;
    inset: auto 0 0 0;
    height: 26%;
    background: color-mix(in srgb, var(--band) 72%, transparent);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
</style>
