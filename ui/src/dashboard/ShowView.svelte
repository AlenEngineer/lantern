<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { AppSnapshot, PlanListItem, Step } from '../lib/types';
  import Icon from './Icon.svelte';
  import { layer } from './keys';
  import Monitor from './Monitor.svelte';
  import OverlaysPopover from './OverlaysPopover.svelte';
  import Thumb from './Thumb.svelte';
  import { call, fmtMs, stepCount } from './util.svelte';

  interface Props {
    snapshot: AppSnapshot;
    /** What a first press armed, for a second one to do. */
    armed: string | null;
    /** Runs a call that may end a show, and says what it left unkept. */
    tell: (p: Promise<string | null>) => void;
    onEnd: () => void;
  }
  let { snapshot, armed, tell, onEnd }: Props = $props();

  const st = $derived(snapshot.showState);
  const stage = $derived(snapshot.stage);
  const program = $derived(stage.program);
  const tally = $derived<'live' | 'warn' | 'blk' | 'idle'>(
    st === 'on_air' ? 'live' : st === 'detour' ? 'warn' : st === 'covered' ? 'blk' : 'idle',
  );

  // ── Nothing shown yet, and no plan: the saved plans ──
  const hasPlan = $derived(!!snapshot.plan);
  let plans = $state<PlanListItem[]>([]);
  $effect(() => {
    if (!hasPlan) ipc.listPlans().then((p) => (plans = p), () => (plans = []));
  });
  let newName = $state<string | null>(null);
  function createPlan() {
    const name = newName?.trim();
    newName = null;
    if (name) tell(ipc.newPlan(name));
  }

  // ── A show without a plan grows one, to keep ──
  const canKeep = $derived(snapshot.inShow && !snapshot.plannedShow && !!snapshot.plan?.steps.length);
  let keepName = $state<string | null>(null);
  function keep(typed: string) {
    keepName = null;
    const name = typed.trim();
    if (name) tell(ipc.keepShowAsPlan(name).then((elsewhere) => elsewhere ?? `Kept in “${name}”`));
  }

  // ── Plan: sections, folded once done ──
  interface Group {
    key: string;
    title: string | null;
    auto: boolean;
    plannedMs: number | null;
    elapsedMs: number | null;
    steps: Step[];
    done: boolean;
  }
  const groups = $derived.by((): Group[] => {
    const plan = snapshot.plan;
    if (!plan) return [];
    const head = plan.steps.filter((s) => s.section === null);
    const out: Group[] = head.length
      ? [{ key: 'head', title: null, auto: false, plannedMs: null, elapsedMs: null, steps: head, done: false }]
      : [];
    plan.sections.forEach((sec, i) => {
      const steps = plan.steps.filter((s) => s.section === i);
      out.push({
        key: `s${sec.id}`,
        title: sec.title,
        auto: sec.auto,
        plannedMs: sec.plannedMs,
        elapsedMs: sec.elapsedMs,
        steps,
        done: steps.length > 0 && steps.every((s) => s.place === 'done'),
      });
    });
    return out;
  });
  const numbers = $derived(new Map(snapshot.plan?.steps.map((s, i) => [s.id, i + 1]) ?? []));
  const currentId = $derived(snapshot.plan?.steps.find((s) => s.place === 'current')?.id ?? null);
  const over = (g: Group) =>
    g.plannedMs != null && g.elapsedMs != null && g.elapsedMs > g.plannedMs
      ? `+${fmtMs(g.elapsedMs - g.plannedMs)}`
      : null;

  let sparesOpen = $state(false);

  // ── Deck ──
  const frameAt = $derived(program?.media.type === 'frames' ? program.media.frame : -1);
  const timed = $derived(program?.media.type === 'timed' ? program.media : null);
  let scrub = $state<number | null>(null);
  const takeWord = $derived(st === 'ready' ? 'BEGIN' : 'TAKE');
  const canTake = $derived(st === 'ready' || !!stage.preview);

  // How tall the controls are, wrapped or not: App's toasts sit just above them.
  let ctlH = $state(0);
  $effect(() => {
    if (!ctlH) return;
    const root = document.documentElement.style;
    root.setProperty('--ctl-h', `${ctlH}px`);
    return () => root.removeProperty('--ctl-h');
  });

  // ── Overlays on air: each a chip under the program, one click to take it down ──
  const overlays = $derived(stage.overlays);
  const onAir = $derived.by(() => {
    const o = overlays;
    const out: { key: 'logo' | 'banner' | 'clock'; label: string }[] = [];
    if (o.logo.enabled && o.logo.url) out.push({ key: 'logo', label: 'Logo' });
    if (o.banner.enabled && o.banner.title.trim())
      out.push({ key: 'banner', label: `${o.banner.position === 'top' ? 'Alert' : 'Lower third'}: ${o.banner.title}` });
    if (o.clock.enabled) out.push({ key: 'clock', label: 'Clock' });
    return out;
  });
  function takeDown(key: 'logo' | 'banner' | 'clock') {
    const o = overlays;
    call(ipc.setOverlays({ ...o, [key]: { ...o[key], enabled: false } }));
  }
