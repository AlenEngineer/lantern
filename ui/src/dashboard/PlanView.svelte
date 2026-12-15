<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { AppSnapshot, FolderTreeNode, PlanListItem, ResourceRef, Section, Step } from '../lib/types';
  import Icon from './Icon.svelte';
  import Monitor from './Monitor.svelte';
  import { call, fmtMs, kindIcon, searchFeed, stepCount, typing } from './util.svelte';

  let { snapshot }: { snapshot: AppSnapshot } = $props();

  const plan = $derived(snapshot.plan);
  const steps = $derived(plan?.steps ?? []);
  const DRAG = 'application/x-lantern';
  // Section look, rename, budget, a loop's count and the step's own settings
  // have no command in ipc.ts yet; their controls show the plan's state and
  // stay disabled.
  const NO_CMD = 'Not wired: no backend command yet';

  /** How a section runs, with `change` made: shuffling only counts while it runs on or loops. */
  function setSection(sec: Section, change: Partial<Pick<Section, 'auto' | 'loop' | 'shuffle'>>) {
    const next = { auto: sec.auto, loop: sec.loop, shuffle: sec.shuffle, ...change };
    call(ipc.setSection(sec.id, next.auto, next.loop, next.shuffle));
  }

  // ── Library ──
  let filter = $state('');
  const search = searchFeed();
  const found = $derived(search.feed.response);
  let tree = $state<FolderTreeNode[]>([]);
  let openFolders = $state(new Set<string>());
  let libPick = $state<ResourceRef | null>(null);

  $effect(() => {
    ipc.folderTree().then((t) => (tree = t), () => (tree = []));
    return search.stop;
  });
  $effect(() => {
    const q = filter;
    const id = setTimeout(() => search.run(q, false), 150);
    return () => clearTimeout(id);
  });

  function toggleFolder(path: string) {
    const next = new Set(openFolders);
    if (!next.delete(path)) next.add(path);
    openFolders = next;
  }

  // ── Plan ──
  let plans = $state<PlanListItem[]>([]);
  $effect(() => {
    if (!plan) ipc.listPlans().then((p) => (plans = p), () => (plans = []));
  });
  let newName = $state<string | null>(null);

  let selected = $state<number | null>(null);
  const selIndex = $derived(steps.findIndex((s) => s.id === selected));
  const selStep = $derived(selIndex >= 0 ? steps[selIndex] : null);
  const insertAt = $derived(selIndex >= 0 ? selIndex + 1 : steps.length);
  let folded = $state(new Set<number>());

  const head = $derived(steps.filter((s) => s.section === null));
  const total = $derived(steps.reduce((n, s) => n + (s.durationMs ?? 0), 0));
  const budget = $derived(plan?.sections.reduce((n, s) => n + (s.plannedMs ?? 0), 0) ?? 0);

  const planFacts = $derived.by(() => {
    const t = snapshot.timing;
    const when = t?.startsAt ? `${t.startsAt}${t.endsAt ? ` – ${t.endsAt}` : ''}` : null;
    const length = `${fmtMs(total)}${budget ? ` / ${fmtMs(budget)}` : ''}`;
    return [when, length, stepCount(steps.length)].filter(Boolean).join(' · ');
  });

  /** Clears the step picked, so the inspector shows the plan's settings. */
  function deselect() {
    selected = null;
    libPick = null;
  }

  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || typing() || (selected === null && !libPick)) return;
    e.stopPropagation();
    e.preventDefault();
    deselect();
  }

  function insert(r: ResourceRef) {
    call(ipc.planAddStep(r.id, insertAt));
  }

  function rowKey(e: KeyboardEvent, s: Step, i: number) {
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      const to = i + (e.key === 'ArrowUp' ? -1 : 1);
      if (to >= 0 && to < steps.length) call(ipc.planMoveStep(s.id, to));
    } else if (e.key === 'Delete') {
      call(ipc.planRemoveStep(s.id));
      selected = null;
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = steps[i + (e.key === 'ArrowUp' ? -1 : 1)];
      if (next) {
        selected = next.id;
        document.getElementById(`step-${next.id}`)?.focus();
      }
    }
  }

  let dropAt = $state<number | null>(null);
  function drop(e: DragEvent, at: number) {
    e.preventDefault();
    dropAt = null;
    const raw = e.dataTransfer?.getData(DRAG);
    if (!raw) return;
    const d = JSON.parse(raw) as { step?: number; resource?: string };
    if (d.step != null) {
      const from = steps.findIndex((s) => s.id === d.step);
      call(ipc.planMoveStep(d.step, from < at ? at - 1 : at));
    } else if (d.resource) call(ipc.planAddStep(d.resource, at));
  }
  function drag(e: DragEvent, d: { step?: number; resource?: string }) {
    e.dataTransfer?.setData(DRAG, JSON.stringify(d));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = d.step != null ? 'move' : 'copy';
  }

  let addOpen = $state(false);
  let lookOpen = $state(false);

  function start() {
    call(ipc.setMode('show').then(() => ipc.take()));
  }
