<!-- A picture, or a document's or deck's rendered page; a new one fades in only once loaded. -->
<script lang="ts">
  import Crossfade from './Crossfade.svelte';
  import { asset } from './scene';

  interface Props {
    src: string;
    fadeMs: number;
    background: string;
    onready: () => void;
  }
  let { src, fadeMs, background, onready }: Props = $props();
</script>

<Crossfade item={src} key={src} {fadeMs} {background}>
  {#snippet layer(s: string, ready: () => void)}
    <img
      src={asset(s)}
      alt=""
      onload={() => (ready(), onready())}
      onerror={() => (ready(), onready())}
    />
  {/snippet}
</Crossfade>

<style>
  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
</style>
