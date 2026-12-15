<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Backdrop, LookDto, Scene } from '../lib/types';
  import { follow } from '../stage/playback';
  import { textFont, youtubeId } from '../stage/scene';
  import Icon from './Icon.svelte';
  import { fmtMs, resourceIcon } from './util.svelte';

  interface Props {
    scene: Scene | null;
    role: 'preview' | 'program';
    /** The program ring: live red, detour amber, covered hatched, idle quiet. */
    tally?: 'live' | 'warn' | 'blk' | 'idle';
    /** The stage's look: its font and text colour, so text breaks as on stage. */
    look?: LookDto | null;
    covered?: boolean;
    /** The stage plays no sound: a badge, the picture stays as it is. */
    muted?: boolean;
    backdrop?: Backdrop;
    warning?: string | null;
    children?: Snippet;
  }
  let {
    scene,
    role,
    tally = 'idle',
    look = null,
    covered = false,
    muted = false,
    backdrop = 'black',
    warning = null,
    children,
  }: Props = $props();

  const frame = $derived(scene?.media.type === 'frames' ? scene.media.frame : 0);
  const count = $derived(
    scene?.media.type === 'frames' ? (scene.media.count ?? scene.frames.length) : 0,
  );
  const text = $derived(scene?.frames[frame]?.text ?? null);
  const right = $derived.by(() => {
    const m = scene?.media;
    if (!m) return '';
    if (m.type === 'frames') return count > 1 ? `${frame + 1}/${count}` : '';
    if (m.type === 'timed') return m.durationMs != null ? fmtMs(m.durationMs) : '';
    return '';
  });

  // A local video shows its own picture, always muted: the stage plays the sound.
  // Preview holds its first frame; program follows the backend's play, pause and seek.
  const video = $derived(
    scene?.resource.kind === 'video' && scene.src && !youtubeId(scene) ? scene.src : null,
  );
  let player = $state<HTMLVideoElement>();
  $effect(() => {
    const m = player;
    const media = scene?.media;
    if (!m || !media || role !== 'program') return;
    follow(
      {
        playing: () => !m.paused || m.ended,
        play: () => void m.play().catch(() => {}),
        pause: () => m.pause(),
        positionMs: () => m.currentTime * 1000,
        seek: (ms) => (m.currentTime = ms / 1000),
      },
      media,
    );
  });
</script>

<div class="mon {role}" class:none={!scene} data-t={role === 'program' ? tally : undefined}>
  <div class="lab">
    <span class="k">{role === 'preview' ? 'PREVIEW' : 'PROGRAM'}</span>
    {#if scene}
      <span class="tt"><Icon name={resourceIcon(scene.resource)} size={13} />{scene.resource.title}</span>
      <span class="r num">{right}</span>
    {/if}
  </div>
  <div class="screen" class:bd-image={backdrop === 'image'}>
    {#if scene}
      {#key scene.id}
        <div class="layer">
          {#if scene.media.type === 'failed'}
            <div class="fail"><Icon name="warn" size={22} /><span>{scene.media.reason}</span></div>
          {:else if text}
            <div class="verse" style:font-family={textFont(look)} style:color={look?.text}>{text}</div>
          {:else if scene.src && scene.resource.kind === 'image'}
            <img src={scene.src} alt="" />
          {:else if video}
            <video bind:this={player} src={video} muted playsinline preload="metadata"></video>
          {:else}
            <div class="card"><Icon name={resourceIcon(scene.resource)} size={28} /><b>{scene.resource.title}</b></div>
          {/if}
        </div>
      {/key}
    {/if}
    {#if covered}
      <div class="cov"><span class="badge">COVERED</span></div>
    {:else if muted && scene}
      <span class="badge mute"><Icon name="mute" size={11} />MUTED</span>
    {/if}
    {#if warning}
      <div class="pre" title={warning}><Icon name="warn" size={12} />{warning}</div>
    {/if}
    {@render children?.()}
  </div>
</div>

<style>
  .mon {
    min-width: 0;
  }
  .lab {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 24px;
    margin-bottom: 10px;
    font-size: 13px;
    color: var(--on-surface-variant);
    white-space: nowrap;
    min-width: 0;
  }
  .k {
    font: 800 11.5px/1 var(--ui);
    letter-spacing: 0.12em;
  }
  .preview .k {
    color: var(--tally-cued);
  }
  .none .k {
    color: var(--outline);
  }
  .program[data-t='live'] .k {
    color: var(--tally-live);
  }
  .tt {
    display: flex;
    align-items: center;
    gap: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .r {
    margin-left: auto;
    font-size: 12.5px;
    color: var(--outline);
    padding-left: 8px;
  }
  .screen {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: 6px;
    overflow: hidden;
    background: #000;
    container-type: inline-size;
  }
  .bd-image {
    background: linear-gradient(180deg, #0c1626 0%, #16273f 55%, #2a2e3e 100%);
  }
  .preview .screen {
    outline: 2px solid var(--tally-cued);
    outline-offset: 3px;
  }
  .preview.none .screen {
    outline: 1.5px dashed var(--outline-variant);
  }
  .preview .layer {
    filter: brightness(0.82);
  }
  .program .screen {
    outline: 2px solid var(--outline-variant);
    outline-offset: 3px;
    transition:
      outline-color 0.3s,
      box-shadow 0.3s;
  }
  .program[data-t='live'] .screen {
    outline: 3px solid var(--tally-live);
    box-shadow:
      0 0 0 8px color-mix(in srgb, var(--tally-live) 14%, transparent),
      0 0 40px color-mix(in srgb, var(--tally-live) 26%, transparent);
  }
  .program[data-t='warn'] .screen {
    outline: 3px solid var(--tally-warn);
    box-shadow: 0 0 0 8px color-mix(in srgb, var(--tally-warn) 13%, transparent);
  }
  .program[data-t='blk'] .screen {
    outline: 3px solid var(--tally-blackout);
    box-shadow: 0 0 0 6px var(--tally-blackout);
  }
  .layer {
    position: absolute;
    inset: 0;
    animation: fadein var(--fade) ease both;
  }
  @keyframes fadein {
    from {
      opacity: 0;
    }
  }
  img,
  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .verse {
    position: absolute;
    inset: 7% 6%;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    white-space: pre-line;
    text-wrap: balance;
    font: 600 4.6cqw/1.18 var(--ui);
    color: #fff;
  }
  .card,
  .fail {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.6em;
    padding: 0 8%;
    text-align: center;
    color: #cfc8bf;
    font-size: 3.4cqw;
  }
  .fail {
    color: var(--tally-warn);
  }
  .cov {
    position: absolute;
    inset: 0;
    z-index: 2;
    background: var(--hatch);
  }
  .badge {
    position: absolute;
    left: 8px;
    top: 8px;
    padding: 3px 6px;
    border-radius: 4px;
    font: 700 9.5px/1 var(--mono);
    letter-spacing: 0.12em;
    color: #fff;
    background: var(--hatch-bright);
    box-shadow: inset 0 0 0 1px #8a847c;
    text-shadow: 0 0 3px #000;
  }
  .badge.mute {
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .pre {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 6px;
    width: fit-content;
    max-width: calc(100% - 16px);
    padding: 4px 9px;
    border-radius: 12px;
    font-size: 12px;
    font-weight: 600;
    color: #2a1a00;
    background: var(--tally-warn);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
