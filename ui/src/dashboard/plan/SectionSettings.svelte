<!--
  A section's settings: its title, whether it runs straight on, loops or
  mixes its steps, and its time budget. Every change saves at once.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { ipc } from '../../lib/ipc';
  import type { Section } from '../../lib/types';
  import { fmtMs } from '../util.svelte';
  import type { PlanFeedback } from './feedback.svelte';
  import { mmss, parseMmss } from './plan';
  import Segmented from './Segmented.svelte';
  import Toggle from './Toggle.svelte';

  let { section, fx }: { section: Section; fx: PlanFeedback } = $props();

  type Loop = 'off' | 'forever' | 'count';
  const MIN_ROUNDS = 2;
  const MAX_ROUNDS = 10;

  const loop = $derived<Loop>(!section.loop ? 'off' : section.loopMode === 'count' ? 'count' : 'forever');
  const rounds = $derived(Math.min(MAX_ROUNDS, Math.max(MIN_ROUNDS, section.loopCount ?? MIN_ROUNDS)));
  const mixes = $derived(section.auto || loop !== 'off');

  let title = $state('');
  let budget = $state('');
  // The fields start from the section, and follow it while not being edited.
  $effect(() => {
    const t = section.title;
    const b = section.plannedMs;
    untrack(() => {
      if (document.activeElement !== titleEl) title = t;
      if (document.activeElement !== budgetEl) budget = b ? mmss(Math.round(b / 1000)) : '';
    });
  });
  let titleEl = $state<HTMLInputElement>();
  let budgetEl = $state<HTMLInputElement>();

  /** Sends the whole of how the section runs, with `change` made: the
   * command takes it all at once, and a count left out loops for ever. */
  function save(change: { auto?: boolean; loop?: Loop; rounds?: number; shuffle?: boolean; title?: string; plannedMs?: number }) {
    const mode = change.loop ?? loop;
    fx.track(
      ipc.setSection(section.id, change.auto ?? section.auto, mode !== 'off', change.shuffle ?? section.shuffle, {
        loopCount: mode === 'count' ? (change.rounds ?? rounds) : null,
        title: change.title ?? null,
        plannedMs: change.plannedMs ?? null,
      }),
      'section',
      section.id,
    );
  }

  function saveTitle() {
    const t = title.trim();
    if (!t) title = section.title;
    else if (t !== section.title) save({ title: t });
  }

  function saveBudget() {
    const text = budget.trim();
    const seconds = text ? parseMmss(text) : 0;
    if (seconds == null) {
      budget = section.plannedMs ? mmss(Math.round(section.plannedMs / 1000)) : '';
      return;
    }
    const ms = seconds * 1000;
    if (ms !== (section.plannedMs ?? 0)) save({ plannedMs: ms });
    budget = seconds ? mmss(seconds) : '';
  }

  const enter = (e: KeyboardEvent) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur();
</script>

<div class="sect">
  <div class="k">Section</div>
  <input
    class="title"
    bind:this={titleEl}
    bind:value={title}
    aria-label="Section title"
    spellcheck="false"
    onkeydown={enter}
    onblur={saveTitle}
  />

  <div class="group">
    <Toggle label="Straight on" on={section.auto} onchange={(v) => save({ auto: v })} />
    <p class="note">Each step goes on to the next by itself.</p>
  </div>

  <div class="group">
    <div class="line">
      <span class="lb">Loop</span>
      <Segmented
        ariaLabel="Loop"
        value={loop}
        options={[
          { value: 'off', label: 'Off' },
          { value: 'forever', label: 'Forever' },
          { value: 'count', label: `×${rounds}` },
        ]}
        onchange={(v) => save({ loop: v })}
      />
    </div>
    {#if loop === 'count'}
      <div class="line">
        <span class="lb sub">Rounds</span>
        <div class="step">
          <button aria-label="Fewer rounds" disabled={rounds <= MIN_ROUNDS} onclick={() => save({ rounds: rounds - 1 })}>−</button>
          <span class="num">{rounds}</span>
          <button aria-label="More rounds" disabled={rounds >= MAX_ROUNDS} onclick={() => save({ rounds: rounds + 1 })}>+</button>
        </div>
      </div>
    {/if}
  </div>

  <div class="group">
    <Toggle label="Mix" on={section.shuffle && mixes} disabled={!mixes} onchange={(v) => save({ shuffle: v })} />
    <p class="note">
      {mixes ? 'Plays its steps in a new order each round.' : 'Mixing needs Straight on or Loop.'}
    </p>
  </div>

  <div class="group">
    <div class="line">
      <span class="lb">Time budget</span>
      <input
        class="budget num"
        bind:this={budgetEl}
        bind:value={budget}
        placeholder="mm:ss"
        aria-label="Time budget"
        onkeydown={enter}
        onblur={saveBudget}
      />
    </div>
    <p class="note">
      {section.elapsedMs != null ? `${fmtMs(section.elapsedMs)} spent so far. ` : ''}Empty or 0 takes the budget away.
    </p>
  </div>
</div>

<style>
  .sect {
    width: min(100%, 520px);
    margin: 0 auto;
    padding: 28px 4px;
  }
  .k {
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .title {
    display: block;
    width: 100%;
    margin: 8px 0 18px;
    padding: 6px 0;
    font-size: 22px;
    font-weight: 650;
    border-bottom: 1px solid var(--hair);
    transition: border-color 0.12s;
  }
  .title:focus {
    border-bottom-color: var(--outline-variant);
  }
  .group {
    padding: 12px 0;
    border-bottom: 1px solid var(--hair);
  }
  .group:last-child {
    border-bottom: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 34px;
  }
  .lb {
    flex: 1;
    font-size: 13px;
  }
  .lb.sub {
    color: var(--on-surface-variant);
  }
  .note {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--outline);
  }
  .step {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: 9px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .step button {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    text-align: center;
    color: var(--on-surface-variant);
  }
  .step button:hover:not([disabled]) {
    background: var(--surface-container-highest);
  }
  .step button[disabled] {
    opacity: 0.35;
    cursor: default;
  }
  .step .num {
    min-width: 26px;
    text-align: center;
    font-size: 13px;
  }
  .budget {
    width: 86px;
    padding: 6px 10px;
    border-radius: 7px;
    text-align: right;
    font-size: 13px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .budget:focus {
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
</style>
