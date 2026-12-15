<!--
  A frame of text set as large as fits inside the safe margin, between the
  look's smallest and largest size, and a Bible passage's quiet reference in
  the lower right. A new frame crossfades over the last one.
-->
<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import { fade } from 'svelte/transition';
  import type { LookDto } from '../lib/types';
  import { textFont } from './scene';

  interface Props {
    text: string;
    reference?: string | null;
    look: LookDto;
    /** Pixels per point: sizes are points on a stage 1080 lines tall, times the text scale. */
    unit: number;
    fadeMs: number;
  }
  let { text, reference = null, look, unit, fadeMs }: Props = $props();

  const REFERENCE_PT = 28;

  const lo = $derived(Math.max(1, Math.min(look.minSize, look.maxSize)) * unit);
  const hi = $derived(Math.max(look.minSize, look.maxSize, 1) * unit);

  /** Binary-searches the largest whole pixel size that fits; never below `lo`, even when it then overflows. */
  function fit(el: HTMLElement, min: number, max: number) {
    const fits = (px: number) => {
      el.style.fontSize = `${px}px`;
      return el.scrollHeight <= el.clientHeight && el.scrollWidth <= el.clientWidth;
    };
    let low = Math.floor(min);
    let high = Math.ceil(max);
    if (fits(high)) return;
    while (high - low > 1) {
      const mid = (low + high) >> 1;
      if (fits(mid)) low = mid;
      else high = mid;
    }
    el.style.fontSize = `${low}px`;
  }

  const fitted =
    (min: number, max: number): Attachment<HTMLElement> =>
    (el) => {
      fit(el, min, max);
      const refit = () => fit(el, min, max);
      const watch = new ResizeObserver(refit);
      watch.observe(el);
      void document.fonts.ready.then(refit);
      return () => watch.disconnect();
    };
</script>

<div class="text" style:color={look.text} style:font-family={textFont(look)}>
  {#key text}
    <p {@attach fitted(lo, hi)} transition:fade={{ duration: fadeMs }}><span>{text}</span></p>
  {/key}
  {#if reference && !look.noReference}
    <small style:font-size="{REFERENCE_PT * unit}px">{reference}</small>
  {/if}
</div>

<style>
  .text {
    position: absolute;
    inset: 0;
    font-weight: 600;
    line-height: 1.18;
    text-shadow: 0 2px 18px rgba(0, 0, 0, 0.85);
  }
  p {
    position: absolute;
    inset: 7% 6%;
    margin: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    overflow: hidden;
  }
  span {
    white-space: pre-line;
    overflow-wrap: normal;
    text-wrap: balance;
  }
  small {
    position: absolute;
    right: 4%;
    bottom: 2.2%;
    font-weight: 500;
    opacity: 0.72;
    letter-spacing: 0.01em;
  }
</style>
