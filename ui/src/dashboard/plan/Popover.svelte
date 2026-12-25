<!--
  A frosted popover by its button: below it when there is room, else above,
  always inside the window (never under the top bar); closes on a click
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

  /** The top bar's height and a gap: nothing opens over it. */
  const TOP = 52;
  const EDGE = 12;
  const GAP = 8;
  const ROOM = 240;

  /** Fixed to the window, so a scrolling or clipping panel never cuts it. */
  let pos = $state({ left: 0, top: 0, maxHeight: 460 });

  let pop = $state<HTMLElement>();

  function place() {
    const r = root?.getBoundingClientRect();
    if (!r) return;
    const above = r.top - GAP - TOP;
    const below = window.innerHeight - r.bottom - GAP - EDGE;
    const down = below >= ROOM || below > above;
    const maxHeight = Math.min(460, Math.max(140, down ? below : above));
    const w = Math.min(width, window.innerWidth - 2 * EDGE);
    const left = Math.max(EDGE, Math.min(align === 'right' ? r.right - w : r.left, window.innerWidth - EDGE - w));
    // Upward, it sits on its button at the height it is drawn, not its tallest.
    const height = pop ? Math.min(pop.scrollHeight, maxHeight) : maxHeight;
    const top = down ? r.bottom + GAP : Math.max(TOP, r.top - GAP - height);
    pos = { left, top, maxHeight };
  }

  $effect(() => {
    const p = pop;
    if (!open || !p) return;
    place();
    const grew = new ResizeObserver(place);
    grew.observe(p);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      grew.disconnect();
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  });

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
    <div
      class="pop popup-surface"
      role="dialog"
      aria-label={label}
      bind:this={pop}
      style:width="{width}px"
      style:max-width="calc(100vw - {2 * EDGE}px)"
      style:left="{pos.left}px"
      style:top="{pos.top}px"
      style:max-height="{pos.maxHeight}px"
    >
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
    position: fixed;
    z-index: 40;
    overflow-y: auto;
    padding: 12px;
  }
</style>
