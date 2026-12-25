<!--
  One row of Bible translations under a `!b` search: the shown one lit,
  and All. Nothing when there is only one translation.
-->
<script lang="ts">
  import type { translationFilter } from './util.svelte';

  let { filter }: { filter: ReturnType<typeof translationFilter> } = $props();
</script>

{#if filter.list.length}
  <div class="tr" role="radiogroup" aria-label="Translation">
    {#each filter.list as g (g.sourceId)}
      <button role="radio" aria-checked={filter.active === g.sourceId} class:on={filter.active === g.sourceId} title={g.name} onclick={() => filter.pick(g.sourceId)}>{g.name}</button>
    {/each}
    <button role="radio" aria-checked={filter.active === null} class:on={filter.active === null} onclick={() => filter.pick(null)}>All</button>
  </div>
{/if}

<style>
  .tr {
    display: flex;
    gap: 4px;
    padding: 4px 12px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  button {
    flex: none;
    max-width: 160px;
    height: 22px;
    padding: 0 9px;
    border-radius: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    font-weight: 600;
    color: var(--outline);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  button:hover {
    color: var(--on-surface-variant);
  }
  button.on {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--primary) 18%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 40%, transparent);
  }
</style>
