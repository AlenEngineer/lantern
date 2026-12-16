<!--
  The stage: the picked step as the audience will see it, drawn from the
  edits as they are typed, with its words and cues under it. A picked
  section shows its settings; nothing picked, the plan at a glance. A
  library image dropped on the stage dresses the step; a sound plays under it.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { ipc } from '../../lib/ipc';
  import type { AppSnapshot, ClockDto, ClockMode, Scene, Section, Step } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import Monitor from '../Monitor.svelte';
  import { fmtMs, stepCount } from '../util.svelte';
  import { replay, type PlanFeedback } from './feedback.svelte';
  import MediaPreview from './MediaPreview.svelte';
  import MusicPopover from './MusicPopover.svelte';
  import {
    dragKind,
    dragsOurs,
    hhmm,
    mmss,
    parseHhmm,
    parseMmss,
    readDrag,
    resourcePath,
    slidesOf,
    stepScene,
    type DragPayload,
    type Selection,
  } from './plan';
  import SectionSettings from './SectionSettings.svelte';
  import Segmented from './Segmented.svelte';
  import type { TextDraft } from './textDraft.svelte';
  import VersePopover from './VersePopover.svelte';

  interface Props {
    snapshot: AppSnapshot;
    step: Step | null;
    stepIndex: number;
    section: Section | null;
    draft: TextDraft;
    fx: PlanFeedback;
    insertAt: number;
    /** Backstage is a drawer, opened from here. */
    backstageButton: boolean;
    backstageOpen: boolean;
    ontogglebackstage: () => void;
    onselect: (s: Selection) => void;
    ondrop: (d: DragPayload) => void;
    onadd: (kind: 'step' | 'section', p: Promise<unknown>) => void;
  }
  let {
    snapshot,
    step,
    stepIndex,
    section,
    draft,
    fx,
    insertAt,
    backstageButton,
    backstageOpen,
    ontogglebackstage,
    onselect,
    ondrop,
    onadd,
  }: Props = $props();

  const plan = $derived(snapshot.plan);
  const steps = $derived(plan?.steps ?? []);
  const total = $derived(steps.reduce((n, s) => n + (s.durationMs ?? 0), 0));

  const isText = $derived(!!step && step.textBody !== null && !step.clock);
  const isClock = $derived(!!step?.clock);
  const sectionOf = $derived(step?.section != null ? plan?.sections[step.section] : null);

  // ── The slide shown ──
  let frame = $state(0);
  $effect(() => {
    void step?.id;
    frame = 0;
  });

  // ── Clock edits ──
  let clock = $state<ClockDto | null>(null);
  let custom = $state('');
  let heading = $state('');
  $effect(() => {
    const c = step?.clock ?? null;
    untrack(() => {
      clock = c ? { ...c } : null;
      custom = c ? clockText(c) : '';
      if (document.activeElement !== headingEl) heading = c?.heading ?? '';
    });
  });
  let headingEl = $state<HTMLInputElement>();

  function clockText(c: ClockDto): string {
    if (c.mode === 'down') return mmss(c.seconds ?? 0);
    if (c.mode === 'until') return hhmm(c.minutesOfDay ?? 0);
    return '';
  }

  function saveClock(next: ClockDto) {
    if (!step) return;
    clock = next;
    custom = clockText(next);
    fx.track(ipc.planEditClock(step.id, next), 'slide', step.id);
  }

  /** In half an hour, on a five-minute mark: where a new "until" starts. */
  function soon(): number {
    const d = new Date();
    return (Math.ceil((d.getHours() * 60 + d.getMinutes() + 30) / 5) * 5) % (24 * 60);
  }

  function setMode(mode: ClockMode) {
    if (!clock) return;
    const base = { mode, heading: clock.heading ?? null, seconds: null, minutesOfDay: null };
    if (mode === 'down') saveClock({ ...base, seconds: clock.seconds ?? 300 });
    else if (mode === 'until') saveClock({ ...base, minutesOfDay: clock.minutesOfDay ?? soon() });
    else saveClock(base);
  }

  function saveCustom() {
    if (!clock) return;
    if (clock.mode === 'down') {
      const s = parseMmss(custom);
      if (s && s !== clock.seconds) saveClock({ ...clock, seconds: s });
      else custom = clockText(clock);
    } else if (clock.mode === 'until') {
      const m = parseHhmm(custom);
      if (m != null && m !== clock.minutesOfDay) saveClock({ ...clock, minutesOfDay: m });
      else custom = clockText(clock);
    }
  }

  function saveHeading() {
    if (!clock) return;
    const h = heading.trim() || null;
    if (h !== (clock.heading ?? null)) saveClock({ ...clock, heading: h });
  }

  const QUICK = [1, 3, 5, 10, 15];

  // ── The preview ──
  /** The step's scene: built here from its edits; a Bible passage or other
   * text only the backend can read comes from the preview when it is cued. */
  const scene = $derived.by((): Scene | null => {
    if (!step) return null;
    const cued = snapshot.stage.preview;
    if (!isText && !isClock && cued?.stepId === step.id && cued.frames.length) {
      const at = Math.min(frame, cued.frames.length - 1);
      return { ...cued, media: { type: 'frames', frame: at, count: cued.frames.length } };
    }
    // The draft follows the step a moment after it is picked: until then, the step's own words.
    if (isText) return stepScene(step, draft.stepId === step.id ? { text: draft.text, layout: draft.layout, frame } : { frame });
    if (isClock) return stepScene(step, { clock: clock ? { ...clock, heading: heading.trim() || null } : null });
    return stepScene(step);
  });
  const frames = $derived(scene?.frames ?? []);

  /** A local video or sound, played right here: its loopback URL. */
  const localSrc = $derived.by(() => {
    const r = step?.resource;
    if (!r?.src || (r.kind !== 'video' && r.kind !== 'audio') || !resourcePath(r)) return null;
    return r.src;
  });

  /** The line under a file: its facts, then its length or a detail they don't already say. */
  function factsLine(s: Step): string {
    const parts = (s.resource?.facts ?? s.kind).split(' · ').filter(Boolean);
    const seen = new Set(parts.map((p) => p.toLowerCase()));
    if (s.durationMs != null) parts.push(fmtMs(s.durationMs));
    else if (s.detail && s.detail.toLowerCase() !== s.resource?.kind && !seen.has(s.detail.toLowerCase())) parts.push(s.detail);
    return parts.join(' · ');
  }

  /** The slide the caret is in, so the monitor follows the writing. */
  function followCaret(e: Event) {
    const el = e.currentTarget as HTMLTextAreaElement;
    const before = el.value.slice(0, el.selectionStart);
    frame = Math.max(0, slidesOf(before + '\u0000').length - 1);
  }

  // ── Drops ──
  let dropKind = $state<string | null>(null);
  const dropHint = $derived(
    dropKind === 'image' ? 'Drop image as backdrop' : dropKind === 'audio' ? 'Drop audio as background music' : 'Drop to add after this step',
  );
  function over(e: DragEvent) {
    if (!dragsOurs(e) || !step) return;
    const kind = dragKind(e);
    if (!kind) return; // A step being reordered: the outline takes it.
    e.preventDefault();
    dropKind = kind;
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    dropKind = null;
    const d = readDrag(e);
    if (d) ondrop(d);
  }

  const auto = $derived(step?.ownAuto ?? false);

  // ── Saved, shown ──
  /** A save that changes what the preview shows: its seq, to shimmer the frame. */
  const stageFlash = $derived.by(() => {
    const f = fx.flash;
    if (!f || !step) return null;
    if (f.scope === 'plan') return f.seq;
    if (f.scope === 'slide') return f.targetId === step.id ? f.seq : null;
    return sectionOf && f.targetId === sectionOf.id ? f.seq : null;
  });

  /** "Saved" by the slide count, for a moment after the words land. */
  let savedShown = $state(false);
  /** The step's id alone, so a fresh snapshot of the same step doesn't restart the fade. */
  const shownId = $derived(step?.id ?? null);
  $effect(() => {
    savedShown = shownId != null && fx.textSaved?.stepId === shownId;
    if (!savedShown) return;
    const id = setTimeout(() => (savedShown = false), 1400);
    return () => clearTimeout(id);
  });
