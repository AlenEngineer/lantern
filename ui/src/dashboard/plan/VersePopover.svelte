<!--
  Looks up a Bible passage (`!b <query>`) from a text step. A pick goes in
  right after the step as a passage of its own, so it is set with its
  reference: the search names passages but doesn't carry their words.
-->
<script lang="ts">
  import { ipc } from '../../lib/ipc';
  import type { Step } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import { call, searchFeed } from '../util.svelte';
  import Popover from './Popover.svelte';

  interface Props {
    step: Step;
    /** The step's place in the plan: the passage goes after it. */
    stepIndex: number;
  }
  let { step, stepIndex }: Props = $props();

  let open = $state(false);
  let query = $state('');
  let input = $state<HTMLInputElement>();
  const search = searchFeed();
  const hits = $derived(query.trim() ? (search.feed.response?.results ?? []) : []);
  const busy = $derived(!!search.feed.response?.busy);

  $effect(() => search.stop);
  $effect(() => {
    const q = query.trim();
    if (!open || !q) return;
    const id = setTimeout(() => search.run(`!b ${q}`, false), 150);
    return () => clearTimeout(id);
  });
  $effect(() => {
    if (open) input?.focus();
  });

  function pick(resourceId: string) {
    call(ipc.planAddStep(resourceId, stepIndex + 1));
    open = false;
    query = '';
  }
</script>

<Popover {open} label="Insert a verse" width={340} onclose={() => (open = false)}>
  {#snippet button()}
    <button class="quiet-btn vb" aria-expanded={open} onclick={() => (open = !open)}>
      <Icon name="book" size={13} />Insert verse
    </button>
  {/snippet}
  <label class="find">
    <Icon name="search" size={13} />
    <input
      bind:this={input}
      bind:value={query}
      placeholder="Juan 3:16, Salmo 23…"
      spellcheck="false"
      onkeydown={(e) => e.key === 'Enter' && hits[0] && pick(hits[0].resource.id)}
    />
  </label>
  {#if hits.length}
    <div class="list">
      {#each hits as h (h.resource.id + h.sourceId)}
        <button class="list-row hit" onclick={() => pick(h.resource.id)}>
          <b>{h.resource.title}</b><small>{h.warning ?? h.resource.facts}</small>
        </button>
      {/each}
    </div>
  {:else}
    <p class="hint">
      {query.trim() ? (busy ? 'Looking…' : 'No passage found.') : `Goes in after “${step.title}”, as its own step.`}
    </p>
  {/if}
</Popover>

<style>
  .vb {
    padding: 6px 10px;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--outline);
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .find input {
    flex: 1;
    color: var(--on-surface);
    font-size: 13px;
  }
  .list {
    margin-top: 8px;
    max-height: 260px;
    overflow-y: auto;
  }
  .hit {
    padding: 7px 10px;
  }
  .hit b {
    display: block;
    font-size: 13px;
    font-weight: 600;
  }
  .hit small {
    font-size: 11.5px;
    color: var(--outline);
  }
  .hint {
    margin: 10px 2px 2px;
    font-size: 12px;
    color: var(--outline);
  }
</style>
