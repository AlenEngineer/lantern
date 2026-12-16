<!--
  Show Mode's overlays, live: the logo, an alert bar or lower third typed
  and put up on the spot, and the corner clock. Its button lights while any
  of them is on air.
-->
<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { BannerPosition, OverlaysDto } from '../lib/types';
  import Icon from './Icon.svelte';
  import OverlayControls from './OverlayControls.svelte';
  import Popover from './plan/Popover.svelte';
  import Segmented from './plan/Segmented.svelte';
  import { call } from './util.svelte';

  let { overlays }: { overlays: OverlaysDto } = $props();

  let open = $state(false);

  const banner = $derived(overlays.banner);
  const active = $derived(
    (overlays.logo.enabled && !!overlays.logo.url) || (banner.enabled && !!banner.title.trim()) || overlays.clock.enabled,
  );

  const POSITIONS: { value: BannerPosition; label: string }[] = [
    { value: 'top', label: 'Top alert' },
    { value: 'bottom_left', label: 'Lower third' },
  ];

  // The alert as typed: taken from what is up each time the popover opens.
  let title = $state('');
  let subtitle = $state('');
  let position = $state<BannerPosition>('top');
  function toggle() {
    open = !open;
    if (!open) return;
    title = banner.title;
    subtitle = banner.subtitle ?? '';
    position = banner.position;
  }

  const set = (next: OverlaysDto) => call(ipc.setOverlays(next));

  const typed = () => ({ title: title.trim(), subtitle: subtitle.trim() || null, position });
  /** Whether the alert on air differs from the one typed. */
  const changed = $derived(
    banner.title !== title.trim() || (banner.subtitle ?? '') !== subtitle.trim() || banner.position !== position,
  );

  function show() {
    if (!title.trim()) return;
    set({ ...overlays, banner: { ...typed(), enabled: true } });
  }
  function hide() {
    set({ ...overlays, banner: { ...banner, enabled: false } });
  }
  function place(v: BannerPosition) {
    position = v;
    // One already up moves at once; one not up waits for Show.
    if (banner.enabled) set({ ...overlays, banner: { ...banner, position: v } });
  }
  const enter = (e: KeyboardEvent) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    show();
  };
</script>

<Popover {open} label="Overlays" width={320} onclose={() => (open = false)}>
  {#snippet button()}
    <button class="trig" class:on={active} aria-expanded={open} onclick={toggle}>
      <Icon name="layers" size={15} />Overlays{#if active}<span class="lit"></span>{/if}
    </button>
  {/snippet}
  <div class="k">Alert / Lower third</div>
  <div class="al">
    <input class="in" placeholder="Title" bind:value={title} onkeydown={enter} />
    <input class="in" placeholder="Subtitle (optional)" bind:value={subtitle} onkeydown={enter} />
    <Segmented ariaLabel="Where the alert sits" value={position} options={POSITIONS} onchange={place} />
    <div class="action-row">
      {#if banner.enabled}
        <button class="quiet-btn" disabled={!title.trim() || !changed} onclick={show}>Update<span class="kb">Enter</span></button>
        <button class="quiet-btn hide" onclick={hide}><Icon name="x" size={12} />Hide</button>
      {:else}
        <button class="quiet-btn go" disabled={!title.trim()} onclick={show}>Show<span class="kb">Enter</span></button>
      {/if}
    </div>
  </div>
  <div class="sep"></div>
  <OverlayControls {overlays} onset={set} />
</Popover>

<style>
  .trig {
    position: relative;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 0 16px;
    border-radius: 10px;
    font-weight: 600;
    font-size: 13.5px;
    white-space: nowrap;
    color: var(--on-surface-variant);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
    transition:
      background-color 0.15s,
      box-shadow 0.15s,
      color 0.15s;
  }
  .trig:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .trig.on {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--primary) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 45%, transparent);
  }
  .lit {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--primary);
    box-shadow: 0 0 6px var(--primary);
  }
  .k {
    margin-bottom: 8px;
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .al {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .in {
    width: 100%;
    padding: 8px 11px;
    border-radius: 8px;
    font-size: 13px;
    background: var(--surface-container);
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .in:focus {
    box-shadow: inset 0 0 0 1.5px var(--primary);
  }
  .go:not([disabled]) {
    color: var(--on-primary-container);
    background: var(--primary-container);
    box-shadow: none;
    font-weight: 600;
  }
  .hide {
    color: var(--on-surface-variant);
  }
  .quiet-btn[disabled] {
    opacity: 0.4;
    cursor: default;
  }
  .kb {
    font: 500 10.5px/1 var(--mono);
    opacity: 0.7;
  }
  .sep {
    height: 1px;
    margin: 14px 0;
    background: var(--hair);
  }
</style>
