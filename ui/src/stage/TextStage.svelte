<!--
  A frame of text set as large as fits inside the safe margin, between the
  look's smallest and largest size (a split slide, smaller if it must), and a
  Bible passage's quiet reference in the lower right. A new frame crossfades
  over the last one. Laid out centred, as a title over its subtitle, on a
  lower-third card, or set left beside an accent bar: in all but the first, a
  frame's first line is its title and the rest sits under it, smaller.
-->
<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import { fade } from 'svelte/transition';
  import type { LookDto, TextLayout } from '../lib/types';
  import { textFont } from './scene';

  interface Props {
    text: string;
    reference?: string | null;
    look: LookDto;
    /** Pixels per point: sizes are points on a stage 1080 lines tall, times the text scale. */
    unit: number;
    fadeMs: number;
    layout?: TextLayout;
    /** The text is a slide `crates/showman/src/fit.rs` split to fit at about the look's smallest size:
     * where that estimate falls short, or the stage is another shape, it is set smaller rather than cut. */
    split?: boolean;
  }
  let { text, reference = null, look, unit, fadeMs, layout = 'centered', split = false }: Props = $props();

  const REFERENCE_PT = 28;
  /** A lower third is a caption: it never grows past this share of the look's largest size. */
  const LOWER_THIRD_MAX = 0.6;

  const lo = $derived(split ? 1 : Math.max(1, Math.min(look.minSize, look.maxSize)) * unit);
  const hi = $derived(
    Math.max(look.minSize, look.maxSize, 1) * unit * (layout === 'lower_third' ? LOWER_THIRD_MAX : 1),
  );
  const title = $derived(text.split('\n', 1)[0]);
  const rest = $derived(text.slice(title.length).trim());

  /** Binary-searches the largest whole pixel size that fits; never below `lo`, even when it then overflows.
   * The height is the words' own box's: what overflows at the top, `scrollHeight` leaves out. */
  function fit(el: HTMLElement, min: number, max: number) {
    const words = el.firstElementChild as HTMLElement;
    const fits = (px: number) => {
      el.style.fontSize = `${px}px`;
      return words.offsetHeight <= el.clientHeight && el.scrollWidth <= el.clientWidth;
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

<div class="text {layout}" style:color={look.text} style:font-family={textFont(look)}>
  {#key `${layout}\n${text}`}
    <p {@attach fitted(Math.min(lo, hi), hi)} transition:fade={{ duration: fadeMs }}>
      {#if layout === 'centered'}
        <span>{text}</span>
      {:else}
        <span class="box">
          <b>{title}</b>
          {#if rest}<span class="sub">{rest}</span>{/if}
        </span>
      {/if}
    </p>
  {/key}
  {#if reference && !look.noReference}
    <small style:font-size="{REFERENCE_PT * unit}px">{reference}</small>
  {/if}
</div>

<!-- `crates/showman/src/fit.rs` splits slides to fit the boxes below: change the two together. -->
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
  span,
  b {
    white-space: pre-line;
    overflow-wrap: normal;
    text-wrap: balance;
  }
  /* Wrapped at the edges of the slide. In a box shrunk to its words the widest line has no room to spare, and wraps. */
  p > span {
    width: 100%;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.32em;
  }
  .box b {
    display: block;
    font-weight: 700;
  }
  .sub {
    font-size: 0.62em;
    font-weight: 500;
    opacity: 0.8;
  }

  /* Lower third: a frosted dark card in the lower left, sized to its words. */
  .lower_third p {
    inset: auto auto 7.8% 4.6%;
    width: 72%;
    height: 34%;
    align-items: flex-end;
    justify-content: flex-start;
    text-align: left;
  }
  .lower_third .box {
    width: auto;
    gap: 0.22em;
    padding: 0.5em 0.8em 0.56em;
    border-radius: 0.22em;
    background: rgba(12, 12, 14, 0.62);
    -webkit-backdrop-filter: blur(18px);
    backdrop-filter: blur(18px);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
    text-shadow: none;
  }
  /* The card is as wide as its words; past its edge a little, so the widest line still has room. */
  .lower_third .box > * {
    width: 101%;
  }
  .lower_third .sub {
    font-size: 0.7em;
    opacity: 0.72;
  }

  /* Split: an editorial left column beside a thin accent bar. */
  .split p {
    inset: 7% auto 7% 7.3%;
    width: 72%;
    justify-content: flex-start;
    text-align: left;
  }
  .split .box {
    padding-left: 0.55em;
    border-left: 0.06em solid color-mix(in srgb, currentColor 55%, transparent);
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
