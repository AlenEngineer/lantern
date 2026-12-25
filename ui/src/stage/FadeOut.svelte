<!--
  Fades what it holds out over `over` while that is set, and back in when
  the fade is called off. Once something else is on it stays as it was, so
  what has faded out never shows again under what comes on.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** It is what the stage shows, not what that is replacing. */
    on: boolean;
    over: number | null;
    fadeMs: number;
    children: Snippet;
  }
  let { on, over, fadeMs, children }: Props = $props();

  let out = $state<number | null>(null);
  $effect(() => {
    if (on) out = over;
  });
</script>

<div style:opacity={out === null ? 1 : 0} style:transition="opacity {out ?? fadeMs}ms linear">
  {@render children()}
</div>

<style>
  div {
    position: absolute;
    inset: 0;
  }
</style>
