<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { AppSnapshot, CoverScope, RemoteRole, ShowQuickSettings } from '../lib/types';
  import Icon from './Icon.svelte';
  import Select from './Select.svelte';
  import { layer } from './keys';
  import { call } from './util.svelte';

  interface Props {
    snapshot: AppSnapshot;
    /** What a first press armed, for a second one to do. */
    armed: string | null;
    menuOpen: boolean;
    onSearch: () => void;
    onSettings: () => void;
    onPlan: () => void;
    onStage: () => void;
    onEnd: () => void;
  }
  let { snapshot, armed, menuOpen = $bindable(), onSearch, onSettings, onPlan, onStage, onEnd }: Props = $props();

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
    // The label is against the plan's end: `+2:00`, `-2:00` or `on time`.
    const label = t.paceLabel ?? (t.pace === 'over' ? 'over time' : 'tight');
    if (label.startsWith('+')) return { cls: 'warn', text: `${label} behind` };
    if (label.startsWith('-')) return { cls: 'warn', text: `${label.slice(1)} ahead` };
    return { cls: 'warn', text: label };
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

  /** The phone whose Remove was pressed once, for 3 s. */
  let removing = $state<string | null>(null);
  let removingTimer: ReturnType<typeof setTimeout> | undefined;
  function pressRemove(id: string) {
    clearTimeout(removingTimer);
    if (removing === id) {
      removing = null;
      call(ipc.removeRemoteDevice(id));
      return;
    }
    removing = id;
    removingTimer = setTimeout(() => (removing = null), 3000);
  }

  const setRole = (id: string, role: RemoteRole) => call(ipc.setRemoteDeviceRole(id, role));
  /** Where a clicker may be kept: '' is anywhere. A section the open plan
   * doesn't have stays picked, and says so. */
  function placesFor(section: string | null) {
    const here = (snapshot.plan?.sections ?? []).flatMap((s) => (s.lock ? [{ value: s.lock, label: s.title }] : []));
    return [
      { value: '', label: 'Any section' },
      ...(section && !here.some((o) => o.value === section) ? [{ value: section, label: "Another plan's section" }] : []),
      ...here,
    ];
  }

  function pressEnd() {
    if (armed === 'end') menuOpen = false;
    onEnd();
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
      <button class:on={snapshot.mode === 'plan'} class:arm={armed === 'plan'} onclick={onPlan}>Plan</button>
      <button class:on={snapshot.mode === 'show'} onclick={() => call(ipc.setMode('show'))}>Show</button>
    </div>
    {#if snapshot.plan?.name}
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
        <div class="pop popup-surface" role="menu" use:layer={{ kind: 'popup', close: () => (menuOpen = false) }}>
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
          <button class="mi" class:arm={armed === 'stage'} onclick={onStage}>
            <Icon name="monitor" size={15} />{armed === 'stage' ? 'Click again to close' : snapshot.stageWindowOpen ? 'Close Stage' : 'Open Stage'}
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
              <div class="pair">
                Scan to pair a phone. Each code pairs one.
                <b class="mono">{snapshot.remoteStatus.url}</b>
                <button class="act" onclick={() => call(ipc.renewRemoteCode())}>New code</button>
              </div>
            </div>
            {#each snapshot.remoteStatus.devices as d (d.id)}
              <div class="mi static">
                <Icon name="phone" size={15} /><span class="dev" title={d.name}>{d.name}</span>
                <button class="act r" aria-label="Remove {d.name}" onclick={() => pressRemove(d.id)}>
                  {removing === d.id ? 'Click again to remove' : 'Remove'}
                </button>
              </div>
              <div class="mi static">
                <div class="fseg w" role="group" aria-label="What {d.name} may do">
                  <button class:on={d.role.kind === 'owner'} aria-pressed={d.role.kind === 'owner'} onclick={() => setRole(d.id, { kind: 'owner' })}>Owner</button>
                  <button
                    class:on={d.role.kind === 'clicker'}
                    aria-pressed={d.role.kind === 'clicker'}
                    onclick={() => d.role.kind === 'owner' && setRole(d.id, { kind: 'clicker', section: null })}>Clicker</button>
                </div>
                {#if d.role.kind === 'clicker'}
                  {@const section = d.role.section}
                  <div class="place">
                    <Select
                      ariaLabel="Section {d.name} is kept to"
                      options={placesFor(section)}
                      bind:value={() => section ?? '', (v) => setRole(d.id, { kind: 'clicker', section: v || null })}
                    />
                  </div>
                {/if}
              </div>
            {/each}
          {:else if snapshot.remoteStatus.error}
            <div class="mi static err"><Icon name="warn" size={13} />{snapshot.remoteStatus.error}</div>
          {/if}
          <div class="sep"></div>
          <button class="mi" onclick={onSettings}>
            <Icon name="gear" size={15} />Settings<span class="r kb">Ctrl ,</span>
          </button>
          {#if snapshot.inShow}
            <button class="mi end" class:arm={armed === 'end'} onclick={pressEnd}>
              <Icon name="x" size={15} />{armed === 'end' ? 'Click again to end' : 'End the show'}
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
    color: var(--on-tally-live);
    background: var(--tally-live);
    box-shadow: 0 0 12px color-mix(in srgb, var(--tally-live) 55%, transparent);
  }
  .chipst.warn {
    color: var(--on-tally-warn);
    background: var(--tally-warn);
  }
  .chipst.blk {
    color: var(--on-hatch);
    background: var(--hatch-bright);
    text-shadow: var(--hatch-shadow);
    box-shadow: inset 0 0 0 1px var(--outline);
  }
  .chipst.open {
    outline: 1.5px solid color-mix(in srgb, var(--on-surface) 55%, transparent);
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
    max-height: calc(100vh - 64px);
    overflow-y: auto;
    padding: 6px;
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
  .seg button.arm,
  .mi.arm,
  button.mi.arm:hover {
    color: var(--on-tally-live);
    background: color-mix(in srgb, var(--tally-live) 70%, var(--tally-blackout));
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
    background: var(--on-surface);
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
    background: var(--qr-ground);
  }
  .code :global(svg) {
    width: 100%;
    height: 100%;
  }
  .pair {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
    color: var(--on-surface-variant);
  }
  .pair b {
    color: var(--on-surface);
    word-break: break-all;
  }
  .dev {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .place {
    flex: 1;
    min-width: 0;
  }
  .act {
    flex: none;
    height: 26px;
    padding: 0 10px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--on-surface);
    box-shadow: inset 0 0 0 1px var(--outline);
  }
  .act:hover {
    background: color-mix(in srgb, var(--on-surface) 10%, transparent);
  }
</style>
