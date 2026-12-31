<!--
  The audience's stage: fullscreen, no cursor. What is on program, or the
  picture left under a sound, crossfades in over the look's backdrop; a
  sound plays unseen; the cover fades over everything and takes the sound
  with it, leaving the scene as it was beneath. The overlays (logo, alert,
  clock) sit between the scene and the cover. The plan's sounds apart from
  the program, a step's own and the background track, play unseen beside
  it, each at its own level. What the plan fades out as it goes on fades
  over the length the plan gives it.
-->
<script lang="ts">
  import { follow, ipc } from './lib/ipc';
  import type { MediaReport, Scene, StagePayload } from './lib/types';
  import Backdrop from './stage/Backdrop.svelte';
  import CompanionSound from './stage/CompanionSound.svelte';
  import Crossfade from './stage/Crossfade.svelte';
  import FadeOut from './stage/FadeOut.svelte';
  import MediaStage from './stage/MediaStage.svelte';
  import OverlaysLayer from './stage/OverlaysLayer.svelte';
  import SceneView from './stage/SceneView.svelte';

  /** The stage, in lines, that look sizes are given for and slides are split to fit. */
  const STAGE_LINES = 1080;
  const STAGE_WIDTH = 1920;

  let stage = $state<StagePayload | null>(null);
  let height = $state(STAGE_LINES);
  let width = $state(STAGE_WIDTH);

  $effect(() => {
    const unlisten = follow(
      'stage',
      ipc.getStage,
      (s) => (stage = s),
      (e) => console.warn('get_stage', e),
    );
    return () => void unlisten.then((stop) => stop());
  });

  const program = $derived(stage?.program ?? null);
  const sound = $derived(program?.resource.kind === 'audio' ? program : null);
  const visual = $derived(sound ? (stage?.under ?? null) : program);
  const unit = $derived((height / STAGE_LINES) * (stage?.textScale ?? 1));
  /** A larger text size or a narrower projector never raises the smallest size past what fits. */
  const floor = $derived(Math.min(height / STAGE_LINES, width / STAGE_WIDTH) * Math.min(1, stage?.textScale ?? 1));
  const coverSees = $derived(!!stage?.covered && stage.coverScope !== 'audio');
  const coverHears = $derived(!!stage?.covered && stage.coverScope !== 'visual');

  const silenced = $derived(!!stage?.muted || coverHears);
  const fadingOut = $derived(stage?.fadingOut ?? null);

  const audible = (scene: Scene) =>
    scene.id === program?.id && !silenced && !stage?.programMuted && !fadingOut;
  /** A mute or a cover takes the sound at once, whatever the plan is fading. */
  const soundMs = $derived(fadingOut && !silenced ? fadingOut.durationMs : (stage?.fadeMs ?? 0));

  const bed = $derived(stage?.bed ?? null);
  const track = $derived(stage?.track ?? null);

  /** Only what is on speaks for its media; one fading out has been replaced. */
  const report = (sceneId: number) => (r: MediaReport) => {
    if (![program?.id, bed?.sceneId, track?.sceneId].includes(sceneId)) return;
    ipc.reportMedia(sceneId, r).catch((e: unknown) => console.warn('report_media', e));
  };
</script>

<svelte:window bind:innerHeight={height} bind:innerWidth={width} />

{#if stage}
  {@const s = stage}
  <div class="stage">
    <Backdrop look={s.look} />
    <Crossfade item={visual} key={visual?.id} fadeMs={visual?.fadeInMs ?? s.fadeMs}>
      {#snippet layer(scene: Scene, ready: () => void)}
        <FadeOut
          on={scene.id === visual?.id}
          over={fadingOut?.picture ? fadingOut.durationMs : null}
          fadeMs={s.fadeMs}
        >
          <SceneView
            {scene}
            look={s.look}
            {unit}
            {floor}
            fadeMs={s.fadeMs}
            {soundMs}
            audible={audible(scene)}
            report={report(scene.id)}
            onready={ready}
          />
        </FadeOut>
      {/snippet}
    </Crossfade>
    {#if sound}
      {#key sound.id}
        <MediaStage scene={sound} video={false} audible={audible(sound)} fadeMs={soundMs} report={report(sound.id)} />
      {/key}
    {/if}
    {#if bed}
      {#key bed.sceneId}
        <CompanionSound
          sound={bed}
          muted={silenced}
          leavingMs={fadingOut?.bed ? fadingOut.durationMs : null}
          fadeMs={s.bedFadeMs}
          report={report(bed.sceneId)}
        />
      {/key}
    {/if}
    {#if track}
      {#key track.sceneId}
        <CompanionSound
          sound={track}
          muted={silenced}
          leavingMs={fadingOut?.picture ? fadingOut.durationMs : null}
          fadeMs={s.trackFadeMs}
          report={report(track.sceneId)}
        />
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
