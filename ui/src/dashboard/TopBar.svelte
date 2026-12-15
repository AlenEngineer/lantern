<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { AppSnapshot, CoverScope, ShowQuickSettings } from '../lib/types';
  import Icon from './Icon.svelte';
  import { call } from './util.svelte';

  interface Props {
    snapshot: AppSnapshot;
    menuOpen: boolean;
    onSearch: () => void;
    onSettings: () => void;
  }
  let { snapshot, menuOpen = $bindable(), onSearch, onSettings }: Props = $props();

  const status = $derived.by(() => {
    switch (snapshot.showState) {
      case 'on_air':
        return { t: 'live', word: 'ON AIR' };
      case 'detour':
        return { t: 'warn', word: 'DETOUR' };
      case 'covered':
        return { t: 'blk', word: 'COVERED' };
      default:
        return { t: 'idle', word: 'IDLE' };
    }
  });
  const running = $derived(['on_air', 'detour', 'covered'].includes(snapshot.showState));
  const edge = $derived(snapshot.mode === 'show' ? status.t : 'plan');

  let now = $state(new Date());
  $effect(() => {
    const id = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(id);
  });
  const clock = $derived(now.toLocaleTimeString([], { hour12: false }));

  const pace = $derived.by(() => {
    const t = snapshot.timing;
    if (!running || !t?.pace) return null;
    if (t.pace === 'on_track') return { cls: 'ok', text: 'on track' };
    return { cls: 'warn', text: `${t.paceLabel ?? ''} behind`.trim() };
  });

  const qs = $derived(snapshot.showQuickSettings);
  function setQs(patch: Partial<ShowQuickSettings>) {
    call(ipc.setQuickSettings({ ...qs, ...patch }));
  }
  const scale = (d: number) => Math.round(Math.min(2, Math.max(0.5, qs.textScale + d)) * 10) / 10;

  async function toggleRemote() {
    const cfg = await ipc.getConfig();
    await ipc.saveConfig({ ...cfg, remote: !cfg.remote });
  }

  let endArmed = $state(false);
  let endTimer: ReturnType<typeof setTimeout> | undefined;
  function endShow() {
    if (!endArmed) {
      endArmed = true;
      clearTimeout(endTimer);
      endTimer = setTimeout(() => (endArmed = false), 3000);
      return;
    }
    endArmed = false;
    menuOpen = false;
    call(ipc.endShow());
  }

  const scopes: [CoverScope, string][] = [
    ['both', 'Visual + Audio'],
    ['visual', 'Visual'],
    ['audio', 'Audio'],
  ];
  const fades = [0, 200, 500, 1000];
  const fadeLabel = (ms: number) => (ms === 0 ? 'Cut' : `${ms / 1000}s`);
</script>

