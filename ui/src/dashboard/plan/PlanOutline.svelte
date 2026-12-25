<!--
  The play: the plan's sections and steps in order, or the saved plans when
  none is open. Steps reorder by drag or Alt+↑/↓; a library item dropped
  here becomes a step. A sound that keeps playing draws a thin line down
  the steps it plays under. Shift- or Ctrl-click picks several steps, to
  group them under a new section. While Backstage's Style tab is open, what
  it changes lights up here: the slide, its section or the whole plan; a
  change that saved, or a step just added, pulses where it landed.
-->
<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { scale } from 'svelte/transition';
  import { ipc } from '../../lib/ipc';
  import type { AppSnapshot, PlanListItem, Section, Step } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import Thumb from '../Thumb.svelte';
  import { call, fmtMs, stepCount } from '../util.svelte';
  import { replay, type PlanFeedback } from './feedback.svelte';
  import { dragsOurs, readDrag, setDrag, type DragPayload, type Selection } from './plan';

  interface Props {
    snapshot: AppSnapshot;
    selection: Selection;
    /** Where `+ Slide` inserts. */
    insertAt: number;
    fx: PlanFeedback;
    onselect: (s: Selection) => void;
    ondrop: (d: DragPayload, at: number) => void;
    onadd: (kind: 'step' | 'section', p: Promise<unknown>) => void;
  }
  let { snapshot, selection, insertAt, fx, onselect, ondrop, onadd }: Props = $props();

  const plan = $derived(snapshot.plan);
  const steps = $derived(plan?.steps ?? []);
  const total = $derived(steps.reduce((n, s) => n + (s.durationMs ?? 0), 0));

  // ── Saved plans ──
  let plans = $state<PlanListItem[]>([]);
  $effect(() => {
    if (!plan) ipc.listPlans().then((p) => (plans = p), () => (plans = []));
  });
  let newName = $state<string | null>(null);

  function createPlan() {
    const name = newName?.trim();
    newName = null;
    if (name) call(ipc.newPlan(name));
  }

  // ── Steps ──
  /** The steps before the first section, then each section's. */
  const groups = $derived.by(() => {
    const head = steps.filter((s) => s.section === null);
    const out: { section: Section | null; steps: Step[] }[] = head.length ? [{ section: null, steps: head }] : [];
    plan?.sections.forEach((section, si) => out.push({ section, steps: steps.filter((s) => s.section === si) }));
    return out;
  });

  /** The steps a kept-on sound plays under: from the step that sets it to
   * its section's end, or to the next step with a sound of its own. */
  const carried = $derived.by(() => {
    const under = new Set<number>();
    for (const g of groups) {
      let playing: string | null = null;
      for (const s of g.steps) {
        if (s.sound) playing = s.sound.keepPlaying ? s.sound.resource.id : null;
        if (playing) under.add(s.id);
      }
    }
    return under;
  });

  const isSel = (kind: 'step' | 'section', id: number) => selection?.kind === kind && selection.id === id;

  // ── Show, don't tell ──
  /** The section the Style tab's Section scope dresses: the one picked, or the picked step's. */
  const scopedSection = $derived.by(() => {
    if (selection?.kind === 'section') return selection.id;
    const id = selection?.kind === 'step' ? selection.id : null;
    const at = steps.find((s) => s.id === id)?.section;
    return at != null ? (plan?.sections[at]?.id ?? null) : null;
  });
  const flashKey = (scope: 'slide' | 'section' | 'plan', id?: number) =>
    fx.flash?.scope === scope && fx.flash.targetId === id ? fx.flash.seq : null;

  /** The step just added, to pulse and bring into view. */
  let fresh = $state<{ id: number; seq: number } | null>(null);
  let known: { plan: string | null; ids: Set<number> } | null = null;
  $effect(() => {
    const ids = steps.map((s) => s.id);
    const planId = plan?.id ?? null;
    untrack(() => {
      const before = known;
      known = { plan: planId, ids: new Set(ids) };
      if (!before || before.plan !== planId) return;
      const added = ids.filter((id) => !before.ids.has(id));
      if (added.length !== 1) return;
      const id = added[0];
      fresh = { id, seq: (fresh?.seq ?? 0) + 1 };
      tick().then(() => document.getElementById(`step-${id}`)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
    });
  });
  const pulseKey = (id: number) => {
    const f = flashKey('slide', id);
    if (f != null) return `f${f}`;
    return fresh?.id === id ? `n${fresh.seq}` : null;
  };

  // ── Several steps picked, to group ──
  let picked = $state<number[]>([]);
  /** Where a Shift-click range starts: the step last clicked. */
  let anchor: number | null = null;
  /** The picked steps still in the plan, in plan order. */
  const group = $derived(steps.filter((s) => picked.includes(s.id)));

  function click(e: MouseEvent, s: Step) {
    const i = steps.indexOf(s);
    if (e.shiftKey) {
      const from = steps.findIndex((x) => x.id === (anchor ?? (selection?.kind === 'step' ? selection.id : s.id)));
      const [a, b] = from < 0 ? [i, i] : [Math.min(from, i), Math.max(from, i)];
      picked = steps.slice(a, b + 1).map((x) => x.id);
    } else if (e.ctrlKey || e.metaKey) {
      const base = picked.length ? picked : selection?.kind === 'step' ? [selection.id] : [];
      picked = base.includes(s.id) ? base.filter((id) => id !== s.id) : [...base, s.id];
      anchor = s.id;
    } else {
      picked = [];
      anchor = s.id;
    }
    onselect({ kind: 'step', id: s.id });
  }

  function groupIntoSection() {
    const first = group[0];
    if (!first) return;
    picked = [];
    onadd('section', ipc.planAddSection('New section', steps.indexOf(first)));
  }

  function rowKey(e: KeyboardEvent, s: Step, i: number) {
    if (e.key === 'Escape' && picked.length) {
      e.preventDefault();
      e.stopPropagation();
      picked = [];
    } else if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      const to = i + (e.key === 'ArrowUp' ? -1 : 1);
      if (to >= 0 && to < steps.length) call(ipc.planMoveStep(s.id, to));
    } else if (e.key === 'Delete') {
      e.preventDefault();
      call(ipc.planRemoveStep(s.id));
      const next = steps[i + 1] ?? steps[i - 1];
      onselect(next ? { kind: 'step', id: next.id } : null);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = steps[i + (e.key === 'ArrowUp' ? -1 : 1)];
      if (next) {
        onselect({ kind: 'step', id: next.id });
        document.getElementById(`step-${next.id}`)?.focus();
      }
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onselect({ kind: 'step', id: s.id });
    }
  }

  let dropAt = $state<number | null>(null);
  function over(e: DragEvent, at: number) {
    if (!dragsOurs(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dropAt = at;
  }
  function drop(e: DragEvent, at: number) {
    e.preventDefault();
    e.stopPropagation();
    dropAt = null;
    const d = readDrag(e);
    if (d) ondrop(d, at);
  }

  function sectionFlags(sec: Section): string[] {
    const flags: string[] = [];
    if (sec.auto) flags.push('Straight on');
    if (sec.loop) flags.push(sec.loopMode === 'count' && sec.loopCount ? `Loop ×${sec.loopCount}` : 'Loop');
    if (sec.shuffle && (sec.auto || sec.loop)) flags.push('Mix');
    return flags;
  }

  function sectionTime(sec: Section): string {
    const own = steps.slice(sec.firstStep, sec.firstStep + sec.stepCount).reduce((n, s) => n + (s.durationMs ?? 0), 0);
    const spent = sec.elapsedMs != null ? fmtMs(sec.elapsedMs) : fmtMs(own);
    return sec.plannedMs ? `${spent} / ${fmtMs(sec.plannedMs)}` : spent;
  }

  function addSlide() {
    onadd('step', ipc.planAddText('New slide', 'centered', insertAt));
  }

  function start() {
    call(ipc.setMode('show').then(() => ipc.take()));
  }
</script>

{#snippet row(s: Step)}
  {@const i = steps.indexOf(s)}
  <div
    id="step-{s.id}"
    class="step list-row"
    class:sel={isSel('step', s.id) || picked.includes(s.id)}
    class:past={s.place === 'done'}
    class:drop={dropAt === i}
    class:carry={carried.has(s.id)}
    class:accent={fx.styleScope === 'slide' && isSel('step', s.id)}
    use:replay={['lantern-saved', pulseKey(s.id)]}
    role="option"
    aria-selected={isSel('step', s.id) || picked.includes(s.id)}
    tabindex="0"
    draggable="true"
    ondragstart={(e) => setDrag(e, { step: s.id })}
    ondragover={(e) => over(e, i)}
    ondragleave={() => dropAt === i && (dropAt = null)}
    ondrop={(e) => drop(e, i)}
    onclick={(e) => click(e, s)}
    onkeydown={(e) => rowKey(e, s, i)}
  >
    <span class="n num">{i + 1}</span>
    <span class="tb"><Thumb resource={s.resource} icon={s.clock ? 'clock' : s.kind === 'live' ? 'monitor' : 'note'} /></span>
    <span class="tt">
      <b>{s.title}</b>
      {#if s.problem}
        <small class="bad"><Icon name="warn" size={11} />{s.problem}</small>
      {:else if s.sound}
        <small class="snd">♪ {s.sound.resource.title}</small>
      {:else}
        <small>{s.clock ? 'Clock' : s.textBody != null ? 'Text' : (s.resource?.kind ?? s.kind)}</small>
      {/if}
    </span>
    <span class="d num">
      {#if s.auto}<span class="auto" transition:scale={{ start: 0.5, duration: 160 }} title={s.ownAuto ? 'Goes on by itself' : 'Goes on by itself: its section runs straight on'}>↷</span>{/if}
      {s.durationMs != null ? fmtMs(s.durationMs) : s.detail}
    </span>
  </div>
{/snippet}

<aside class="outline">
  {#if !plan}
    <header class="hd"><b>Plans</b></header>
    <div class="scroll">
      {#each plans as p (p.id)}
        <button class="plrow list-row" onclick={() => call(ipc.openPlan(p.id))}>
          <b>{p.name}</b>
          <small class="num">{[p.startsAt, stepCount(p.stepCount)].filter(Boolean).join(' · ')}</small>
        </button>
      {/each}
      {#if newName === null}
        <div class="action-row foot">
          <button class="quiet-btn" onclick={() => (newName = '')}><Icon name="plus" size={14} />New plan</button>
        </div>
      {:else}
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="field"
          placeholder="Plan name, then Enter"
          autofocus
          bind:value={newName}
          onkeydown={(e) => {
            if (e.key === 'Enter') createPlan();
            if (e.key === 'Escape') (e.stopPropagation(), (newName = null));
          }}
          onblur={() => (newName = null)}
        />
      {/if}
    </div>
  {:else}
    <header class="hd">
      <div class="ttl">
        <b>{plan.name}</b>
        <small class="num">{stepCount(steps.length)} · {fmtMs(total)}</small>
      </div>
      <button class="go" onclick={start}><Icon name="play" size={12} />Start Show</button>
    </header>
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="scroll"
      class:scoped={fx.styleScope === 'plan'}
      use:replay={['lantern-saved', flashKey('plan')]}
      role="listbox"
      tabindex="-1"
      aria-label="Steps"
      aria-multiselectable="true"
      onclick={(e) => e.target === e.currentTarget && onselect(null)}
      ondragover={(e) => over(e, steps.length)}
      ondragleave={(e) => e.target === e.currentTarget && (dropAt = null)}
      ondrop={(e) => drop(e, steps.length)}
    >
      {#each groups as g (g.section?.id ?? 'head')}
        <div
          class="group"
          class:scoped={fx.styleScope === 'section' && g.section != null && g.section.id === scopedSection}
          use:replay={['lantern-saved', g.section ? flashKey('section', g.section.id) : null]}
        >
          {#if g.section}
            {@const sec = g.section}
            <button class="sec" class:sel={isSel('section', sec.id)} onclick={() => onselect({ kind: 'section', id: sec.id })}>
              <span class="nm">{sec.title}</span>
              <span class="tm num">{sectionTime(sec)}</span>
              {#if sectionFlags(sec).length}
                <span class="flags">
                  {#each sectionFlags(sec) as f (f)}<span class="flag">{f}</span>{/each}
                </span>
              {/if}
            </button>
          {/if}
          {#each g.steps as s (s.id)}{@render row(s)}{/each}
          {#if g.section && !g.steps.length}
            <div class="empty">No steps yet: drag one here, or add below.</div>
          {/if}
        </div>
      {/each}
      {#if dropAt === steps.length}<div class="endmark"></div>{/if}
    </div>
    <div class="adds">
      {#if picked.length}
        <div class="multi" role="toolbar" aria-label="Picked steps">
          <span class="cnt num">{stepCount(group.length)} picked</span>
          <button class="grp" disabled={!group.length} onclick={groupIntoSection}>Group into section</button>
          <button class="cancel" onclick={() => (picked = [])}>Cancel</button>
        </div>
      {/if}
      <div class="action-row">
        <button class="quiet-btn" onclick={addSlide}><Icon name="plus" size={13} />Slide</button>
      </div>
    </div>
  {/if}
</aside>

<style>
  .outline {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-dim);
    border-right: 1px solid var(--hair);
  }
  .hd {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
    min-height: 64px;
    padding: 12px 14px 10px 16px;
    border-bottom: 1px solid var(--hair);
  }
  .hd b {
    display: block;
    font-size: 15px;
    font-weight: 650;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .ttl {
    flex: 1;
    min-width: 0;
  }
  .ttl small {
    display: block;
    margin-top: 3px;
    font-size: 11.5px;
    color: var(--outline);
  }
  .go {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 30px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--on-primary);
    background: var(--primary);
  }
  .go:hover {
    filter: brightness(1.08);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 8px 12px;
    outline: none;
    transition: background-color 0.2s, box-shadow 0.2s;
  }
  /* The Style tab dresses the whole plan: the whole list is framed. */
  .scroll.scoped {
    background: color-mix(in srgb, var(--primary) 4%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 45%, transparent);
  }
  .group {
    margin-top: 12px;
    border-radius: 10px;
    transition: background-color 0.2s, box-shadow 0.2s;
  }
  .group:first-child {
    margin-top: 4px;
  }
  /* The Style tab dresses this section: its header and every step light up together. */
  .group.scoped {
    background: color-mix(in srgb, var(--primary) 7%, transparent);
    box-shadow:
      inset 2px 0 0 var(--primary),
      inset 0 0 0 1px color-mix(in srgb, var(--primary) 22%, transparent);
  }
  .plrow b {
    display: block;
    font-size: 13px;
  }
  .plrow small {
    font-size: 11.5px;
    color: var(--outline);
  }
  .foot {
    margin-top: 8px;
  }
  .adds {
    flex: none;
    padding: 10px 12px 12px;
    border-top: 1px solid var(--hair);
  }
  .adds .quiet-btn {
    padding: 7px 8px;
    gap: 6px;
    font-size: 12.5px;
  }
  .multi {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
    padding: 6px 6px 6px 10px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--primary) 10%, var(--surface-container-low));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 24%, transparent);
  }
  .multi .cnt {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    color: var(--on-surface-variant);
    white-space: nowrap;
  }
  .multi button {
    height: 26px;
    padding: 0 10px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .multi .grp {
    color: var(--on-primary);
    background: var(--primary);
  }
  .multi .grp:hover:not([disabled]) {
    filter: brightness(1.08);
  }
  .multi .grp[disabled] {
    opacity: 0.4;
    cursor: default;
  }
  .multi .cancel {
    color: var(--outline);
  }
  .multi .cancel:hover {
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .field {
    display: block;
    width: 100%;
    margin-top: 8px;
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }

  .sec {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 8px;
    width: 100%;
    padding: 8px 8px 7px;
    border-radius: 8px;
    transition: background-color 0.12s;
  }
  .sec:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .sec.sel {
    background: color-mix(in srgb, var(--primary) 12%, transparent);
  }
  .sec .nm {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font: 700 11px/1.3 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--on-surface-variant);
  }
  .tm {
    font-size: 11px;
    color: var(--outline);
  }
  .flags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    width: 100%;
  }
  .flag {
    padding: 2px 7px;
    border-radius: 10px;
    font-size: 10.5px;
    font-weight: 600;
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 7%, transparent);
  }

  .step {
    position: relative;
    display: grid;
    grid-template-columns: 18px 40px minmax(0, 1fr) auto;
    gap: 9px;
    align-items: center;
    padding: 7px 8px 7px 6px;
    cursor: grab;
  }
  .step.past {
    opacity: 0.5;
  }
  .step.drop {
    box-shadow: inset 0 2px 0 var(--primary);
  }
  /* The line of a sound kept playing, down the gutter of each step it plays under. */
  .step::before {
    content: '';
    position: absolute;
    left: 1px;
    top: 0;
    bottom: -1px;
    width: 2px;
    border-radius: 1px;
    background: color-mix(in srgb, var(--primary) 45%, transparent);
    opacity: 0;
    transition: opacity 0.2s, background-color 0.2s;
  }
  .step.carry::before {
    opacity: 1;
  }
  /* The Style tab dresses only this slide. */
  .step.accent::after {
    content: '';
    position: absolute;
    left: 0;
    top: 5px;
    bottom: 5px;
    width: 2px;
    border-radius: 1px;
    background: var(--primary);
  }
  .n,
  .d {
    font-size: 11.5px;
    color: var(--outline);
    text-align: right;
  }
  .d {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
  }
  .auto {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    font: 700 11px/1 var(--ui);
    color: var(--primary);
    background: color-mix(in srgb, var(--primary) 14%, transparent);
  }
  .tb {
    display: block;
    height: 24px;
  }
  .tt {
    min-width: 0;
  }
  .tt b,
  .tt small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tt b {
    font-size: 12.5px;
    font-weight: 600;
  }
  .tt small {
    font-size: 11px;
    color: var(--outline);
  }
  .tt small.snd {
    color: color-mix(in srgb, var(--primary) 70%, var(--outline));
  }
  .tt small.bad {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--tally-warn);
  }
  .empty {
    padding: 8px 10px;
    font-size: 11.5px;
    color: var(--outline);
  }
  .endmark {
    height: 2px;
    margin-top: 2px;
    background: var(--primary);
    border-radius: 1px;
  }
</style>