</script>

{#snippet folder(n: FolderTreeNode, depth: number)}
  <button class="src" style:padding-left="{8 + depth * 14}px" onclick={() => toggleFolder(n.path)}>
    <Icon name={n.children.length ? (openFolders.has(n.path) ? 'down' : 'right') : 'folder'} size={13} />
    <span class="nm">{n.name}</span><span class="m num">{n.total}</span>
  </button>
  {#if openFolders.has(n.path)}
    {#each n.children as c (c.path)}{@render folder(c, depth + 1)}{/each}
  {/if}
{/snippet}

{#snippet row(s: Step)}
  {@const i = steps.findIndex((x) => x.id === s.id)}
  <div
    id="step-{s.id}"
    class="row"
    class:sel={selected === s.id}
    class:past={s.place === 'done'}
    class:now={s.place === 'current'}
    class:drop={dropAt === i}
    role="option"
    aria-selected={selected === s.id}
    tabindex="0"
    draggable="true"
    ondragstart={(e) => drag(e, { step: s.id })}
    ondragover={(e) => ((dropAt = i), e.preventDefault())}
    ondragleave={() => (dropAt = null)}
    ondrop={(e) => drop(e, i)}
    onclick={(e) => {
      e.stopPropagation();
      if (selected === s.id) deselect();
      else (selected = s.id), (libPick = null);
    }}
    onkeydown={(e) => rowKey(e, s, i)}
  >
    <span class="n num">{i + 1}</span>
    <span class="tb">{#if s.resource}<Icon name={kindIcon(s.resource.kind)} size={14} />{:else}<Icon name={s.kind === 'live' ? 'monitor' : 'note'} size={14} />{/if}</span>
    <span class="tt"><b>{s.title}</b><small>{s.problem ?? s.resource?.facts ?? s.kind}</small></span>
    <span class="ic" class:bad={!!s.problem}>{#if s.problem}<Icon name="warn" size={14} />{:else if s.auto}↷{/if}</span>
    <span class="d num">{s.detail}</span>
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="cols" onkeydown={escape}>
  <aside class="lib">
    <label class="filter">
      <Icon name="search" size={14} />
      <input bind:value={filter} placeholder="Filter the library" spellcheck="false" />
    </label>
    <div class="scroll">
      {#if filter.trim()}
        {#each found?.results ?? [] as h (h.resource.id + h.sourceId)}
          <button
            class="hit"
            class:on={libPick?.id === h.resource.id}
            draggable="true"
            ondragstart={(e) => drag(e, { resource: h.resource.id })}
            onclick={() => ((libPick = h.resource), (selected = null))}
            ondblclick={() => insert(h.resource)}
            onkeydown={(e) => e.key === 'Enter' && insert(h.resource)}
          >
            <span class="tb"><Icon name={kindIcon(h.resource.kind)} size={13} /></span>
            <span class="tt"><b>{h.resource.title}</b><small>{h.warning ?? h.resource.facts}</small></span>
          </button>
        {/each}
      {:else}
        <div class="lh">Lantern</div>
        {#each found?.bangs ?? [] as b (b.bang)}
          <button class="src" onclick={() => (filter = `!${b.bang} `)}>
            <Icon name="book" size={13} /><span class="nm">{b.name}</span><span class="m"><i>!{b.bang}</i></span>
          </button>
        {/each}
        <div class="lh">Folders</div>
        {#each tree as n (n.path)}{@render folder(n, 0)}{/each}
      {/if}
    </div>
  </aside>

  <section class="mid">
    {#if !plan}
      <div class="pmh"><b>Plans</b></div>
      <div class="pms">
        {#each plans as p (p.id)}
          <button class="plrow" onclick={() => call(ipc.openPlan(p.id))}>
            <b>{p.name}</b><small class="num">{[p.startsAt, stepCount(p.stepCount)].filter(Boolean).join(' · ')}</small>
          </button>
        {/each}
        {#if newName === null}
          <button class="add" onclick={() => (newName = '')}><Icon name="plus" size={14} />New plan</button>
        {:else}
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="inline"
            placeholder="Plan name"
            autofocus
            bind:value={newName}
            onkeydown={(e) => {
              if (e.key === 'Enter' && newName?.trim()) call(ipc.newPlan(newName.trim()));
              if (e.key === 'Enter') newName = null;
            }}
            onblur={() => (newName = null)}
          />
        {/if}
      </div>
    {:else}
      <div class="pmh">
        <div>
          <b>{plan.name}</b>
          <small class="num">{planFacts}</small>
        </div>
        <button class="cta" onclick={start}><Icon name="play" size={14} />Start the service</button>
      </div>
      <!-- Esc on the plan view is the keyboard way to let go of a step. -->
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div
        class="pms"
        role="listbox"
        tabindex="-1"
        onclick={(e) => e.target === e.currentTarget && deselect()}
        ondragover={(e) => e.preventDefault()}
        ondrop={(e) => drop(e, steps.length)}
      >
        {#each head as s (s.id)}{@render row(s)}{/each}
        {#each plan.sections as sec, si (sec.id)}
          {@const loopOn = sec.loop}
          {@const shuffles = sec.auto || sec.loop}
          <div class="psec">
            <button class="fold" aria-label="Fold" onclick={() => {
              const next = new Set(folded);
              if (!next.delete(sec.id)) next.add(sec.id);
              folded = next;
            }}>
              <Icon name={folded.has(sec.id) ? 'right' : 'down'} size={14} />
            </button>
            <span class="nm" title={NO_CMD}>{sec.title}</span>
            <span class="bud num" title={NO_CMD}>
              {fmtMs(sec.elapsedMs ?? 0)}{sec.plannedMs != null ? ` / ${fmtMs(sec.plannedMs)}` : ''}
            </span>
            <div class="pills">
              <button class="pp" class:on={sec.auto} onclick={() => setSection(sec, { auto: !sec.auto })}><Icon name="auto" size={13} />Auto</button>
              <div class="pseg" class:on={loopOn}>
                <span class="pl2"><Icon name="loop" size={13} />Loop</span>
                <button class:on={!loopOn} onclick={() => setSection(sec, { loop: false })}>Off</button>
                <button class:on={loopOn} onclick={() => setSection(sec, { loop: true })}>∞</button>
              </div>
              <button
                class="pp"
                class:on={sec.shuffle && shuffles}
                disabled={!shuffles}
                title={shuffles ? undefined : 'Shuffles only while the section runs on by itself or loops'}
                onclick={() => setSection(sec, { shuffle: !sec.shuffle })}
              ><Icon name="shuffle" size={13} />Shuffle</button>
            </div>
          </div>
          {#if !folded.has(sec.id)}
            {#each steps.filter((s) => s.section === si) as s (s.id)}{@render row(s)}{/each}
          {/if}
        {/each}
        <div class="addwrap">
          <button class="add" onclick={() => (addOpen = !addOpen)}><Icon name="plus" size={14} />Add</button>
          {#if addOpen}
            <div class="addmenu">
              {#each ['Section', 'Live slot', 'Note', 'Blank'] as k (k)}
                <button disabled title={NO_CMD}>{k}</button>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </section>

  <aside class="insp">
    {#if libPick}
      <div class="ih"><b>{libPick.title}</b><small>{libPick.facts}</small></div>
      <div class="facts">
        <div class="fact"><span>Kind</span><span>{libPick.kind}</span></div>
      </div>
      {#if plan}
        <button class="cta wide" onclick={() => libPick && insert(libPick)}>
          <Icon name="plus" size={14} />Add after {selStep ? `step ${selIndex + 1}` : 'the last step'}
        </button>
      {/if}
    {:else if selStep}
      {@const cued = snapshot.stage.preview?.stepId === selStep.id ? snapshot.stage.preview : null}
      <Monitor scene={cued} role="preview" look={snapshot.stage.look} backdrop={snapshot.showQuickSettings.backdrop} />
      {#if !cued}
        <button class="ghost" onclick={() => selStep && call(ipc.cueStep(selStep.id))}>Preview this step</button>
      {:else if cued.frames.length > 1}
        <div class="slides">
          {#each cued.frames as f, i (i)}
            <button class="slide" onclick={() => call(ipc.goFrame(i))}><span class="num">{i + 1}</span>{f.label}</button>
          {/each}
        </div>
      {/if}
      <div class="ih"><b>{selStep.title}</b><small>Step {selIndex + 1}{selStep.section != null ? ` · ${plan?.sections[selStep.section]?.title}` : ''}</small></div>
      <div class="facts">
        {#if selStep.resource}<div class="fact"><span>From</span><span>{selStep.resource.facts}</span></div>{/if}
        <div class="fact"><span>Length</span><span class="num">{selStep.durationMs != null ? fmtMs(selStep.durationMs) : selStep.detail}</span></div>
        <div class="fact">
          <span>When it ends</span>
          <span class="seg" title={NO_CMD}>
            <button class:on={!selStep.auto} disabled>Wait</button>
            <button class:on={selStep.auto} disabled>Auto</button>
          </span>
        </div>
        {#if selStep.problem}<div class="fact bad"><Icon name="warn" size={13} /><span>{selStep.problem}</span></div>{/if}
      </div>
      <button class="ghost danger" onclick={() => selStep && (call(ipc.planRemoveStep(selStep.id)), (selected = null))}>Remove</button>
      <button class="lookh" onclick={() => (lookOpen = !lookOpen)}>
        Look overrides <Icon name={lookOpen ? 'down' : 'right'} size={13} />
      </button>
      {#if lookOpen}{@render look()}{/if}
    {:else if plan}
      <div class="ih"><b>Plan settings</b></div>
      <div class="facts">
        <div class="fact"><span>Name</span><span>{plan.name}</span></div>
        <div class="fact"><span>Starts</span><span class="num">{snapshot.timing?.startsAt ?? '—'}</span></div>
        <div class="fact"><span>Budget</span><span class="num">{budget ? fmtMs(budget) : '—'}</span></div>
        <div class="fact"><span>Folders</span><span class="num">{snapshot.configSummary.folderCount}</span></div>
        <div class="fact"><span>Bibles</span><span class="num">{snapshot.configSummary.bibleCount}</span></div>
      </div>
      <div class="lookh static">Default look</div>
      {@render look()}
    {/if}
  </aside>
</div>

{#snippet look()}
  {@const l = snapshot.stage.look}
  <div class="facts">
    <div class="fact"><span>Background</span><span class="swatch" style:background={l.background}></span></div>
    <div class="fact"><span>Text</span><span class="swatch" style:background={l.text}></span></div>
    <div class="fact"><span>Font</span><span>{l.font ?? 'default'}</span></div>
    <div class="fact"><span>Text size</span><span class="num">{l.minSize}–{l.maxSize}</span></div>
    <div class="fact"><span>Dim picture</span><span class="num">{l.dim}%</span></div>
  </div>
{/snippet}

<style>
  .cols {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 292px minmax(0, 1fr) 360px;
  }
  .lib,
  .insp {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-dim);
  }
  .lib {
    border-right: 1px solid var(--hair);
  }
  .insp {
    border-left: 1px solid var(--hair);
    padding: 16px;
    gap: 12px;
    overflow-y: auto;
  }
  .filter {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    margin: 12px;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--outline);
    background: var(--surface-container-low);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .filter input {
    flex: 1;
    color: var(--on-surface);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 8px 12px;
  }
  .lh {
    padding: 14px 8px 6px;
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .src {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border-radius: 7px;
    font-size: 12.5px;
    color: var(--on-surface-variant);
  }
  .src:hover,
  .hit:hover {
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .nm {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--on-surface);
  }
  .m {
    font-size: 11px;
    color: var(--outline);
  }
  .m i {
    font: 600 11px var(--mono);
    font-style: normal;
    color: var(--primary);
  }
  .hit {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr);
    gap: 10px;
    align-items: center;
    width: 100%;
    padding: 6px 8px;
    border-radius: 8px;
  }
  .hit.on {
    background: color-mix(in srgb, var(--primary) 14%, transparent);
  }
  .tb {
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 4px;
    background: #0d0d0d;
    color: #bbb;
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
    font-size: 13px;
    font-weight: 600;
  }
  .tt small {
    font-size: 11.5px;
    color: var(--outline);
  }

  .mid {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface);
  }
  .pmh {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 72px;
    flex: none;
    padding: 8px 28px 0;
    border-bottom: 1px solid var(--hair);
  }
  .pmh b {
    display: block;
    font-size: 17px;
    font-weight: 650;
  }
  .pmh small {
    display: block;
    margin-top: 4px;
    font-size: 12px;
    color: var(--outline);
  }
  .cta {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    height: 36px;
    padding: 0 16px;
    border-radius: 9px;
    font-weight: 700;
    color: var(--on-primary);
    background: var(--primary);
  }
  .cta:hover {
    filter: brightness(1.08);
  }
  .cta.wide {
    margin: 0;
    justify-content: center;
  }
  .pms {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 28px 28px;
  }
  .plrow {
    display: block;
    width: 100%;
    margin-top: 6px;
    padding: 11px 12px;
    border-radius: 9px;
    background: var(--surface-container-low);
  }
  .plrow:hover {
    background: var(--surface-container);
  }
  .plrow b {
    display: block;
  }
  .plrow small {
    font-size: 12px;
    color: var(--outline);
  }
  .inline {
    display: block;
    width: 100%;
    margin-top: 8px;
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--surface-container);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .psec {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 50px;
    margin-top: 12px;
    padding: 0 2px 0 0;
    border-bottom: 1px solid var(--hair);
  }
  .psec .nm {
    font-size: 14.5px;
    font-weight: 700;
  }
  .fold {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 6px;
    color: var(--outline);
  }
  .bud {
    font-size: 12px;
    color: var(--outline);
  }
  .pills {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .pp {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 11px 0 9px;
    border-radius: 14px;
    font-size: 12px;
    font-weight: 600;
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .pp.on {
    color: var(--on-primary-container);
    background: var(--primary-container);
  }
  .pp[disabled]:not(.on) {
    opacity: 0.45;
  }
  .pp[disabled] {
    cursor: default;
  }
  .pseg {
    display: inline-flex;
    align-items: center;
    height: 28px;
    padding: 2px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .pl2 {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 6px 0 9px;
    font-size: 12px;
    font-weight: 600;
    color: var(--on-surface-variant);
  }
  .pseg.on .pl2 {
    color: var(--primary);
  }
  .pseg button {
    height: 24px;
    min-width: 30px;
    padding: 0 9px;
    border-radius: 12px;
    font: 600 12px/1 var(--mono);
    color: var(--outline);
  }
  .pseg button.on {
    color: var(--on-surface);
    background: var(--surface-container-highest);
  }
  .row {
    display: grid;
    grid-template-columns: 26px 44px minmax(0, 1fr) 18px 58px;
    gap: 12px;
    align-items: center;
    height: 46px;
    margin-top: 2px;
    padding: 0 8px 0 4px;
    border-radius: 8px;
    cursor: grab;
    outline: none;
  }
  .row:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .row.sel,
  .row:focus-visible {
    background: color-mix(in srgb, var(--primary) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 40%, transparent);
  }
  .row.drop {
    box-shadow: inset 0 2px 0 var(--primary);
  }
  .row.past {
    opacity: 0.5;
  }
  .row.now {
    box-shadow: inset 3px 0 0 var(--on-surface-variant);
  }
  .row .n,
  .row .d {
    font-size: 12px;
    color: var(--outline);
    text-align: right;
  }
  .ic {
    display: grid;
    place-items: center;
    color: var(--primary);
  }
  .ic.bad {
    color: var(--tally-warn);
  }
  .addwrap {
    position: relative;
    margin-top: 10px;
  }
  .add {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    padding: 8px 12px;
    border-radius: 8px;
    font-size: 13px;
    color: var(--outline);
  }
  .add:hover {
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .addmenu {
    display: flex;
    gap: 6px;
    padding: 4px 12px;
  }
  .addmenu button {
    height: 28px;
    padding: 0 11px;
    border-radius: 14px;
    font-size: 12px;
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .addmenu button[disabled] {
    opacity: 0.45;
    cursor: default;
  }

  .ih b {
    display: block;
    font-size: 15px;
    font-weight: 650;
  }
  .ih small {
    display: block;
    margin-top: 3px;
    font-size: 12px;
    color: var(--outline);
  }
  .facts {
    display: flex;
    flex-direction: column;
  }
  .fact {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    gap: 10px;
    align-items: center;
    min-height: 34px;
    border-bottom: 1px solid var(--hair);
    font-size: 12.5px;
  }
  .fact > span:first-child {
    color: var(--on-surface-variant);
  }
  .fact.bad {
    grid-template-columns: 16px 1fr;
    color: var(--tally-warn);
  }
  .swatch {
    width: 28px;
    height: 16px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.25);
  }
  .seg {
    display: inline-flex;
    width: fit-content;
    padding: 2px;
    border-radius: 7px;
    background: var(--surface-container-lowest);
  }
  .seg button {
    padding: 4px 10px;
    border-radius: 5px;
    font-size: 12px;
    color: var(--outline);
    cursor: default;
  }
  .seg button.on {
    color: var(--on-surface);
    background: var(--surface-container-highest);
  }
  .slides {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .slide {
    display: flex;
    gap: 6px;
    padding: 4px 8px;
    border-radius: 6px;
    font-size: 12px;
    background: var(--surface-container-low);
  }
  .slide .num {
    color: var(--outline);
  }
  .ghost {
    align-self: flex-start;
    padding: 6px 10px;
    border-radius: 7px;
    font-size: 12.5px;
    color: var(--on-surface-variant);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .ghost:hover {
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .ghost.danger:hover {
    color: var(--on-surface);
  }
  .lookh {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    font: 700 11px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--on-surface-variant);
  }
</style>