<header class="top" data-t={edge}>
  <div class="tl">
    <div class="seg">
      <button class:on={snapshot.mode === 'plan'} onclick={() => call(ipc.setMode('plan'))}>Plan</button>
      <button class:on={snapshot.mode === 'show'} onclick={() => call(ipc.setMode('show'))}>Show</button>
    </div>
    {#if snapshot.plan}
      <span class="pname">{snapshot.plan.name}</span>
    {:else}
      <span class="pname unsaved">Unsaved show</span>
    {/if}
  </div>

  <div class="clock">
    <span class="now num">{clock}</span>
    {#if pace}<span class="pace {pace.cls}">{pace.text}</span>{/if}
  </div>

  <div class="tr">
    <button class="tbtn pill" onclick={onSearch}>
      <Icon name="search" size={14} />Search<span class="kb">Ctrl K</span>
    </button>
    <div class="anchor">
      <button
        class="chipst trig {status.t}"
        class:open={menuOpen}
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        onclick={() => (menuOpen = !menuOpen)}
      >
        {#if status.t === 'live'}<i></i>{/if}{status.word}{#if running && snapshot.stage.muted}<Icon name="mute" size={12} />{/if}<span class="car">▾</span>
      </button>
      {#if menuOpen}
        <div class="pop" role="menu">
          <div class="mi static">
            Cover
            <div class="r fseg w">
              {#each scopes as [v, l] (v)}
                <button class:on={qs.coverScope === v} onclick={() => setQs({ coverScope: v })}>{l}</button>
              {/each}
            </div>
          </div>
          <div class="mi static">
            Backdrop
            <div class="r fseg w">
              <button class:on={qs.backdrop === 'black'} onclick={() => setQs({ backdrop: 'black' })}>Black</button>
              <button class:on={qs.backdrop === 'image'} onclick={() => setQs({ backdrop: 'image' })}>Image</button>
            </div>
          </div>
          <div class="mi static">
            Fade
            <div class="r fseg">
              {#each fades as ms (ms)}
                <button class:on={qs.fadeMs === ms} onclick={() => setQs({ fadeMs: ms })}>{fadeLabel(ms)}</button>
              {/each}
            </div>
          </div>
          <div class="mi static">
            Text size
            <div class="r fseg">
              <button onclick={() => setQs({ textScale: scale(-0.1) })} aria-label="Smaller">−</button>
              <button class:on={qs.textScale === 1} onclick={() => setQs({ textScale: 1 })}>{Math.round(qs.textScale * 100)}%</button>
              <button onclick={() => setQs({ textScale: scale(0.1) })} aria-label="Larger">+</button>
            </div>
          </div>
          <button class="mi" onclick={() => setQs({ muted: !qs.muted })}>
            <Icon name="mute" size={15} />Stage mute
            <span class="r"><span class="sw" class:on={qs.muted}></span></span>
          </button>
          <div class="sep"></div>
          <button class="mi" onclick={() => call(ipc.setStageWindow(!snapshot.stageWindowOpen))}>
            <Icon name="monitor" size={15} />{snapshot.stageWindowOpen ? 'Close Stage' : 'Open Stage'}
            <span class="r"><span class="ok" class:off={!snapshot.stageWindowOpen}></span><span class="kb">F7</span></span>
          </button>
          <button class="mi" onclick={() => call(toggleRemote())}>
            <Icon name="phone" size={15} />Phone remote
            <span class="r">
              {#if snapshot.remoteStatus.state === 'failed'}<Icon name="warn" size={13} />{/if}
              <span class="sw" class:on={snapshot.remoteStatus.state === 'on' || snapshot.remoteStatus.state === 'starting'}></span>
            </span>
          </button>
          {#if snapshot.remoteStatus.state === 'on' && snapshot.remoteStatus.url}
            <div class="qr">
              {#if snapshot.qrSvg}<div class="code">{@html snapshot.qrSvg}</div>{/if}
              <b class="mono">{snapshot.remoteStatus.url}</b>
            </div>
          {:else if snapshot.remoteStatus.error}
            <div class="mi static err"><Icon name="warn" size={13} />{snapshot.remoteStatus.error}</div>
          {/if}
          <div class="sep"></div>
          <button class="mi" onclick={() => ((menuOpen = false), onSettings())}>
            <Icon name="gear" size={15} />Settings<span class="r kb">Ctrl ,</span>
          </button>
          {#if running || snapshot.showState === 'crash_pickup'}
            <button class="mi end" class:arm={endArmed} onclick={endShow}>
              <Icon name="x" size={15} />{endArmed ? 'Click again to end' : 'End the show'}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</header>

<style>
  .top {
    position: relative;
    z-index: 20;
    height: 44px;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    padding: 0 10px 3px 14px;
    background: var(--surface-container-lowest);
  }
  .top::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: var(--tally-clear);
    transition:
      background 0.3s,
      box-shadow 0.3s;
  }
  .top[data-t='live']::after {
    background: var(--tally-live);
    box-shadow: 0 0 14px 1px color-mix(in srgb, var(--tally-live) 60%, transparent);
  }
  .top[data-t='warn']::after {
    background: var(--tally-warn);
    box-shadow: 0 0 14px 1px color-mix(in srgb, var(--tally-warn) 55%, transparent);
  }
  .top[data-t='blk']::after {
    background: var(--hatch-bright);
  }
  .top[data-t='plan']::after {
    background: var(--outline-variant);
  }
  .tl,
  .tr {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }
  .tr {
    justify-content: flex-end;
    gap: 6px;
  }
  .seg {
    display: flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--surface-container);
  }
  .seg button {
    font-weight: 600;
    font-size: 12.5px;
    padding: 5px 12px;
    border-radius: 6px;
    color: var(--on-surface-variant);
  }
  .seg button.on {
    background: var(--surface-container-highest);
    color: var(--on-surface);
  }
  .pname {
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pname.unsaved {
    font-weight: 500;
    font-style: italic;
    color: var(--on-surface-variant);
  }
  .clock {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .now {
    font-weight: 600;
    font-size: 17px;
  }
  .pace {
    height: 23px;
    display: flex;
    align-items: center;
    padding: 0 9px;
    border-radius: 12px;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .pace.ok {
    color: color-mix(in srgb, var(--tally-cued) 80%, var(--on-surface));
    background: color-mix(in srgb, var(--tally-cued) 10%, transparent);
  }
  .pace.warn {
    color: color-mix(in srgb, var(--tally-warn) 85%, var(--on-surface));
    background: color-mix(in srgb, var(--tally-warn) 11%, transparent);
  }
  .tbtn {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    padding: 0 10px 0 9px;
    min-width: 150px;
    border-radius: 7px;
    font-size: 13px;
    font-weight: 500;
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .tbtn:hover {
    background: color-mix(in srgb, var(--on-surface) 10%, transparent);
    color: var(--on-surface);
  }
  .kb {
    margin-left: auto;
    font: 500 11px/1 var(--mono);
    color: var(--outline);
  }
  .anchor {
    position: relative;
    display: flex;
  }
  .chipst {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 9px 0 10px;
    margin-left: 4px;
    border-radius: 7px;
    white-space: nowrap;
    font: 800 11px/1 var(--ui);
    letter-spacing: 0.1em;
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 12%, transparent);
  }
  .chipst i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .chipst.live {
    color: #fff;
    background: var(--tally-live);
    box-shadow: 0 0 12px color-mix(in srgb, var(--tally-live) 55%, transparent);
  }
  .chipst.warn {
    color: #2a1a00;
    background: var(--tally-warn);
  }
  .chipst.blk {
    color: #fff;
    background: var(--hatch-bright);
    text-shadow: 0 0 3px #000;
    box-shadow: inset 0 0 0 1px #8a847c;
  }
  .chipst.open {
    outline: 1.5px solid color-mix(in srgb, #fff 55%, transparent);
    outline-offset: 2px;
  }
  .car {
    font-size: 9px;
    opacity: 0.85;
  }
  .pop {
    position: absolute;
    top: 40px;
    right: -4px;
    z-index: 30;
    width: 372px;
    padding: 6px;
    border-radius: 12px;
    background: var(--popup-bg);
    backdrop-filter: var(--popup-blur);
    -webkit-backdrop-filter: var(--popup-blur);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--on-surface) 12%, #000),
      0 24px 60px rgba(0, 0, 0, 0.55);
    animation: drop 0.14s ease both;
  }
  @keyframes drop {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }
  .mi {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 38px;
    padding: 0 10px;
    border-radius: 7px;
    font-size: 13px;
    color: var(--on-surface);
  }
  button.mi:hover {
    background: color-mix(in srgb, var(--on-surface) 7%, transparent);
  }
  .mi .r {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .mi.err {
    color: var(--tally-warn);
    font-size: 12px;
  }
  .mi.end {
    color: var(--on-surface-variant);
  }
  .mi.end.arm {
    color: #fff;
    background: color-mix(in srgb, var(--tally-live) 70%, #000);
  }
  .sep {
    height: 1px;
    margin: 5px 4px;
    background: var(--hair);
  }
  .fseg {
    display: flex;
    padding: 2px;
    border-radius: 7px;
    background: var(--surface-container-lowest);
  }
  .fseg button {
    font: 500 11.5px/1 var(--mono);
    padding: 5px 8px;
    border-radius: 5px;
    color: var(--outline);
    white-space: nowrap;
  }
  .fseg.w button {
    font-family: var(--ui);
    font-weight: 600;
  }
  .fseg button:hover {
    color: var(--on-surface);
  }
  .fseg button.on {
    background: var(--surface-container-highest);
    color: var(--on-surface);
  }
  .sw {
    position: relative;
    width: 30px;
    height: 18px;
    border-radius: 9px;
    background: var(--surface-container-highest);
    transition: background 0.2s;
  }
  .sw::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--outline);
    transition: transform 0.2s;
  }
  .sw.on {
    background: color-mix(in srgb, var(--tally-cued) 55%, var(--surface-container-highest));
  }
  .sw.on::after {
    transform: translateX(12px);
    background: #fff;
  }
  .ok {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--tally-cued);
  }
  .ok.off {
    background: var(--outline);
  }
  .qr {
    display: flex;
    gap: 12px;
    align-items: center;
    margin: 2px 6px 6px;
    padding: 10px;
    border-radius: 8px;
    background: var(--surface-container-lowest);
  }
  .code {
    width: 84px;
    height: 84px;
    flex: none;
    padding: 5px;
    border-radius: 4px;
    background: #f4efe8;
  }
  .code :global(svg) {
    width: 100%;
    height: 100%;
  }
  .qr b {
    font-size: 12px;
    word-break: break-all;
  }
</style>