</script>

{#snippet overlay()}
  <div class="shimmer" use:replay={['lantern-stage-flash', stageFlash]}></div>
  {#if dropKind}
    <div class="dropzone" transition:scale={{ start: 0.97, duration: 140 }}><span>{dropHint}</span></div>
  {/if}
{/snippet}

{#snippet advance(s: Step)}
  <div class="ctl">
    <span class="k">Advance</span>
    <Segmented
      ariaLabel="When it ends"
      value={auto ? 'auto' : 'wait'}
      options={[
        { value: 'wait', label: 'Wait' },
        { value: 'auto', label: 'Auto' },
      ]}
      onchange={(v) => fx.track(ipc.setStepAdvance(s.id, v === 'auto'), 'slide', s.id)}
    />
    {#if s.auto && !s.ownAuto}<span class="note">Its section runs straight on</span>{/if}
  </div>
{/snippet}

<section class="stage-panel">
  <header class="hd">
    <div class="ttl">
      {#if step}
        <b>{step.title}</b>
        <small>Step {stepIndex + 1}{sectionOf ? ` · ${sectionOf.title}` : ''}</small>
      {:else if section}
        <b>{section.title}</b><small>Section · {stepCount(section.stepCount)}</small>
      {:else if plan}
        <b>{plan.name}</b><small>Overview</small>
      {:else}
        <b>No plan open</b>
      {/if}
    </div>
    {#if backstageButton}
      <button class="quiet-btn" aria-expanded={backstageOpen} onclick={ontogglebackstage}>
        <Icon name="image" size={13} />Backstage
      </button>
    {/if}
  </header>

  <div class="body">
    {#if step && scene}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="pv" ondragover={over} ondragleave={() => (dropKind = null)} ondrop={drop}>
        {#if localSrc && step.resource}
          {#key `${step.id}:${localSrc}`}
            <MediaPreview
              {scene}
              resource={step.resource}
              src={localSrc}
              look={step.effectiveLook}
              textScale={snapshot.showQuickSettings.textScale}
            >
              {@render overlay()}
            </MediaPreview>
          {/key}
        {:else}
          <Monitor
            {scene}
            role="stage"
            look={step.effectiveLook}
            textScale={snapshot.showQuickSettings.textScale}
            overlays={snapshot.stage.overlays}
          >
            {@render overlay()}
          </Monitor>
        {/if}
        {#if frames.length > 1}
          <div class="chips" role="tablist" aria-label="Slides">
            {#each frames as f, i (i)}
              <button
                role="tab"
                aria-selected={i === (scene.media.type === 'frames' ? scene.media.frame : 0)}
                class="chip num"
                class:on={i === (scene.media.type === 'frames' ? scene.media.frame : 0)}
                title={f.text ?? f.label}
                onclick={() => (frame = i)}>{i + 1}</button
              >
            {/each}
          </div>
        {/if}
      </div>

      <div class="content">
        {#if step.problem}
          <div class="problem"><Icon name="warn" size={14} /><span>{step.problem}</span></div>
        {/if}

        {#if isText}
          <textarea
            class="words"
            value={draft.text}
            spellcheck="true"
            placeholder="Write the slide. A blank line starts the next one."
            oninput={(e) => (draft.edit(e.currentTarget.value), followCaret(e))}
            onclick={followCaret}
            onkeyup={followCaret}
            onblur={() => draft.flush()}
          ></textarea>
          <div class="bar">
            <span class="facts num">{slidesOf(draft.text).length || 0} {slidesOf(draft.text).length === 1 ? 'slide' : 'slides'} · blank line = new slide</span>
            {#if savedShown}
              <span class="saved" role="status" in:fade={{ duration: 180 }} out:fade={{ duration: 320 }}>Saved</span>
            {/if}
            <VersePopover {step} {stepIndex} />
            <span class="grow"></span>
            {@render advance(step)}
            <MusicPopover {step} {fx} />
          </div>
        {:else if isClock && clock}
          <div class="clockgrid">
            <div class="ctl">
              <span class="k">Shows</span>
              <Segmented
                ariaLabel="Clock mode"
                value={clock.mode}
                options={[
                  { value: 'down', label: 'Countdown' },
                  { value: 'until', label: 'Until' },
                  { value: 'now', label: 'Clock' },
                  { value: 'up', label: 'Timer' },
                ]}
                onchange={setMode}
              />
            </div>
            {#if clock.mode === 'down'}
              <div class="ctl">
                <span class="k">Length</span>
                <div class="quick">
                  {#each QUICK as m (m)}
                    <button class="pill num" class:on={clock.seconds === m * 60} onclick={() => clock && saveClock({ ...clock, seconds: m * 60 })}>{m}m</button>
                  {/each}
                  <input
                    class="time num"
                    bind:value={custom}
                    aria-label="Length, minutes and seconds"
                    placeholder="mm:ss"
                    onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
                    onblur={saveCustom}
                  />
                </div>
              </div>
            {:else if clock.mode === 'until'}
              <div class="ctl">
                <span class="k">Until</span>
                <input
                  class="time num"
                  bind:value={custom}
                  aria-label="Time of day, hours and minutes"
                  placeholder="HH:MM"
                  onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
                  onblur={saveCustom}
                />
              </div>
            {/if}
            <div class="ctl">
              <span class="k">Heading</span>
              <input
                class="headline"
                bind:this={headingEl}
                bind:value={heading}
                placeholder="We start in"
                aria-label="Heading"
                onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
                onblur={saveHeading}
              />
            </div>
          </div>
          <div class="bar">
            <span class="grow"></span>
            {@render advance(step)}
            <MusicPopover {step} {fx} />
          </div>
        {:else}
          <div class="bar">
            <span class="facts">{factsLine(step)}</span>
            <span class="grow"></span>
            {@render advance(step)}
            <MusicPopover {step} {fx} />
          </div>
        {/if}
      </div>
    {:else if section}
      {#key section.id}<SectionSettings {section} {fx} />{/key}
    {:else if plan}
      <div class="overview">
        <div class="k">The plan</div>
        <h2>{plan.name}</h2>
        <p class="num">
          {stepCount(steps.length)} · {fmtMs(total)}{plan.sections.length ? ` · ${plan.sections.length} ${plan.sections.length === 1 ? 'section' : 'sections'}` : ''}
        </p>
        <div class="action-row acts">
          {#if steps.length}
            <button class="quiet-btn" onclick={() => onselect({ kind: 'step', id: steps[0].id })}><Icon name="arrow" size={13} />Open the first step</button>
          {/if}
          <button class="quiet-btn" onclick={() => onadd('step', ipc.planAddText('New slide', 'centered', insertAt))}><Icon name="plus" size={13} />Add a slide</button>
        </div>
        <p class="hint">Pick a step on the left to see it here, or drag something in from Backstage’s Library.</p>
      </div>
    {:else}
      <div class="overview">
        <p class="hint">Open a plan on the left, or start a new one.</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .stage-panel {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface);
  }
  .hd {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: none;
    min-height: 64px;
    padding: 12px 28px 10px;
    border-bottom: 1px solid var(--hair);
  }
  .ttl {
    flex: 1;
    min-width: 0;
  }
  .ttl b {
    display: block;
    font-size: 15px;
    font-weight: 650;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .ttl small {
    display: block;
    margin-top: 3px;
    font-size: 11.5px;
    color: var(--outline);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 22px 28px 28px;
  }
  .pv {
    position: relative;
    /* Wide as it can be while its words still fit below it. */
    width: min(100%, 980px, calc((100vh - 400px) * 16 / 9));
    min-width: min(100%, 420px);
    margin: 0 auto;
  }
  .shimmer {
    position: absolute;
    inset: 0;
    z-index: 4;
    border-radius: 6px;
    pointer-events: none;
  }
  .dropzone {
    position: absolute;
    inset: 4px;
    z-index: 5;
    display: grid;
    place-items: center;
    border: 2px dashed var(--primary);
    border-radius: 6px;
    background: color-mix(in srgb, var(--surface-container-lowest) 62%, transparent);
  }
  .dropzone span {
    padding: 8px 14px;
    border-radius: 18px;
    font-size: 13px;
    font-weight: 600;
    color: var(--on-primary-container);
    background: var(--primary-container);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin-top: 12px;
  }
  .chip {
    min-width: 28px;
    height: 24px;
    padding: 0 8px;
    border-radius: 12px;
    font-size: 11.5px;
    text-align: center;
    color: var(--outline);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .chip:hover {
    color: var(--on-surface-variant);
  }
  .chip.on {
    color: var(--on-surface);
    background: var(--surface-container-highest);
    box-shadow: none;
  }
  .content {
    width: min(100%, 980px);
    margin: 22px auto 0;
  }
  .problem {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 14px;
    padding: 9px 12px;
    border-radius: 9px;
    font-size: 12.5px;
    color: var(--tally-warn);
    background: color-mix(in srgb, var(--tally-warn) 10%, transparent);
  }
  .words {
    display: block;
    width: 100%;
    min-height: 168px;
    padding: 14px 16px;
    border: 0;
    border-radius: 10px;
    resize: vertical;
    font: 15px/1.55 var(--ui);
    color: var(--on-surface);
    background: var(--surface-container-low);
    box-shadow: inset 0 0 0 1px var(--hair);
    outline: none;
    transition: box-shadow 0.12s;
  }
  .words:focus {
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
    margin-top: 12px;
  }
  .grow {
    flex: 1;
  }
  .facts {
    font-size: 12px;
    color: var(--outline);
  }
  .saved {
    font-size: 11.5px;
    font-weight: 600;
    color: color-mix(in srgb, var(--primary) 80%, var(--outline));
  }
  .ctl {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .k {
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .note {
    font-size: 11.5px;
    color: var(--outline);
  }
  .clockgrid {
    display: grid;
    gap: 12px;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--hair);
  }
  .clockgrid .k {
    width: 64px;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .pill {
    height: 28px;
    padding: 0 11px;
    border-radius: 14px;
    font-size: 12.5px;
    color: var(--on-surface-variant);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .pill:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .pill.on {
    color: var(--on-primary-container);
    background: var(--primary-container);
    box-shadow: none;
  }
  .time,
  .headline {
    height: 30px;
    padding: 0 10px;
    border-radius: 7px;
    font-size: 13px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .time {
    width: 78px;
    text-align: center;
  }
  .headline {
    flex: 1;
    max-width: 360px;
  }
  .time:focus,
  .headline:focus {
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .overview {
    width: min(100%, 560px);
    margin: 48px auto 0;
  }
  .overview h2 {
    margin: 8px 0 6px;
    font-size: 24px;
    font-weight: 650;
  }
  .overview p {
    margin: 0;
    font-size: 13px;
    color: var(--on-surface-variant);
  }
  .acts {
    margin: 22px 0 16px;
  }
  .overview .hint {
    font-size: 12.5px;
    color: var(--outline);
  }
</style>
