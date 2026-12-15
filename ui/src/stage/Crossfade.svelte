<!--
  Swaps what it shows without a black frame: a new item mounts unseen over
  the old one, and only once it says it is ready does it fade in, the old
  one held fully visible beneath until the fade ends. A null item fades
  everything below it out instead. The same key keeps the same layer and
  takes the item's updates.
-->
<script lang="ts" generics="T">
  import { untrack, type Snippet } from 'svelte';

  interface Props {
    item: T | null;
    key: unknown;
    fadeMs: number;
    background?: string;
    layer: Snippet<[T, () => void]>;
  }
  let { item, key, fadeMs, background, layer }: Props = $props();

  interface Layer {
    id: number;
    key: unknown;
    item: T | null;
    fade: number;
    ready: boolean;
    shown: boolean;
  }

  /** A layer that never reports ready is shown anyway after this. */
  const SAFETY_MS = 5000;
  let serial = 0;
  let layers = $state.raw<Layer[]>([]);

  $effect(() => {
    const next = { key, item, fade: fadeMs };
    untrack(() => {
      const top = layers.at(-1);
      if (top && top.key === next.key) {
        layers = layers.map((l) => (l === top ? { ...l, item: next.item } : l));
        return;
      }
      const id = ++serial;
      layers = [...layers, { id, ...next, ready: false, shown: false }];
      if (next.item == null) ready(id);
      else setTimeout(() => ready(id), SAFETY_MS);
    });
  });

  function ready(id: number) {
    // Two frames, so the unseen layer is painted at 0 before it fades.
    requestAnimationFrame(() => requestAnimationFrame(() => reveal(id)));
  }

  function reveal(id: number) {
    const at = layers.findIndex((l) => l.id === id);
    if (at < 0 || layers[at].ready) return;
    const self = layers[at];
    if (layers.slice(at + 1).some((l) => l.ready)) {
      layers = layers.filter((l) => l !== self);
      return;
    }
    const empty = self.item == null;
    layers = layers.map((l, i) => {
      if (i === at) return { ...l, ready: true, shown: !empty };
      if (i < at && empty) return { ...l, shown: false, fade: self.fade };
      return l;
    });
    setTimeout(() => {
      const keep = layers.findIndex((l) => l.id === id);
      if (keep > 0) layers = layers.slice(keep);
    }, self.fade);
  }
</script>

{#each layers as l (l.id)}
  <div
    class="layer"
    style:background={l.item == null ? 'transparent' : background}
    style:opacity={l.shown ? 1 : 0}
    style:transition="opacity {l.fade}ms linear"
  >
    {#if l.item != null}
      {@render layer(l.item, () => ready(l.id))}
    {/if}
  </div>
{/each}

<style>
  .layer {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
</style>
