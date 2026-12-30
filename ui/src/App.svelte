<script lang="ts">
  import { ipc, newest, on } from './lib/ipc';
  import type { AppSnapshot } from './lib/types';
  import Icon from './dashboard/Icon.svelte';
  import PlanPicker from './dashboard/PlanPicker.svelte';
  import PlanView from './dashboard/PlanView.svelte';
  import SearchPalette from './dashboard/SearchPalette.svelte';
  import SettingsModal from './dashboard/SettingsModal.svelte';
  import ShowView from './dashboard/ShowView.svelte';
  import TopBar from './dashboard/TopBar.svelte';
  import { listenForKeys } from './dashboard/keys';
  import { call, endShow, toast } from './dashboard/util.svelte';

  let snapshot = $state<AppSnapshot | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const show = newest<AppSnapshot>((s) => (snapshot = s));
    ipc.getSnapshot().then(show, (e) => (error = String(e)));
    const unlisten = on('snapshot', show);
    // The program's timeline moving on comes alone, between snapshots.
    const unlistenTick = on('media-tick', (t) => {
      const p = snapshot?.stage.program;
      if (p?.id !== t.sceneId || p.media.type !== 'timed') return;
      p.media.positionMs = t.positionMs;
      if (t.durationMs !== null) p.media.durationMs = t.durationMs;
    });
    const unlistenNotice = on('notice', (text) => say(text, Math.max(3000, text.length * 60)));
    return () => {
      void unlisten.then((stop) => stop());
      void unlistenNotice.then((stop) => stop());
      void unlistenTick.then((stop) => stop());
    };
  });

  // The desktop's Matugen roles override theme.css's neutrals. The tally
  // colours are pinned: a wallpaper never changes what ON AIR looks like.
  const PINNED = new Set(['--tally-live', '--tally-cued', '--tally-warn', '--tally-blackout']);
  $effect(() => {
    const colors = snapshot?.matugenColors;
    if (!colors) return;
    const root = document.documentElement.style;
    const names: string[] = [];
    for (const [role, value] of Object.entries(colors)) {
      const name = `--${role.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
      if (PINNED.has(name)) continue;
      root.setProperty(name, value);
      names.push(name);
    }
    return () => names.forEach((n) => root.removeProperty(n));
  });

  // ── What the app says for a moment, beside a failed call's toast ──
  let notice = $state<string | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string | null, ms = 0) {
    clearTimeout(noticeTimer);
    notice = text;
    if (text) noticeTimer = setTimeout(() => (notice = null), ms);
  }
  /** Runs a call that may end a show, and says what it left unkept. */
  function tell(p: Promise<string | null>) {
    call(p.then((left) => left && say(left, 12_000)));
  }

  // ── Two presses: what ends the show or takes the stage off its screen ──
  type Guarded = 'end' | 'plan' | 'stage';
  const AGAIN: Record<Guarded, string> = {
    end: 'Press again to end the show',
    plan: 'Press again to end the show and plan',
    stage: 'Press again to close the stage',
  };
  let armed = $state<Guarded | null>(null);
  let armedTimer: ReturnType<typeof setTimeout> | undefined;
  /** Does `act` when pressed again within 3 s; the first press says so. */
  function twice(what: Guarded, act: () => void) {
    clearTimeout(armedTimer);
    if (armed === what) {
      armed = null;
      say(null);
      act();
      return;
    }
    armed = what;
    armedTimer = setTimeout(() => (armed = null), 3000);
    say(AGAIN[what], 3000);
  }
  const end = () => twice('end', endShow);
  function toPlan() {
    const go = () => tell(ipc.setMode('plan'));
    if (snapshot?.inShow) twice('plan', go);
    else go();
  }
  function toggleStage() {
    if (snapshot?.stageWindowOpen) twice('stage', () => call(ipc.setStageWindow(false)));
    else call(ipc.setStageWindow(true));
  }

  let searchText = $state<string | null>(null);
  let settingsOpen = $state(false);
  let menuOpen = $state(false);
  let pickerOpen = $state(false);
  let recoveryRead = $state(false);

  const openSearch = (prefill = '') => (searchText = prefill);

  /** Ctrl+O: another plan, but never out from under a show of one. */
  function openPicker() {
    if (snapshot?.plannedShow || snapshot?.showState === 'crash_pickup') call(Promise.reject('End the show to open another plan'));
    else pickerOpen = true;
  }

  $effect(() =>
    listenForKeys(() => snapshot && { show: snapshot.mode === 'show', detour: snapshot.showState === 'detour' }, {
      returnToPlan: () => call(ipc.returnToPlan()),
      stageWindow: toggleStage,
      cover: () => call(ipc.setCover(!snapshot?.stage.cover)),
      plan: toPlan,
      show: () => call(ipc.setMode('show')),
      search: () => openSearch(),
      searchWith: openSearch,
      settings: () => (settingsOpen = true),
      openPlan: openPicker,
      undo: () => call(ipc.undo()),
      next: () => call(ipc.next()),
      prev: () => call(ipc.prev()),
    }),
  );
</script>

{#if snapshot}
  <div class="app">
    <TopBar
      {snapshot}
      {armed}
      bind:menuOpen
      onSearch={() => openSearch()}
      onSettings={() => (settingsOpen = true)}
      onPlan={toPlan}
      onStage={toggleStage}
      onEnd={end}
    />
    {#if snapshot.recoveryNotices.length && !recoveryRead}
      <div class="recovery" role="alert">
        <span class="ic"><Icon name="warn" size={15} /></span>
        <div class="why">
          <b>Trouble picking up a show</b>
          {#each snapshot.recoveryNotices as why}<p>{why}</p>{/each}
        </div>
        <button class="x" aria-label="Dismiss" onclick={() => (recoveryRead = true)}><Icon name="x" /></button>
      </div>
    {/if}
    {#if snapshot.mode === 'show'}
      <ShowView {snapshot} {armed} {tell} onEnd={end} />
    {:else}
      <PlanView {snapshot} />
    {/if}
  </div>
  {#if menuOpen}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="dismiss" onclick={() => (menuOpen = false)}></div>
  {/if}
  {#if searchText !== null}
    <SearchPalette initial={searchText} settings={snapshot.showQuickSettings} onClose={() => (searchText = null)} />
  {/if}
  {#if pickerOpen}
    <PlanPicker current={snapshot.plan?.id ?? null} {tell} onClose={() => (pickerOpen = false)} />
  {/if}
  {#if settingsOpen}
    <SettingsModal settings={snapshot.showQuickSettings} onClose={() => (settingsOpen = false)} />
  {/if}
{:else if error}
  <p class="error">{error}</p>
{/if}
<div class="toasts">
  {#if notice}<div class="toast">{notice}</div>{/if}
  {#if toast.text}<div class="toast">{toast.text}</div>{/if}
</div>

<style>
  .app {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--surface-dim);
    overflow: hidden;
  }
  .dismiss {
    position: fixed;
    inset: 0;
    z-index: 19;
  }
  .recovery {
    flex: none;
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 8px 16px;
    padding: 8px 12px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--tally-warn) 7%, var(--surface-container-low));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tally-warn) 30%, transparent);
  }
  .recovery .ic {
    padding: 4px 0;
    color: var(--tally-warn);
  }
  /* Three lines or so, then it scrolls: the show's controls keep their room. */
  .recovery .why {
    flex: 1;
    min-width: 0;
    max-height: 72px;
    overflow-y: auto;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  .recovery p {
    margin: 0;
    color: var(--on-surface-variant);
  }
  .recovery .x {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    color: var(--on-surface-variant);
  }
  .recovery .x:hover {
    background: color-mix(in srgb, var(--on-surface) 10%, transparent);
  }
  .error {
    margin: 24px;
    color: var(--tally-warn);
  }
  .toasts {
    position: fixed;
    left: 50%;
    /* Just above Show's controls, however many lines they take; Plan has none,
       and keeps the place they have on one line. */
    bottom: calc(var(--ctl-h, 85px) + 7px);
    z-index: 50;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    pointer-events: none;
  }
  .toast {
    padding: 9px 14px;
    border-radius: 9px;
    font-size: 13px;
    background: var(--surface-container-highest);
    box-shadow: 0 12px 30px var(--shadow);
  }
</style>
