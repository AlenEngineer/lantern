<!--
  A local video or sound. Follows the backend's play, pause and seek, ramps
  its volume to silence when muted or when a cover takes the sound, and
  tells the backend its length, where it is about once a second, and when
  it ends or fails. Taken off, it stays until its sound has faded, and
  reports nothing more. On a dashboard monitor it is always muted, and a
  preview holds its first frame instead of following.
-->
<script lang="ts">
  import type { Scene } from '../lib/types';
  import { fader, follow, type Fader, type Player } from './playback';
  import { asset, type Report } from './scene';

  interface Props {
    scene: Scene;
    video: boolean;
    audible: boolean;
    fadeMs: number;
    report: Report;
    onready?: () => void;
    monitor?: 'preview' | 'program';
  }
  let { scene, video, audible, fadeMs, report: tell, onready, monitor }: Props = $props();

  let leaving = false;
  const report: Report = (r) => {
    if (!leaving) tell(r);
  };

  const POSITION_EVERY_MS = 1000;
  let el = $state<HTMLMediaElement>();
  let lastPosition = 0;

  const still = $derived(monitor === 'preview');
  const src = $derived(scene.src ? asset(scene.src) + (still ? '#t=1' : '') : undefined);
  let thumbBroken = $state(false);
  $effect(() => {
    void scene.resource.thumb;
    thumbBroken = false;
  });
  const poster = $derived(still && video && !thumbBroken ? scene.resource.thumb : null);

  function player(m: HTMLMediaElement): Player {
    return {
      playing: () => !m.paused || m.ended,
      play: () =>
        void m.play().catch((e: unknown) => {
          if (e instanceof DOMException && e.name === 'AbortError') return;
          report({ type: 'failed', reason: e instanceof Error ? e.message : String(e) });
        }),
      pause: () => m.pause(),
      positionMs: () => m.currentTime * 1000,
      seek: (ms) => (m.currentTime = ms / 1000),
    };
  }

  $effect(() => {
    if (el && monitor) el.muted = true;
  });

  $effect(() => {
    if (el && !still) follow(player(el), scene.media);
  });

  let volume: Fader | undefined;
  $effect(() => {
    const target = audible ? 1 : 0;
    const m = el;
    if (!m || monitor) return;
    volume ??= fader((v) => (m.volume = v), target);
    volume.to(target, fadeMs);
  });
  $effect(() => () => volume?.stop());

  function leave(_: Element) {
    leaving = true;
    return volume?.leave(fadeMs) ?? {};
  }

  function position(m: HTMLMediaElement) {
    lastPosition = performance.now();
    report({ type: 'position', positionMs: Math.round(m.currentTime * 1000) });
  }

  function failed(m: HTMLMediaElement) {
    report({ type: 'failed', reason: m.error?.message || 'the file could not be played' });
    onready?.();
  }
</script>

{#if poster}
  <img
    class="poster"
    src={poster}
    alt=""
    draggable="false"
    onload={() => onready?.()}
    onerror={() => (thumbBroken = true)}
  />
{:else}
  <svelte:element
    this={video ? 'video' : 'audio'}
    bind:this={el}
    {src}
    muted={!!monitor}
    preload={still ? 'metadata' : 'auto'}
    playsinline
    disablepictureinpicture
    onloadedmetadata={(e: Event) => {
      const d = (e.currentTarget as HTMLMediaElement).duration;
      report({ type: 'timeline', durationMs: Number.isFinite(d) ? Math.round(d * 1000) : null });
    }}
    onloadeddata={() => onready?.()}
    ontimeupdate={(e: Event) => {
      if (performance.now() - lastPosition >= POSITION_EVERY_MS) position(e.currentTarget as HTMLMediaElement);
    }}
    onseeked={(e: Event) => position(e.currentTarget as HTMLMediaElement)}
    onpause={(e: Event) => position(e.currentTarget as HTMLMediaElement)}
    onended={() => report({ type: 'ended' })}
    onerror={(e: Event) => failed(e.currentTarget as HTMLMediaElement)}
    out:leave|global
  ></svelte:element>
{/if}

<style>
  video,
  .poster {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  audio {
    display: none;
  }
</style>
