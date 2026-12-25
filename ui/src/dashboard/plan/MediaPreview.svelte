<!--
  A local video or sound played right here in Plan Mode, to check it before
  the show: a plain <video> or <audio> of this window, never the stage's.
  It stops when the step changes (the panel keys it by step) or goes away.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade } from 'svelte/transition';
  import type { LookDto, ResourceRef, Scene } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import Monitor from '../Monitor.svelte';
  import { mmss } from './plan';

  interface Props {
    scene: Scene;
    resource: ResourceRef;
    /** Its loopback URL. */
    src: string;
    look: LookDto;
    textScale: number;
    /** Drawn over the screen, such as a drop hint. */
    children?: Snippet;
  }
  let { scene, resource, src, look, textScale, children }: Props = $props();

  const video = $derived(resource.kind === 'video');
  /** The monitor draws the backdrop and names a sound; the video is ours, not its. */
  const shown = $derived<Scene>(video ? { ...scene, src: null } : scene);

  let el = $state<HTMLMediaElement>();
  let paused = $state(true);
  let time = $state(0);
  let duration = $state(0);
  let muted = $state(false);
  let volume = $state(1);

  const length = $derived(Number.isFinite(duration) ? duration : 0);
  const clock = (s: number) => mmss(Math.max(0, Math.floor(Number.isFinite(s) ? s : 0)));

  // Let go of the file when the step changes or the panel closes.
  $effect(() => {
    const m = el;
    if (!m) return;
    return () => {
      m.pause();
      m.removeAttribute('src');
      m.load();
    };
  });

  function toggle() {
    if (!el) return;
    if (el.paused) el.play().catch(() => {});
    else el.pause();
  }
</script>

<Monitor scene={shown} role="stage" {look} {textScale}>
  {#if video}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      class="vid"
      bind:this={el}
      {src}
      poster={resource.thumb ?? undefined}
      preload="metadata"
      playsinline
      bind:paused
      bind:currentTime={time}
      bind:duration
      bind:muted
      bind:volume
    ></video>
    <button class="hit" aria-label={paused ? 'Play' : 'Pause'} onclick={toggle}>
      {#if paused}<span class="big" transition:fade={{ duration: 180 }}><Icon name="play" size={22} /></span>{/if}
    </button>
  {:else}
    <div class="aud">
      <button class="card popup-surface" aria-label={paused ? 'Play' : 'Pause'} onclick={toggle}>
        <span class="disc"><Icon name={paused ? 'play' : 'pause'} size={20} /></span>
        <span class="nm">
          <b>{resource.title}</b>
          <small>{paused ? 'Plays here only, not on stage' : 'Playing here only'}</small>
        </span>
      </button>
    </div>
  {/if}
  {@render children?.()}
</Monitor>

{#if !video}
  <audio
    bind:this={el}
    {src}
    preload="metadata"
    bind:paused
    bind:currentTime={time}
    bind:duration
    bind:muted
    bind:volume
  ></audio>
{/if}

<div class="transport">
  <button class="ic" aria-label={paused ? 'Play' : 'Pause'} onclick={toggle}>
    <Icon name={paused ? 'play' : 'pause'} size={14} />
  </button>
  <input
    class="scrub"
    type="range"
    min="0"
    max={length}
    step="0.1"
    disabled={!length}
    aria-label="Position"
    style:--p="{length ? (time / length) * 100 : 0}%"
    bind:value={time}
  />
  <span class="t num">{clock(time)} / {clock(length)}</span>
  <button class="ic" aria-label={muted ? 'Unmute' : 'Mute'} onclick={() => (muted = !muted)}>
    {#if muted || volume === 0}
      <Icon name="mute" size={14} />
    {:else}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d="M11 5 6 9H3v6h3l5 4z" /><path d="M15.5 8.5a5 5 0 0 1 0 7" /><path d="M18.5 5.5a9 9 0 0 1 0 13" />
      </svg>
    {/if}
  </button>
  <input
    class="scrub vol"
    type="range"
    min="0"
    max="1"
    step="0.05"
    aria-label="Volume"
    style:--p="{(muted ? 0 : volume) * 100}%"
    bind:value={volume}
    oninput={() => (muted = false)}
  />
</div>

<style>
  .vid {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: var(--stage-black);
  }
  .hit {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    cursor: pointer;
  }
  .hit:focus-visible {
    outline: 0;
    box-shadow: inset 0 0 0 2px var(--primary);
  }
  /* The play glyph (Icon's 'M5 3l9 5-9 5z' on 16×16) is already optically
     centred: its centroid sits on the box's centre, and its bounding box
     ~2px right of it at this size. So no padding nudges it further. */
  .big {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    transition: transform 0.14s cubic-bezier(0.2, 0.6, 0.3, 1);
    color: var(--on-surface);
    background: var(--popup-bg);
    -webkit-backdrop-filter: var(--popup-blur);
    backdrop-filter: var(--popup-blur);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--on-surface) 14%, transparent);
  }
  .hit:hover .big {
    transform: scale(1.04);
  }
  .hit:active .big {
    transform: scale(0.95);
    transition-duration: 0.06s;
  }
  .disc {
    transition: transform 0.14s cubic-bezier(0.2, 0.6, 0.3, 1);
  }
  .card:hover .disc {
    transform: scale(1.04);
  }
  .card:active .disc {
    transform: scale(0.95);
  }
  .aud {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--surface-container-lowest) 35%, transparent);
  }
  .card {
    display: flex;
    align-items: center;
    gap: 14px;
    max-width: min(78%, 420px);
    padding: 14px 20px 14px 14px;
  }
  .disc {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    color: var(--on-primary);
    background: var(--primary);
  }
  .nm {
    min-width: 0;
  }
  .nm b,
  .nm small {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .nm b {
    font-size: 14px;
    font-weight: 650;
  }
  .nm small {
    margin-top: 2px;
    font-size: 11.5px;
    color: var(--on-surface-variant);
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    margin-top: 10px;
    padding: 0 10px 0 4px;
    border-radius: 10px;
    background: var(--surface-container-low);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .ic {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--on-surface-variant);
  }
  .ic:hover {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 7%, transparent);
  }
  .t {
    flex: none;
    font-size: 11.5px;
    color: var(--outline);
  }
  .scrub {
    flex: 1;
    min-width: 0;
    height: 4px;
    margin: 0;
    border-radius: 2px;
    appearance: none;
    -webkit-appearance: none;
    background: linear-gradient(
      to right,
      var(--primary) var(--p),
      color-mix(in srgb, var(--on-surface) 14%, transparent) var(--p)
    );
    cursor: pointer;
  }
  .scrub[disabled] {
    opacity: 0.4;
    cursor: default;
  }
  .scrub::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--on-surface);
  }
  .vol {
    flex: none;
    width: 72px;
  }
</style>
