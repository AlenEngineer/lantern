<!-- A picture, or a document's or deck's rendered page; a new one fades in only once loaded. -->
<script lang="ts">
  import Crossfade from './Crossfade.svelte';

  interface Props {
    src: string;
    fadeMs: number;
    background: string;
    /** It is up, or, when `loaded` is false, can't be. */
    onready: (loaded: boolean) => void;
  }
  let { src, fadeMs, background, onready }: Props = $props();
</script>

<Crossfade item={src} key={src} {fadeMs} {background}>
  {#snippet layer(s: string, ready: () => void)}
    <img
      src={s}
      alt=""
      onload={() => (ready(), onready(true))}
      onerror={() => (ready(), onready(false))}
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
