<!--
  One scene as the audience sees it, in its layout: alone, beside its
  second, or under a lower third's band. Says when its first picture is up.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { LookDto, Scene } from '../lib/types';
  import Backdrop from './Backdrop.svelte';
  import ClockStage from './ClockStage.svelte';
  import MediaStage from './MediaStage.svelte';
  import Picture from './Picture.svelte';
  import { drawn, frame, reference, youtubeId, type Report } from './scene';
  import TextStage from './TextStage.svelte';
  import YouTubeStage from './YouTubeStage.svelte';

  interface Props {
    scene: Scene;
    look: LookDto;
    unit: number;
    fadeMs: number;
    audible: boolean;
    report: Report;
    onready: () => void;
  }
  let { scene, look, unit, fadeMs, audible, report, onready }: Props = $props();

  const how = $derived(drawn(scene));
  const layout = $derived(scene.layout);

  onMount(() => {
    if (how !== 'picture' && how !== 'video' && how !== 'youtube') onready();
  });
</script>

<div class="scene" class:beside={layout.type === 'beside'}>
  {#if layout.type === 'beside'}
    <Backdrop {look} />
  {/if}
  <div class="main">
    {#if how === 'picture' && scene.src}
      <Picture src={scene.src} {fadeMs} background={look.background} {onready} />
    {:else if how === 'video'}
      <MediaStage {scene} video {audible} {fadeMs} {report} {onready} />
    {:else if how === 'youtube'}
      <YouTubeStage id={youtubeId(scene) ?? ''} {scene} {audible} {fadeMs} {report} {onready} />
    {:else}
      {#if layout.type !== 'beside'}
        <Backdrop {look} />
      {/if}
      {#if how === 'text'}
        <TextStage text={frame(scene)?.text ?? ''} reference={reference(scene)} {look} {unit} {fadeMs} />
      {:else if how === 'clock' || how === 'timer' || how === 'countdown'}
        <ClockStage kind={how} {scene} {look} {unit} />
      {/if}
    {/if}
  </div>
  {#if layout.type === 'beside'}
    <div class="second">
      <TextStage text={layout.second.title} {look} {unit} {fadeMs} />
    </div>
  {:else if layout.type === 'lower_third'}
    <div
      class="band"
      style:--band={look.band ?? 'var(--primary-container)'}
    >
      <TextStage text={layout.second.title} {look} {unit} {fadeMs} />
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
