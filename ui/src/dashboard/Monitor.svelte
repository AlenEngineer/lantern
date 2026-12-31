<!--
  A dashboard monitor: the stage window in miniature. The same backdrop and
  scene views draw on a 1920×1080 stage scaled to the monitor's width, so text
  breaks, looks and bands match the audience's screen; the label, tally,
  badges and transport sit over it at the dashboard's own size. The `stage`
  role is Plan Mode's editing view: no tally, nothing dimmed, never on air,
  and no label (the Stage panel names the step above it).
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Backdrop as BackdropKind, LookDto, OverlaysDto, Scene } from '../lib/types';
  import Backdrop from '../stage/Backdrop.svelte';
  import OverlaysLayer from '../stage/OverlaysLayer.svelte';
  import { drawn, unloaded, type Broken } from '../stage/scene';
  import SceneView from '../stage/SceneView.svelte';
  import Icon from './Icon.svelte';
  import { fmtMs, resourceIcon } from './util.svelte';

  interface Props {
    scene: Scene | null;
    role: 'preview' | 'program' | 'stage';
    /** The program ring: live red, detour amber, covered hatched, idle quiet. */
    tally?: 'live' | 'warn' | 'blk' | 'idle';
    look: LookDto;
    /** The show's text scale, as the stage applies it. */
    textScale?: number;
    fadeMs?: number;
    covered?: boolean;
    /** The stage plays no sound: a badge, the picture stays as it is. */
    muted?: boolean;
    /** What the cover shows: black, or the look's backdrop. */
    backdrop?: BackdropKind;
    warning?: string | null;
    /** Drawn over the scene and under the cover, as the stage draws them. */
    overlays?: OverlaysDto | null;
    children?: Snippet;
  }
  let {
    scene,
    role,
    tally = 'idle',
    look,
    textScale = 1,
    fadeMs = 0,
    covered = false,
    muted = false,
    backdrop = 'black',
    warning = null,
    overlays = null,
    children,
  }: Props = $props();

  /** The stage's size in lines: look sizes are points on it. */
  const STAGE_W = 1920;
  let width = $state(0);
  const scale = $derived(width / STAGE_W);

  const right = $derived.by(() => {
    const m = scene?.media;
    if (m?.type === 'timed') return m.durationMs != null ? fmtMs(m.durationMs) : '';
    return scene?.page ?? '';
  });
  /** The scene's picture is up. Starts over with each scene and `src`. */
  let loaded = $state(false);
  const source = $derived(`${scene?.id} ${scene?.src}`);
  $effect.pre(() => {
    void source;
    loaded = false;
  });
  /** Plan names a picture or video until it loads. A video that can't stays named; a picture that can't says why. */
  const waiting = $derived(
    role === 'stage' && !loaded && !!scene && ['picture', 'video', 'youtube'].includes(drawn(scene)),
  );
  /** What didn't load here: the stage reports its own tries, and with no stage open nobody else says.
   * Starts over with each scene: the same picture put on again is a new try. */
  let broken = $state.raw<Broken>({ main: null, second: null });
  const on = $derived(scene?.id);
  $effect.pre(() => {
    void on;
    broken = { main: null, second: null };
  });
  const why = $derived.by(() => {
    if (!scene || covered) return null;
    if (scene.media.type === 'failed') return scene.media.reason;
    return scene.src && scene.src === broken.main ? unloaded(scene.resource.kind) : null;
  });
  const secondWhy = $derived.by(() => {
    if (!scene || covered || scene.layout.type === 'one') return null;
    const { src, kind } = scene.layout.second;
    return src && src === broken.second ? `The second item: ${unloaded(kind)}` : null;
  });
  /** Drawn as nothing (a sound, a failure, a picture not loaded): named here so the monitor is not blank. */
  const unseen = $derived(scene && !covered && (waiting || drawn(scene) === 'none') ? scene : null);
</script>

