<!--
  Ctrl+O: the saved plans, newest first; picking one opens it in the mode
  the dashboard is in: to edit in Plan, as the show that runs in Show.
-->
<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { PlanListItem } from '../lib/types';
  import Icon from './Icon.svelte';
  import { layer } from './keys.svelte';
  import { call, stepCount } from './util.svelte';

  interface Props {
    current: string | null;
    /** Runs a call that may end a show, and says what it left unkept. */
    tell: (p: Promise<string | null>) => void;
    onClose: () => void;
  }
  let { current, tell, onClose }: Props = $props();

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

  // Enter opens the newest, once they are listed.
  let root = $state<HTMLElement>();
  $effect(() => {
    if (plans && document.activeElement === root) root?.querySelector<HTMLElement>('.plrow')?.focus();
  });

  function open(p: PlanListItem) {
    onClose();
    if (p.id !== current) tell(ipc.openPlan(p.id));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}></div>
<div class="modal popup-surface" role="dialog" aria-label="Open a plan" bind:this={root} use:layer={{ kind: 'dialog', close: onClose }}>
  <header><b>Open a plan</b><span class="kb">Ctrl O</span><button class="x" aria-label="Close" onclick={onClose}><Icon name="x" /></button></header>
  <div class="body">
    {#if plans && plans.length === 0}
      <p class="none">No saved plans yet.</p>
    {/if}
    {#each plans ?? [] as p (p.id)}
      <button class="plrow list-row" class:cur={p.id === current} onclick={() => open(p)}>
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
  .plrow b {
    display: block;
    color: var(--on-surface);
  }
  .plrow.cur b {
    color: var(--primary);
  }
  .plrow small {
    font-size: 12px;
    color: var(--outline);
  }
</style>
