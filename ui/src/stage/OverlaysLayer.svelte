<!--
  What sits over the program: a logo and a clock in their corners, and an
  alert bar at the top or a lower third. Placed in shares of the stage and
  sized in its height (container units), so the fullscreen stage and a
  dashboard monitor's scaled 1920×1080 stage draw it alike. Drawn after the
  scene and before the Cover, which hides it with everything else.
-->
<script lang="ts">
  import { fade } from 'svelte/transition';
  import type { OverlaysDto } from '../lib/types';

  let { overlays }: { overlays: OverlaysDto } = $props();

  const FADE = { duration: 200 };

  const logo = $derived(overlays.logo.enabled && overlays.logo.url ? overlays.logo : null);
  const banner = $derived(overlays.banner.enabled && overlays.banner.title.trim() ? overlays.banner : null);
  const clock = $derived(overlays.clock.enabled ? overlays.clock : null);

  const hhmm = (d: Date) =>
    `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  let now = $state(hhmm(new Date()));
  $effect(() => {
    if (!clock) return;
    now = hhmm(new Date());
    const tick = setInterval(() => (now = hhmm(new Date())), 1000);
    return () => clearInterval(tick);
  });
</script>

<div class="overlays">
  {#if logo}
    <img class="corner {logo.corner}" src={logo.url} alt="" style:opacity={logo.opacity / 100} transition:fade={FADE} />
  {/if}
  {#if banner}
    {#key banner.position}
      <div class="banner {banner.position}" transition:fade={FADE}>
        <b>{banner.title}</b>
        {#if banner.subtitle?.trim()}<span>{banner.subtitle}</span>{/if}
      </div>
    {/key}
  {/if}
  {#if clock}
    <span class="corner clock {clock.corner}" transition:fade={FADE}>{now}</span>
  {/if}
</div>

<style>
  .overlays {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    container-type: size;
    font-family: var(--ui, system-ui, sans-serif);
  }

  .corner {
    position: absolute;
  }
  .corner.top_left {
    top: 4.5%;
    left: 4.5%;
  }
  .corner.top_right {
    top: 4.5%;
    right: 4.5%;
  }
  .corner.bottom_left {
    bottom: 4.5%;
    left: 4.5%;
  }
  .corner.bottom_right {
    bottom: 4.5%;
    right: 4.5%;
  }
  img {
    max-width: 11%;
    max-height: 11%;
    object-fit: contain;
  }

  .clock {
    padding: 0.32em 0.7em;
    border-radius: 999px;
    font-size: 2.6cqh;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
    line-height: 1;
    color: rgba(255, 255, 255, 0.92);
    background: rgba(12, 12, 14, 0.5);
    -webkit-backdrop-filter: blur(14px);
    backdrop-filter: blur(14px);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  }

  .banner {
    position: absolute;
    display: flex;
    flex-direction: column;
    gap: 0.2em;
    color: #fff;
    background: rgba(12, 12, 14, 0.66);
    -webkit-backdrop-filter: blur(18px);
    backdrop-filter: blur(18px);
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.08),
      0 0.4cqh 2.4cqh rgba(0, 0, 0, 0.35);
    line-height: 1.2;
  }
  .banner b {
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .banner span {
    font-size: 0.68em;
    font-weight: 500;
    opacity: 0.72;
    overflow-wrap: anywhere;
  }
  .banner.top {
    top: 4.2%;
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    max-width: 78%;
    align-items: center;
    text-align: center;
    padding: 0.5em 1.1em 0.56em;
    border-radius: 0.4em;
    font-size: 3.4cqh;
  }
  .banner.bottom_left {
    left: 4.6%;
    bottom: 7.8%;
    width: max-content;
    max-width: 68%;
    padding: 0.5em 0.9em 0.56em 1em;
    border-radius: 0.22em;
    font-size: 4cqh;
    border-left: 0.16em solid color-mix(in srgb, #fff 70%, transparent);
  }
</style>
