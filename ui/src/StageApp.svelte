<!--
  The audience's stage: fullscreen, no cursor. What is on program, or the
  picture left under a sound, crossfades in over the look's backdrop; a
  sound plays unseen; the cover fades over everything and takes the sound
  with it, leaving the scene as it was beneath. The overlays (logo, alert,
  clock) sit between the scene and the cover. The plan's companion sound
  plays unseen beside it, lowered while another sound is on.
-->
<script lang="ts">
  import { ipc, on } from './lib/ipc';
  import type { MediaReport, Scene, StagePayload } from './lib/types';
  import Backdrop from './stage/Backdrop.svelte';
  import Crossfade from './stage/Crossfade.svelte';
  import MediaStage from './stage/MediaStage.svelte';
  import OverlaysLayer from './stage/OverlaysLayer.svelte';
  import SceneView from './stage/SceneView.svelte';

  /** The height, in lines, that look sizes are given for. */
  const STAGE_LINES = 1080;

  let stage = $state<StagePayload | null>(null);
  let height = $state(STAGE_LINES);

  $effect(() => {
    ipc.getStage().then((s) => (stage ??= s), (e: unknown) => console.warn('get_stage', e));
    const unlisten = on('stage', (s) => (stage = s));
    return () => void unlisten.then((stop) => stop());
  });

  const program = $derived(stage?.program ?? null);
  const sound = $derived(program?.resource.kind === 'audio' ? program : null);
  const visual = $derived(sound ? (stage?.under ?? null) : program);
  const unit = $derived((height / STAGE_LINES) * (stage?.textScale ?? 1));
  const coverSees = $derived(!!stage?.covered && stage.coverScope !== 'audio');
  const coverHears = $derived(!!stage?.covered && stage.coverScope !== 'visual');

  const audible = (scene: Scene) => scene.id === program?.id && !stage?.muted && !coverHears;

  // ── The companion sound ──
  const companion = $derived(stage?.companionSound ?? null);
  const companionMuted = $derived(!!stage?.muted || coverHears);
  let companionEl = $state<HTMLAudioElement>();
  let rampedEl: HTMLAudioElement | null = null;
  const DUCK = 0.25;
  const RAMP_MS = 400;

  $effect(() => {
    const el = companionEl;
    const c = companion;
    if (!el || !c) return;
    el.muted = companionMuted;
    const target = c.ducked ? DUCK : 1;
    if (!companionMuted) el.play().catch(() => {});
    // A fresh sound starts at its level; a playing one glides to the new one.
    if (el !== rampedEl) {
      rampedEl = el;
      el.volume = target;
      return;
    }
    const from = el.volume;
    if (from === target) return;
    const t0 = performance.now();
    let raf = requestAnimationFrame(function glide(now) {
      const k = Math.min(1, (now - t0) / RAMP_MS);
      el.volume = from + (target - from) * k;
      if (k < 1) raf = requestAnimationFrame(glide);
    });
    return () => cancelAnimationFrame(raf);
  });

  /** Only the scene on program speaks for its media; one fading out has been replaced. */
  const report = (sceneId: number) => (r: MediaReport) => {
    if (sceneId !== program?.id) return;
    ipc.reportMedia(sceneId, r).catch((e: unknown) => console.warn('report_media', e));
  };
</script>

<svelte:window bind:innerHeight={height} />

{#if stage}
  {@const s = stage}
  <div class="stage">
    <Backdrop look={s.look} />
    <Crossfade item={visual} key={visual?.id} fadeMs={visual?.fadeInMs ?? s.fadeMs}>
      {#snippet layer(scene: Scene, ready: () => void)}
        <SceneView
          {scene}
          look={s.look}
          {unit}
          fadeMs={s.fadeMs}
          audible={audible(scene)}
          report={report(scene.id)}
          onready={ready}
        />
      {/snippet}
    </Crossfade>
    {#if sound}
      {#key sound.id}
        <MediaStage scene={sound} video={false} audible={audible(sound)} fadeMs={s.fadeMs} report={report(sound.id)} />
      {/key}
    {/if}
    {#if companion}
      {#key companion.id}
        <audio bind:this={companionEl} src={companion.src} autoplay muted={companionMuted}></audio>
      {/key}
    {/if}
    {#if s.overlays}
      <OverlaysLayer overlays={s.overlays} />
    {/if}
    <div class="cover" style:opacity={coverSees ? 1 : 0} style:transition="opacity {s.fadeMs}ms linear">
      {#if s.backdrop === 'image'}
        <Backdrop look={s.look} />
      {/if}
    </div>
  </div>
{:else}
  <div class="stage"></div>
{/if}

<style>
  .stage {
    position: fixed;
    inset: 0;
    overflow: hidden;
    cursor: none;
    background: #000;
  }
  .stage :global(*) {
    cursor: none;
  }
  .cover {
    position: absolute;
    inset: 0;
    background: #000;
    pointer-events: none;
  }
</style>
