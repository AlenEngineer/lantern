<!--
  A YouTube video in YouTube's own player, framed from the page Rust serves
  it on (a scene's `src`) and kept under the stage's fades,
  band and cover. Follows play, pause and seek like a local video, and
  reports the same way. Offline, or when YouTube refuses, it reports the
  failure and the stage shows the look's colour. A dashboard monitor shows
  its thumbnail under a play badge instead of a second, silent player.
-->
<script lang="ts">
  import type { Scene } from '../lib/types';
  import { fader, follow, type Fader, type Player } from './playback';
  import type { Report } from './scene';
  import { openYouTube, State, type YouTube } from './youtube';

  interface Props {
    scene: Scene;
    audible: boolean;
    fadeMs: number;
    report: Report;
    onready: (loaded: boolean) => void;
    monitor?: boolean;
  }
  let { scene, audible, fadeMs, report, onready, monitor = false }: Props = $props();

  const POSITION_EVERY_MS = 1000;
  let frame = $state<HTMLIFrameElement>();
  const src = $derived(scene.src);
  let yt = $state.raw<YouTube>();
  let failed = $state(false);

  const positionMs = (p: YouTube) => Math.round(p.how.seconds * 1000);

  function player(p: YouTube): Player {
    return {
      playing: () => [State.playing, State.buffering, State.ended].some((s) => s === p.how.state),
      play: () => p.send('playVideo'),
      pause: () => p.send('pauseVideo'),
      positionMs: () => positionMs(p),
      seek(ms) {
        p.how.seconds = ms / 1000;
        p.send('seekTo', ms / 1000, 1);
      },
    };
  }

  function fail(reason: string) {
    failed = true;
    yt = undefined;
    report({ type: 'failed', reason });
    onready(false);
  }

  $effect(() => {
    if (!frame || !src) return;
    let timed = false;
    const timeline = (d: number) => {
      if (timed || !(d > 0)) return;
      timed = true;
      report({ type: 'timeline', durationMs: Math.round(d * 1000) });
    };
    const heard = (p: YouTube, what: 'ready' | 'state') => {
      const { state, duration } = p.how;
      if (what === 'ready') {
        yt = p;
        timeline(duration);
        if (scene.media.type !== 'timed' || scene.media.playback !== 'playing') onready(true);
      }
      if (state === State.playing) (timeline(duration), volume?.start(), onready(true));
      if (state === State.ended) report({ type: 'ended' });
      if (state === State.paused) report({ type: 'position', positionMs: positionMs(p) });
    };
    return openYouTube(frame, src, heard, fail).close;
  });

  $effect(() => {
    if (yt) follow(player(yt), scene.media);
  });

  $effect(() => {
    const p = yt;
    if (!p) return;
    const timer = setInterval(() => {
      if (p.how.state === State.playing) report({ type: 'position', positionMs: positionMs(p) });
    }, POSITION_EVERY_MS);
    return () => clearInterval(timer);
  });

  let volume: Fader | undefined;
  $effect(() => {
    const target = audible ? 1 : 0;
    const p = yt;
    if (!p) return;
    volume ??= fader((v) => p.send('setVolume', Math.round(v * 100)), target, scene.fadeInMs ?? 0);
    volume.to(target, fadeMs);
  });
  $effect(() => () => volume?.stop());

  const leave = (_: Element) => volume?.leave(fadeMs) ?? {};
</script>

{#if monitor}
  <div class="youtube">
    <img src={scene.resource.thumb ?? ''} alt="" onload={() => onready(true)} onerror={() => onready(false)} />
    <svg class="badge" viewBox="0 0 68 48" aria-hidden="true">
      <rect width="68" height="48" rx="12" />
      <path d="M27 14l17 10-17 10z" />
    </svg>
  </div>
{:else}
  <div class="youtube" class:failed out:leave|global>
    <iframe bind:this={frame} title="YouTube" allow="autoplay; encrypted-media"></iframe>
  </div>
{/if}

<style>
  .youtube {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  iframe {
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
  }
  .failed {
    visibility: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .badge {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 136px;
    transform: translate(-50%, -50%);
    opacity: 0.85;
  }
  .badge rect {
    fill: rgba(0, 0, 0, 0.6);
  }
  .badge path {
    fill: #fff;
  }
</style>
