<!--
  A frosted popover over its button: opens above it, closes on a click
  outside or Escape.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    open: boolean;
    label: string;
    /** Which edge of the button it lines up with. */
    align?: 'left' | 'right';
    width?: number;
    onclose: () => void;
    button: Snippet;
    children: Snippet;
  }
  let { open, label, align = 'left', width = 300, onclose, button, children }: Props = $props();

  let root = $state<HTMLElement>();

  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (!root?.contains(e.target as Node)) onclose();
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open) return;
    e.stopPropagation();
    e.preventDefault();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="anchor" bind:this={root} onkeydown={keydown}>
  {@render button()}
  {#if open}
    <div class="pop popup-surface {align}" role="dialog" aria-label={label} style:width="{width}px">
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .anchor {
    position: relative;
    display: inline-flex;
  }
  .pop {
    position: absolute;
    bottom: calc(100% + 8px);
    z-index: 40;
    max-height: min(460px, 70vh);
    overflow-y: auto;
    padding: 12px;
  }
  .pop.left {
    left: 0;
  }
  .pop.right {
    right: 0;
  }
</style>
