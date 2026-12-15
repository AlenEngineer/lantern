<!--
  A local video or sound. Follows the backend's play, pause and seek, ramps
  its volume to silence when muted or when a cover takes the sound, and
  tells the backend its length, where it is about once a second, and when
  it ends or fails.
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
  }
  let { scene, video, audible, fadeMs, report, onready }: Props = $props();

  const POSITION_EVERY_MS = 1000;
  let el = $state<HTMLMediaElement>();
  let lastPosition = 0;

  const src = $derived(scene.src ? asset(scene.src) : undefined);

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
    if (el) follow(player(el), scene.media);
  });

  let volume: Fader | undefined;
  $effect(() => {
    const target = audible ? 1 : 0;
    const m = el;
    if (!m) return;
    volume ??= fader((v) => (m.volume = v), target);
    volume.to(target, fadeMs);
  });
  $effect(() => () => volume?.stop());

  function position(m: HTMLMediaElement) {
    lastPosition = performance.now();
    report({ type: 'position', positionMs: Math.round(m.currentTime * 1000) });
  }

  function failed(m: HTMLMediaElement) {
    report({ type: 'failed', reason: m.error?.message || 'the file could not be played' });
    onready?.();
  }
</script>

<svelte:element
  this={video ? 'video' : 'audio'}
  bind:this={el}
  {src}
  preload="auto"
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
></svelte:element>

<style>
  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  audio {
    display: none;
  }
</style>
