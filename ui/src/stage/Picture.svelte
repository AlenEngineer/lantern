<!--
  A picture, or a document's or deck's rendered page; a new one fades in only
  once loaded. One that can't be loaded is never drawn, not even as a broken
  picture: whoever draws this takes it off. Null fades out what is up.
  WebKit says `load` for a file that was cut short, then draws nothing: only
  decoding it tells, and a whole picture doesn't wait for that.
-->
<script lang="ts">
  import Crossfade from './Crossfade.svelte';

  interface Props {
    src: string | null;
    fadeMs: number;
    background: string;
    /** `src` is up, or, when `loaded` is false, can't be, which may be said after it was. */
    onready: (loaded: boolean, src: string) => void;
  }
  let { src, fadeMs, background, onready }: Props = $props();
</script>

<Crossfade item={src} key={src} {fadeMs} {background}>
  {#snippet layer(s: string, ready: () => void)}
    <img
      src={s}
      alt=""
      onload={(e) => {
        const img = e.currentTarget as HTMLImageElement;
        img.setAttribute('data-loaded', '');
        ready();
        onready(true, s);
        img.decode().catch(() => onready(false, s));
      }}
      onerror={() => onready(false, s)}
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
  img:not([data-loaded]) {
    visibility: hidden;
  }
</style>