<div class="mon {role === 'stage' ? 'stage-role' : role}" class:none={!scene} data-t={role === 'program' ? tally : undefined}>
  {#if role !== 'stage'}
    <div class="lab">
      <span class="k">{role.toUpperCase()}</span>
      {#if scene}
        <span class="tt"><Icon name={resourceIcon(scene.resource)} size={13} />{scene.title}</span>
        <span class="r num">{right}</span>
      {/if}
    </div>
  {/if}
  <div class="screen" bind:clientWidth={width}>
    {#if (scene || role === 'program') && width > 0}
      <div class="stage" style:transform="scale({scale})">
        <Backdrop {look} />
        {#if scene && !covered}
          {#key scene.id}
            <div class="layer" class:waiting>
              <SceneView
                {scene}
                {look}
                unit={textScale}
                {fadeMs}
                monitor={role === 'program' ? 'program' : 'preview'}
                onready={(ok) => (loaded = ok)}
                onbroken={(b) => (broken = b)}
              />
            </div>
          {/key}
        {/if}
        {#if overlays}
          <OverlaysLayer {overlays} />
        {/if}
        {#if covered && backdrop === 'image'}
          <div class="layer"><Backdrop {look} /></div>
        {:else if covered}
          <div class="layer black"></div>
        {/if}
      </div>
    {/if}
    <!-- One column, so none lies over another, however narrow the monitor. -->
    <div class="notes">
      {#if secondWhy}
        <div class="pre" class:under={muted}><Icon name="warn" size={12} />{secondWhy}</div>
      {/if}
      {#if why}
        <div class="card fail {scene?.layout.type}"><Icon name="warn" size={22} /><span>{why}</span></div>
      {:else if unseen}
        <div class="card"><Icon name={resourceIcon(unseen.resource)} size={28} /><b>{unseen.title}</b></div>
      {/if}
      {#if warning}
        <div class="pre last" title={warning}><Icon name="warn" size={12} />{warning}</div>
      {/if}
    </div>
    {#if covered}
      <div class="cov"><span class="badge">COVERED</span></div>
    {:else if muted && scene}
      <span class="badge mute"><Icon name="mute" size={11} />MUTED</span>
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
    background: var(--stage-black);
    container-type: inline-size;
  }
  .stage {
    position: absolute;
    left: 0;
    top: 0;
    width: 1920px;
    height: 1080px;
    overflow: hidden;
    transform-origin: top left;
    pointer-events: none;
  }
  .preview .screen {
    outline: 2px solid var(--tally-cued);
    outline-offset: 3px;
  }
  .preview.none .screen {
    outline: 1.5px dashed var(--outline-variant);
  }
  .preview .stage {
    filter: brightness(0.82);
  }
  .stage-role .screen {
    box-shadow: 0 0 0 1px var(--hair), 0 18px 48px var(--shadow);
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
  .waiting {
    visibility: hidden;
  }
  @keyframes fadein {
    from {
      opacity: 0;
    }
  }
  .black {
    background: var(--stage-black);
  }
  .notes {
    --edge: 8px;
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    pointer-events: none;
  }
  /* A reason too long even wrapped, such as a program's own words, scrolls. */
  .card {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: safe center;
    gap: 0.6em;
    padding: 0 8%;
    text-align: center;
    overflow-wrap: anywhere;
    color: var(--on-surface-variant);
    font-size: max(10px, 3.4cqw);
  }
  .notes :global(svg) {
    flex: none;
  }
  .fail {
    color: var(--tally-warn);
  }
  /* Over the scene's own part, clear of its second. */
  .fail.beside {
    width: 50%;
  }
  .fail.lower_third {
    margin-bottom: calc(26cqw * 9 / 16);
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
    color: var(--on-hatch);
    background: var(--hatch-bright);
    box-shadow: inset 0 0 0 1px var(--outline);
    text-shadow: var(--hatch-shadow);
  }
  .badge.mute {
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .pre {
    z-index: 3;
    overflow-y: auto;
    overflow-wrap: anywhere;
    pointer-events: auto;
    display: flex;
    align-items: safe center;
    gap: 6px;
    width: fit-content;
    margin: var(--edge);
    padding: 4px 9px;
    border-radius: 12px;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.25;
    color: var(--on-tally-warn);
    background: var(--tally-warn);
  }
  /* Under the badge. */
  .under {
    margin-top: calc(8px + 16px + 6px);
  }
  .last {
    margin-top: auto;
  }
  /* The narrowest windows: the words need the room more than the marks do. */
  @container (max-width: 260px) {
    .notes {
      --edge: 3px;
    }
    .notes :global(svg) {
      display: none;
    }
    .pre,
    .card {
      line-height: 1.15;
    }
    .pre {
      padding: 2px 6px;
      border-radius: 8px;
      font-size: 10px;
    }
    .card {
      padding: 0 4%;
    }
    /* With both items failed, the words take the second's part too. */
    .pre + .fail {
      width: auto;
      margin-bottom: 0;
      background: var(--stage-black);
    }
  }
</style>
