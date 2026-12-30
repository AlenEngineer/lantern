<!--
  A YouTube video in YouTube's own player, kept under the stage's fades,
  band and cover. Follows play, pause and seek like a local video, and
  reports the same way. Offline, or when YouTube refuses, it reports the
  failure and the stage shows the look's colour. A dashboard monitor shows
  its thumbnail under a play badge instead of a second, silent player.
-->
<script lang="ts">
  import type { Scene } from '../lib/types';
  import { fader, follow, type Fader, type Player } from './playback';
  import type { Report } from './scene';
  import { loadYouTube, State, type YTPlayer } from './youtube';

  interface Props {
    id: string;
    scene: Scene;
    audible: boolean;
    fadeMs: number;
    report: Report;
    onready: (loaded: boolean) => void;
    monitor?: boolean;
  }
  let { id, scene, audible, fadeMs, report, onready, monitor = false }: Props = $props();

  const thumb = $derived(scene.resource.thumb || `https://i.ytimg.com/vi/${id}/hqdefault.jpg`);

  const POSITION_EVERY_MS = 1000;
  let host = $state<HTMLDivElement>();
  let yt = $state<YTPlayer>();
  let failed = $state(false);

  const playing = (p: YTPlayer) => {
    const s = p.getPlayerState();
    return s === State.playing || s === State.buffering || s === State.ended;
  };

  function player(p: YTPlayer): Player {
    return {
      playing: () => playing(p),
      play: () => p.playVideo(),
      pause: () => p.pauseVideo(),
      positionMs: () => p.getCurrentTime() * 1000,
      seek: (ms) => p.seekTo(ms / 1000, true),
    };
  }

  function fail(reason: string) {
    failed = true;
    report({ type: 'failed', reason });
    onready(false);
  }

  $effect(() => {
    const el = host;
    if (!el) return;
    let made: YTPlayer | undefined;
    let gone = false;
    let timed = false;
    const timeline = (p: YTPlayer) => {
      const d = p.getDuration();
      if (timed || !(d > 0)) return;
      timed = true;
      report({ type: 'timeline', durationMs: Math.round(d * 1000) });
    };
    loadYouTube().then(
      (api) => {
        if (gone) return;
        made = new api.Player(el, {
          videoId: id,
          width: '100%',
          height: '100%',
          playerVars: {
            autoplay: 0,
            controls: 0,
            disablekb: 1,
            fs: 0,
            iv_load_policy: 3,
            playsinline: 1,
            rel: 0,
          },
          events: {
            onReady: (e) => {
              yt = e.target;
              timeline(e.target);
              if (scene.media.type !== 'timed' || scene.media.playback !== 'playing') onready(true);
            },
            onStateChange: (e) => {
              if (e.data === State.playing) (timeline(e.target), volume?.start(), onready(true));
              if (e.data === State.ended) report({ type: 'ended' });
              if (e.data === State.paused)
                report({ type: 'position', positionMs: Math.round(e.target.getCurrentTime() * 1000) });
            },
            onError: (e) => fail(`YouTube refused to play it (error ${e.data})`),
          },
        });
      },
      (e: unknown) => fail(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      gone = true;
      made?.destroy();
    };
  });

  $effect(() => {
    if (yt) follow(player(yt), scene.media);
  });

  $effect(() => {
    const p = yt;
    if (!p) return;
    const timer = setInterval(() => {
      if (p.getPlayerState() === State.playing) report({ type: 'position', positionMs: Math.round(p.getCurrentTime() * 1000) });
    }, POSITION_EVERY_MS);
    return () => clearInterval(timer);
  });

  let volume: Fader | undefined;
  $effect(() => {
    const target = audible ? 1 : 0;
    const p = yt;
    if (!p) return;
    volume ??= fader((v) => p.setVolume(Math.round(v * 100)), target, scene.fadeInMs ?? 0);
    volume.to(target, fadeMs);
  });
  $effect(() => () => volume?.stop());

  const leave = (_: Element) => volume?.leave(fadeMs) ?? {};
</script>

{#if monitor}
  <div class="youtube">
    <img src={thumb} alt="" onload={() => onready(true)} onerror={() => onready(false)} />
    <svg class="badge" viewBox="0 0 68 48" aria-hidden="true">
      <rect width="68" height="48" rx="12" />
      <path d="M27 14l17 10-17 10z" />
    </svg>
  </div>
{:else}
  <div class="youtube" class:failed out:leave|global>
    <div bind:this={host}></div>
  </div>
{/if}

<style>
  .youtube {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .youtube :global(iframe) {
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