</script>

{#snippet queued()}
  {#if snapshot.queue.length}
    <div class="qhead"><Icon name="queue" size={13} />Up next · Queued</div>
    {#each snapshot.queue as q (q.key)}
      <div class="step qd" class:next={stage.preview?.queued && stage.preview.resource.id === q.resource.id}>
        <span class="rail"><span class="dot"></span></span>
        <span class="n"><span class="qt"><Thumb resource={q.resource} size="sm" /></span></span>
        <span class="t">{q.resource.title}</span>
        <button class="qx" aria-label="Remove" onclick={() => call(ipc.queueRemove(q.key))}>
          <Icon name="x" size={13} />
        </button>
      </div>
    {/each}
  {/if}
{/snippet}

<div class="cols">
  <aside class="left">
    {#if !hasPlan}
      <div class="colhead">Plans</div>
      <div class="plans">
        {#each plans as p (p.id)}
          <button class="plrow list-row" onclick={() => tell(ipc.openPlan(p.id))}>
            <span><b>{p.name}</b><small class="num">{#if p.startsAt}{p.startsAt} · {/if}{stepCount(p.stepCount)}</small></span>
            <span class="go"><Icon name="right" size={14} /></span>
          </button>
        {/each}
        {#if newName === null}
          <div class="action-row newrow">
            <button class="quiet-btn" onclick={() => (newName = '')}><Icon name="plus" size={14} />New plan</button>
          </div>
        {:else}
          <input
            class="inline"
            placeholder="Plan name"
            use:layer={{ kind: 'field', close: () => (newName = null) }}
            bind:value={newName}
            onkeydown={(e) => e.key === 'Enter' && createPlan()}
            onblur={() => (newName = null)}
          />
        {/if}
      </div>
      {#if snapshot.queue.length}<div class="loose">{@render queued()}</div>{/if}
    {:else}
      <div class="plan">
        {#each groups as g (g.key)}
          {#if g.done}
            <div class="fold">
              <Icon name="right" size={13} /><span class="fn">{g.title}</span>
              <span class="r num">
                {fmtMs(g.elapsedMs)}
                {#if over(g)}<span class="over">{over(g)}</span>{/if}
              </span>
            </div>
          {:else}
            {#if g.title !== null}
              <div class="sec">
                {g.title}
                {#if g.auto}<span class="sic" title="Auto">↷</span>{/if}
                {#if g.plannedMs != null}<span class="bud num">{fmtMs(g.plannedMs)}</span>{/if}
              </div>
            {/if}
            {#each g.steps as s (s.id)}
              {@const live = s.id === currentId}
              <button
                class="step"
                class:done={s.place === 'done'}
                class:live={live && st !== 'detour'}
                class:paused={live && st === 'detour'}
                class:next={stage.preview?.stepId === s.id}
                class:bad={!!s.problem}
                title={s.problem ?? undefined}
                onclick={() => call(ipc.cueStep(s.id))}
              >
                <span class="rail"><span class="dot"></span></span>
                <span class="n num">{numbers.get(s.id)}</span>
                <span class="t">{s.title}</span>
                <span class="rt">
                  {#if s.problem}<Icon name="warn" size={13} />{/if}
                  {#if s.auto}<span class="au" title="Auto">↷</span>{/if}
                  <span class="d num">{s.detail}</span>
                </span>
              </button>
              {#if live}{@render queued()}{/if}
            {/each}
          {/if}
        {/each}
        {#if currentId === null}{@render queued()}{/if}
      </div>
      {#if canKeep}
        {#if keepName !== null}
          <input
            class="inline"
            placeholder="Plan name"
            use:layer={{ kind: 'field', close: () => (keepName = null) }}
            bind:value={keepName}
            onkeydown={(e) => e.key === 'Enter' && keep(keepName ?? '')}
            onblur={() => (keepName = null)}
          />
        {:else if snapshot.plan?.name}
          {@const name = snapshot.plan.name}
          <button class="keep" onclick={() => keep(name)}>Keep in “{name}”</button>
        {:else}
          <button class="keep" onclick={() => (keepName = '')}>Keep as a plan</button>
        {/if}
      {/if}
    {/if}

    {#if snapshot.spares.length}
      <div class="spares" class:open={sparesOpen}>
        <button class="sph" onclick={() => (sparesOpen = !sparesOpen)}>
          Spares <span class="cnt">({snapshot.spares.length})</span><span class="chev"><Icon name="down" size={13} /></span>
        </button>
        {#if sparesOpen}
          {#each snapshot.spares as r (r.id)}
            <div class="spr list-row">
              <button class="spq" onclick={() => call(ipc.queueAdd(r.id))}>
                <span class="tb"><Thumb resource={r} /></span>
                <span class="tt"><b>{r.title}</b><small>{r.facts}</small></span>
              </button>
              <button class="pl" aria-label="Play now" onclick={() => call(ipc.playNow(r.id))}>
                <Icon name="play" size={13} />
              </button>
            </div>
          {/each}
        {/if}
      </div>
    {/if}
  </aside>

  <section class="deck">
    <div class="above">
      {#if st === 'crash_pickup'}
        <div class="banner">
          <span class="ic"><Icon name="warn" size={15} /></span>
          <b>Closed unexpectedly</b>
          <button class="pick" onclick={() => call(ipc.returnToPlan())}>Pick up</button>
          <button class="end" class:arm={armed === 'end'} onclick={onEnd}>{armed === 'end' ? 'Click again to end' : 'End show'}</button>
        </div>
      {/if}

      <div class="mons">
        <Monitor
          scene={stage.preview}
          role="preview"
          look={stage.look}
          textScale={snapshot.showQuickSettings.textScale}
          fadeMs={snapshot.showQuickSettings.fadeMs}
          backdrop={snapshot.showQuickSettings.backdrop}
          warning={snapshot.preflightWarning}
        />
        <div class="flow"><Icon name="arrow" size={20} /></div>
        <div class="pgm">
          <Monitor
            scene={st === 'crash_pickup' ? null : program}
            role="program"
            {tally}
            look={stage.look}
            textScale={snapshot.showQuickSettings.textScale}
            fadeMs={snapshot.showQuickSettings.fadeMs}
            covered={stage.covered}
            muted={stage.muted}
            backdrop={snapshot.showQuickSettings.backdrop}
            {overlays}
          >
            {#if timed && st !== 'crash_pickup'}
              {@const dur = timed.durationMs ?? 0}
              <div class="transport">
                <button
                  aria-label={timed.playback === 'playing' ? 'Pause' : 'Play'}
                  onclick={() => call(ipc.mediaControl({ type: timed.playback === 'playing' ? 'pause' : 'play' }))}
                >
                  <Icon name={timed.playback === 'playing' ? 'pause' : 'play'} size={12} />
                </button>
                <input
                  type="range"
                  min="0"
                  max={dur}
                  step="100"
                  disabled={!dur}
                  value={scrub ?? timed.positionMs}
                  oninput={(e) => (scrub = e.currentTarget.valueAsNumber)}
                  onchange={(e) => {
                    call(ipc.mediaControl({ type: 'seek', positionMs: e.currentTarget.valueAsNumber }));
                    scrub = null;
                    e.currentTarget.blur();
                  }}
                />
                <span class="num">{dur ? `−${fmtMs(dur - timed.positionMs)}` : fmtMs(timed.positionMs)}</span>
              </div>
            {/if}
          </Monitor>
          {#if onAir.length}
            <div class="onair" aria-label="Overlays on air">
              {#each onAir as o (o.key)}
                <button class="oc" title="Take down: {o.label}" onclick={() => takeDown(o.key)}>
                  <span class="ot">{o.label}</span><Icon name="x" size={11} />
                </button>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      {#if program && program.frames.length > 1 && st !== 'crash_pickup'}
        <div class="strip">
          {#each program.frames as f, i (i)}
            <button
              class="fr"
              class:air={i === frameAt}
              class:warn={i === frameAt && st === 'detour'}
              class:shown={i < frameAt}
              onclick={() => call(ipc.goFrame(i))}
            >
              <span class="fh num">{f.label || i + 1}</span>
              {#if f.text}<p>{f.text}</p>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="ctl" bind:offsetHeight={ctlH}>
      <button class="b cov" class:on={stage.cover} title="Ctrl B" onclick={() => call(ipc.setCover(!stage.cover))}>
        <Icon name="cover" size={15} />Cover<span class="kb">Ctrl B</span>
      </button>
      <OverlaysPopover {overlays} />
      <button class="undo" disabled={!snapshot.undoLabel} onclick={() => call(ipc.undo())}>
        <Icon name="undo" size={15} />
        {#if snapshot.undoLabel}<q>{snapshot.undoLabel}</q>{/if}
      </button>
      {#if st === 'detour'}
        <button class="b back" onclick={() => call(ipc.returnToPlan())}>
          <Icon name="back" size={15} />Back to the plan
        </button>
      {/if}
      <button class="b tk" disabled={!canTake} onclick={() => call(ipc.take())}>
        {takeWord}
        {#if stage.preview}<span>{stage.preview.resource.title}</span>{/if}
      </button>
    </div>
  </section>
</div>

<style>
  .cols {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
  }
  .left {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-dim);
    border-right: 1px solid var(--hair);
  }
  .colhead {
    height: 46px;
    flex: none;
    display: flex;
    align-items: center;
    padding: 4px 20px 0;
    font: 700 11.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--on-surface-variant);
  }
  .plans {
    padding: 2px 12px 0;
  }
  .plrow {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    padding: 11px 12px;
  }
  .plrow b {
    display: block;
    font-size: 14px;
    font-weight: 600;
  }
  .plrow small {
    display: block;
    margin-top: 3px;
    font-size: 12px;
    color: var(--outline);
  }
  .go {
    opacity: 0;
    color: var(--on-surface-variant);
  }
  .plrow:hover .go {
    opacity: 1;
  }
  .newrow {
    margin-top: 6px;
  }
  .inline {
    display: block;
    width: calc(100% - 20px);
    margin: 8px 10px;
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--surface-container);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .loose {
    padding: 8px 12px 0;
  }
  .spq {
    display: grid;
    grid-template-columns: 48px 1fr;
    gap: 10px;
    align-items: center;
    width: 100%;
    padding: 6px 10px;
    min-width: 0;
  }
  .tb {
    display: block;
    width: 48px;
    height: 27px;
  }
  .qt {
    display: block;
    width: 24px;
    height: 16px;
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
  .keep {
    flex: none;
    margin: 10px 20px 14px;
    height: 34px;
    padding: 0 14px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 600;
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .keep:hover {
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }

  .plan {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 12px 14px;
    scrollbar-width: thin;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 10px 0 12px;
    font-size: 13px;
    color: var(--outline);
  }
  .fn {
    color: var(--on-surface-variant);
    font-weight: 600;
  }
  .fold .r {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
  }
  .over {
    font: 600 11px/1 var(--mono);
    padding: 3px 5px;
    border-radius: 4px;
    color: var(--tally-warn);
    background: color-mix(in srgb, var(--tally-warn) 13%, transparent);
  }
  .sec {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 20px 10px 8px 12px;
    font-size: 13px;
    font-weight: 700;
  }
  .sic,
  .au {
    color: var(--outline);
    font-weight: 600;
  }
  .bud {
    margin-left: auto;
    font-size: 12px;
    color: var(--outline);
    font-weight: 500;
  }
  .step {
    position: relative;
    display: grid;
    grid-template-columns: 24px 26px minmax(0, 1fr) auto;
    align-items: center;
    width: 100%;
    height: 40px;
    padding: 0 10px 0 0;
    margin-bottom: 2px;
    border-radius: 8px;
    font-size: 13.5px;
  }
  .step:hover {
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .rail {
    display: grid;
    place-items: center;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    border: 1.5px solid var(--outline);
  }
  .n {
    display: flex;
    align-items: center;
    font-size: 12px;
    color: var(--outline);
  }
  .t {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rt {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
    color: var(--outline);
  }
  .d {
    font-size: 12px;
  }
  .step.done {
    opacity: 0.45;
  }
  .step.bad .rt {
    color: var(--tally-warn);
  }
  .step.live,
  .step.paused {
    height: 52px;
    margin: 4px 0 6px;
    font-weight: 700;
  }
  .step.live {
    background: color-mix(in srgb, var(--tally-live) 14%, var(--surface-dim));
  }
  .step.paused {
    background: color-mix(in srgb, var(--tally-warn) 11%, var(--surface-dim));
  }
  .step.next {
    background: color-mix(in srgb, var(--tally-cued) 8%, var(--surface-dim));
  }
  .step.live::before,
  .step.paused::before,
  .step.next::before {
    content: '';
    position: absolute;
    left: -12px;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--tally-live);
  }
  .step.paused::before {
    background: var(--tally-warn);
  }
  .step.next::before {
    background: var(--tally-cued);
  }
  .step.live .dot {
    background: var(--tally-live);
    border-color: var(--tally-live);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--tally-live) 30%, transparent);
  }
  .step.paused .dot {
    border: 2px solid var(--tally-warn);
  }
  .step.next .dot {
    border: 2px solid var(--tally-cued);
  }
  .qhead {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 10px 0 12px;
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--tally-cued) 72%, var(--on-surface-variant));
  }
  .step.qd .dot {
    border-style: dashed;
    border-color: color-mix(in srgb, var(--tally-cued) 70%, var(--outline));
  }
  .qx {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    color: var(--outline);
    opacity: 0.55;
  }
  .step:hover .qx {
    opacity: 1;
  }
  .qx:hover {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 10%, transparent);
  }

  .spares {
    flex: none;
    margin-top: auto;
    padding: 4px 12px 6px;
    border-top: 1px solid var(--hair);
    max-height: 45%;
    overflow-y: auto;
  }
  .sph {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 34px;
    padding: 0 8px 0 10px;
    border-radius: 7px;
    font: 700 11px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--on-surface-variant);
  }
  .sph:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .cnt {
    font-family: var(--mono);
    color: var(--outline);
  }
  .chev {
    margin-left: auto;
    display: flex;
    color: var(--outline);
    transition: transform 0.18s;
  }
  .spares.open .chev {
    transform: rotate(180deg);
  }
  .spr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    padding: 0 6px 0 0;
  }
  .pl {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 7px;
    color: var(--on-surface-variant);
  }
  .pl:hover {
    color: var(--tally-warn);
    background: color-mix(in srgb, var(--tally-warn) 14%, transparent);
  }

  .deck {
    --deck-top: 16px;
    --deck-side: 28px;
    /* How far a monitor's ring reaches past its screen, and a little more. */
    --ring: 12px;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: var(--deck-top) var(--deck-side) 0;
    background: var(--surface);
    overflow-y: auto;
  }
  .above {
    display: contents;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 14px;
    padding: 9px 14px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--tally-warn) 7%, var(--surface-container-low));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tally-warn) 30%, transparent);
  }
  .banner .ic {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--tally-warn);
    background: color-mix(in srgb, var(--tally-warn) 14%, transparent);
  }
  .banner b {
    font-size: 13.5px;
  }
  .banner .pick {
    margin-left: auto;
    height: 32px;
    padding: 0 16px;
    border-radius: 8px;
    font-weight: 700;
    color: var(--on-tally-cued);
    background: var(--tally-cued);
  }
  .banner .end.arm {
    font-weight: 700;
    color: var(--tally-live);
  }
  .banner .end {
    font-size: 12.5px;
    color: var(--outline);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .mons {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 40px minmax(0, 1fr);
    align-items: start;
  }
  .pgm {
    min-width: 0;
  }
  .onair {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .oc {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    max-width: 100%;
    height: 26px;
    padding: 0 8px 0 11px;
    border-radius: 13px;
    font-size: 12px;
    font-weight: 600;
    color: var(--on-surface);
    background: color-mix(in srgb, var(--primary) 12%, var(--surface-container));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 38%, transparent);
    transition: background-color 0.12s;
  }
  .oc:hover {
    background: color-mix(in srgb, var(--primary) 22%, var(--surface-container));
  }
  .ot {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .flow {
    align-self: stretch;
    display: grid;
    place-items: center;
    padding-top: 34px;
    color: var(--outline-variant);
    pointer-events: none;
  }
  .transport {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    font-size: 11px;
    color: var(--on-scrim);
    background: linear-gradient(transparent, var(--scrim));
  }
  .transport button {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
  }
  .transport input {
    flex: 1;
    height: 3px;
    accent-color: var(--on-scrim);
  }
  .strip {
    margin-top: 22px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 12px;
  }
  .fr {
    min-height: 90px;
    padding: 10px 14px 12px;
    border-radius: 9px;
    border: 1px solid transparent;
    background: var(--surface-container-low);
  }
  .fr:hover {
    background: var(--surface-container);
    border-color: var(--outline-variant);
  }
  .fh {
    display: flex;
    gap: 7px;
    margin-bottom: 6px;
    font-size: 12px;
    color: var(--outline);
  }
  .fr p {
    margin: 0;
    font: 14px/1.4 var(--serif);
    color: var(--on-surface-variant);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .fr.shown {
    opacity: 0.55;
  }
  .fr.air {
    border: 2px solid var(--tally-live);
    background: color-mix(in srgb, var(--tally-live) 10%, var(--surface));
  }
  .fr.air.warn {
    border-color: var(--tally-warn);
    background: color-mix(in srgb, var(--tally-warn) 9%, var(--surface));
  }
  .fr.air p,
  .fr.air .fh {
    color: var(--on-surface);
  }
  .ctl {
    /* The parts the narrow row's widths are worked out from. */
    --b-gap: 9px;
    --undo-pad: 10px;
    --undo-gap: 7px;
    --undo-icon: 15px;
    --undo-max: 300px;
    --tk-pad: 22px;
    --tk-word: 40px;
    --tk-max: 330px;
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 0 18px;
    border-top: 1px solid var(--hair);
  }
  .b {
    height: 44px;
    display: flex;
    align-items: center;
    gap: var(--b-gap);
    padding: 0 18px;
    border-radius: 10px;
    font-weight: 600;
    font-size: 13.5px;
    white-space: nowrap;
    color: var(--on-surface);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .b:active {
    transform: translateY(1px);
  }
  .b[disabled] {
    opacity: 0.38;
    pointer-events: none;
  }
  .b.cov.on {
    background: var(--hatch);
    color: var(--on-hatch);
    box-shadow:
      inset 0 0 0 1.5px var(--outline),
      0 0 0 3px color-mix(in srgb, var(--tally-blackout) 55%, transparent);
    text-shadow: var(--hatch-shadow);
  }
  .kb {
    font: 500 11px/1 var(--mono);
    color: var(--outline);
  }
  .undo {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--undo-gap);
    max-width: var(--undo-max);
    padding: 6px var(--undo-pad);
    border-radius: 8px;
    font-size: 13px;
    color: var(--on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
  }
  .undo:hover {
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .undo[disabled] {
    opacity: 0.35;
    pointer-events: none;
  }
  .undo q {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .b.back,
  .b.tk {
    height: 52px;
    padding: 0 var(--tk-pad);
    max-width: var(--tk-max);
    font-weight: 800;
    font-size: 14px;
    box-shadow: none;
  }
  .b.back {
    color: var(--on-tally-warn);
    background: var(--tally-warn);
  }
  .b.tk {
    letter-spacing: 0.06em;
    color: var(--on-tally-cued);
    background: var(--tally-cued);
    box-shadow: 0 6px 18px color-mix(in srgb, var(--tally-cued) 26%, transparent);
  }
  .b.tk span {
    font-weight: 600;
    letter-spacing: 0;
    font-size: 12.5px;
    opacity: 0.8;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Narrow, as in Plan mode: what is above the controls scrolls by itself, and
     the row wraps under it instead of running off the side. Undo and Take
     start at their least, so a line breaks only when they don't fit even cut
     short; then they grow back to their words, Take first. */
  @media (max-width: 1180px) {
    .deck {
      padding: 0;
    }
    .above {
      display: block;
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      /* Room around it for the monitors' rings, which a scroller would clip. */
      padding: var(--deck-top) var(--deck-side) var(--ring);
      scroll-padding-block: var(--ring);
    }
    .ctl {
      flex: none;
      flex-wrap: wrap;
      justify-content: flex-end;
      margin: 0 var(--deck-side);
    }
    .undo {
      flex: 1 1 calc(2 * var(--undo-pad) + var(--undo-icon));
      min-width: 0;
      max-width: fit-content;
    }
    .undo q {
      max-width: calc(var(--undo-max) - 2 * var(--undo-pad) - var(--undo-icon) - var(--undo-gap));
    }
    .b.tk {
      flex: 1000 1 calc(2 * var(--tk-pad) + var(--tk-word) + var(--b-gap));
      min-width: 0;
      max-width: fit-content;
    }
    .b.tk span {
      max-width: calc(var(--tk-max) - 2 * var(--tk-pad) - var(--tk-word) - var(--b-gap));
    }
  }
  /* Cover, Overlays and Undo share a line; Cover's key is in its tooltip. */
  @media (max-width: 700px) {
    .cov .kb {
      display: none;
    }
  }
</style>
