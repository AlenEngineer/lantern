<!--
  A frame of text set as large as fits inside the safe margin, between the
  look's smallest and largest size (a split slide, smaller if it must), and a
  Bible passage's quiet reference in the lower right. A new frame crossfades
  over the last one. Laid out centred, as a title over its subtitle, on a
  lower-third card, or set left beside an accent bar: in all but the first, a
  titled frame's first line is its title and the rest sits under it, smaller.
  One that isn't titled is all set as the rest is.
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
    /** Its first line is set as a title, in a layout that has one: as `Scene::titled` in `scene.rs` decides. */
    titled?: boolean;
    /** The text is a slide `crates/showman/src/fit.rs` split to fit at about the smallest size of the look it
     * went on in, on a stage this many points wide: where that estimate falls short, or the stage is another shape, or
     * the look has changed since, it is set smaller. */
    split?: number;
  }
  let { text, reference = null, look, unit, fadeMs, layout = 'centered', titled = true, split }: Props = $props();

  const REFERENCE_PT = 28;
  /** A lower third is a caption: it never grows past this share of the look's largest size. */
  const LOWER_THIRD_MAX = 0.6;

  // A fit depends on these, the box (the observer below), and the words and style (`#key` mounts a new slide). Each is a
  // value of its own, so a prop that comes again with the same value, as with every snapshot, fits nothing again.
  const font = $derived(textFont(look));
  const scale = $derived(unit);
  const across = $derived(split);
  const biggest = $derived(Math.max(look.minSize, look.maxSize, 1) * (layout === 'lower_third' ? LOWER_THIRD_MAX : 1));
  const smallest = $derived(Math.max(1, Math.min(look.minSize, look.maxSize, biggest)));
  const title = $derived(titled ? text.split('\n', 1)[0] : '');
  const rest = $derived(text.slice(title.length).trim());

  /** Sets the largest whole pixel size from `min` to `max` that fits, or `min` where none does, and says if it fits.
   * The height is the words' own box's: what overflows at the top, `scrollHeight` leaves out. */
  function largest(el: HTMLElement, min: number, max: number): boolean {
    const words = el.firstElementChild as HTMLElement;
    const fits = (px: number) => {
      el.style.fontSize = `${px}px`;
      return words.offsetHeight <= el.clientHeight && el.scrollWidth <= el.clientWidth;
    };
    let low = Math.floor(min);
    let high = Math.ceil(max);
    if (fits(high)) return true;
    if (!fits(low)) return false;
    while (high - low > 1) {
      const mid = (low + high) >> 1;
      if (fits(mid)) low = mid;
      else high = mid;
    }
    el.style.fontSize = `${low}px`;
    return true;
  }

  /** A slide goes under the size it was split for when it must, its words whole down to there and then, as `fit.rs`
   * counts them, one too long for the box broken. Never under half of it: the room couldn't read that. */
  function fit(el: HTMLElement) {
    const hi = biggest * scale;
    const area = el.parentElement;
    if (!area) return; // Gone before its font came.
    if (!across) return void largest(el, smallest * scale, hi);
    const target = smallest * Math.min(scale, area.clientHeight / 1080, area.clientWidth / across);
    el.style.overflowWrap = 'normal';
    if (largest(el, target, hi)) return;
    el.style.overflowWrap = 'anywhere';
    largest(el, Math.max(1, target / 2), hi);
  }

  const fitted: Attachment<HTMLElement> = (el) => {
    void font;
    fit(el);
    let size = `${el.clientWidth} ${el.clientHeight}`;
    const watch = new ResizeObserver(() => {
      const now = `${el.clientWidth} ${el.clientHeight}`;
      if (now === size) return;
      size = now;
      fit(el);
    });
    watch.observe(el);
    if (document.fonts.status === 'loading') void document.fonts.ready.then(() => fit(el));
    return () => watch.disconnect();
  };
</script>

<div class="text {layout}" style:color={look.text} style:font-family={font}>
  {#key `${layout}\n${titled}\n${text}`}
    <p {@attach fitted} transition:fade={{ duration: fadeMs }}>
      {#if layout === 'centered'}
        <span>{text}</span>
      {:else}
        <span class="box">
          {#if titled}<b>{title}</b>{/if}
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
  /* The card is as wide as its words; into its padding a little, so the widest line still has room. */
  .lower_third .box > * {
    width: calc(100% + 0.2em);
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
