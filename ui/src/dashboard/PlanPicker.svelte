<!--
  Ctrl+O: the saved plans, newest first; picking one opens it in Plan mode.
-->
<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { PlanListItem } from '../lib/types';
  import Icon from './Icon.svelte';
  import { call, stepCount } from './util.svelte';

  let { current, onClose }: { current: string | null; onClose: () => void } = $props();

  let plans = $state<PlanListItem[] | null>(null);
  $effect(() => {
    call(
      ipc.listPlans().then(
        (p) => (plans = [...p].sort((a, b) => b.modifiedMs - a.modifiedMs)),
        (e) => {
          plans = [];
          throw e;
        },
      ),
    );
  });

  function open(p: PlanListItem) {
    onClose();
    if (p.id !== current) call(ipc.openPlan(p.id).then(() => ipc.setMode('plan')));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}></div>
<div class="modal" role="dialog" aria-label="Open a plan">
  <header><b>Open a plan</b><span class="kb">Ctrl O</span><button class="x" aria-label="Close" onclick={onClose}><Icon name="x" /></button></header>
  <div class="body">
    {#if plans && plans.length === 0}
      <p class="none">No saved plans yet.</p>
    {/if}
    {#each plans ?? [] as p, i (p.id)}
      <!-- svelte-ignore a11y_autofocus -->
      <button class="plrow" class:cur={p.id === current} autofocus={i === 0} onclick={() => open(p)}>
        <b>{p.name}</b>
        <small class="num">{[p.startsAt, stepCount(p.stepCount), p.id === current ? 'open' : null].filter(Boolean).join(' · ')}</small>
      </button>
    {/each}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: transparent;
  }
  .modal {
    position: fixed;
    z-index: 41;
    left: 50%;
    top: 18%;
    transform: translateX(-50%);
    width: min(460px, calc(100vw - 48px));
    max-height: 64vh;
    display: flex;
    flex-direction: column;
    border-radius: 14px;
    background: var(--popup-bg);
    backdrop-filter: var(--popup-blur);
    -webkit-backdrop-filter: var(--popup-blur);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--on-surface) 12%, #000),
      0 30px 80px rgba(0, 0, 0, 0.55);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--hair);
  }
  header b {
    font-size: 16px;
  }
  .kb {
    font: 600 11px/1 var(--mono);
    color: var(--outline);
  }
  .x {
    margin-left: auto;
  }
  .body {
    overflow-y: auto;
    padding: 8px 12px 14px;
  }
  .none {
    margin: 12px 6px;
    color: var(--outline);
  }
  .plrow {
    display: block;
    width: 100%;
    margin-top: 6px;
    padding: 11px 12px;
    border-radius: 9px;
    text-align: left;
    background: var(--surface-container-low);
  }
  .plrow:hover,
  .plrow:focus-visible {
    background: var(--surface-container-high);
  }
  .plrow.cur {
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .plrow b {
    display: block;
    color: var(--on-surface);
  }
  .plrow small {
    font-size: 12px;
    color: var(--outline);
  }
</style>
