<script lang="ts">
  import type { ResourceRef } from '../lib/types';
  import Icon from './Icon.svelte';
  import { resourceIcon } from './util.svelte';

  interface Props {
    resource?: Pick<ResourceRef, 'id' | 'kind' | 'thumb'> | null;
    /** The glyph when there is no resource: a note, a live input. */
    icon?: string;
    size?: 'sm' | 'md';
  }
  let { resource = null, icon = 'note', size = 'md' }: Props = $props();

  let broken = $state<string | null>(null);
  const src = $derived(resource?.thumb && resource.thumb !== broken ? resource.thumb : null);
</script>

<span class="th {size}">
  {#if src}
    <img {src} alt="" loading="lazy" draggable="false" onerror={() => (broken = src)} />
  {:else}
    <Icon name={resource ? resourceIcon(resource) : icon} size={size === 'sm' ? 12 : 14} />
  {/if}
</span>

<style>
  .th {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: 4px;
    background: var(--surface-container-highest);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
    color: var(--on-surface-variant);
  }
  .th.sm {
    border-radius: 3px;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
