<script lang="ts">
  import { ipc, on } from './lib/ipc';
  import type { AppSnapshot } from './lib/types';
  import PlanPicker from './dashboard/PlanPicker.svelte';
  import PlanView from './dashboard/PlanView.svelte';
  import SearchPalette from './dashboard/SearchPalette.svelte';
  import SettingsModal from './dashboard/SettingsModal.svelte';
  import ShowView from './dashboard/ShowView.svelte';
  import TopBar from './dashboard/TopBar.svelte';
  import { call, endShow, toast, typing } from './dashboard/util.svelte';

  let snapshot = $state<AppSnapshot | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    ipc.getSnapshot().then((s) => (snapshot = s), (e) => (error = String(e)));
    const unlisten = on('snapshot', (s) => (snapshot = s));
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

  function openSearch(prefill = '') {
    menuOpen = false;
    searchText = prefill;
  }

  /** Ctrl+O: another plan, but never out from under a show of one. */
  function openPicker() {
    menuOpen = false;
    if (snapshot?.plannedShow || snapshot?.showState === 'crash_pickup') call(Promise.reject('End the show to open another plan'));
    else pickerOpen = true;
  }

  function keydown(e: KeyboardEvent) {
    if (!snapshot) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const inField = typing();
    const show = snapshot.mode === 'show';
    const overlay = searchText !== null || settingsOpen || pickerOpen;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;

    const handled = (() => {
      if (k === 'Escape') {
        if (searchText !== null) searchText = null;
        else if (menuOpen) menuOpen = false;
        else if (settingsOpen) settingsOpen = false;
        else if (pickerOpen) pickerOpen = false;
        else if (snapshot.showState === 'detour') call(ipc.returnToPlan());
        else return false;
        return true;
      }
      // Held down, a key is one press, not the two these ask for.
      if (e.repeat && (k === 'F7' || (ctrl && k === '1'))) return true;
      if (k === 'F7') return toggleStage(), true;
      if (ctrl && k === 'k') return openSearch(), true;
      if (ctrl && k === 'b') {
        if (show) call(ipc.setCover(!snapshot.stage.cover));
        return true;
      }
      if (ctrl && k === '1') return toPlan(), true;
      if (ctrl && k === '2') return call(ipc.setMode('show')), true;
      if (ctrl && k === ',') return (settingsOpen = true), (menuOpen = false), true;
      if (ctrl && k === 'o') return openPicker(), true;
      if (inField || overlay) return false;
      if (ctrl && k === 'z') {
        // No redo command exists yet, so Ctrl+Shift+Z does nothing.
        if (!e.shiftKey) call(ipc.undo());
        return true;
      }
      if (ctrl || e.altKey) return false;
      if (k === '/') return openSearch(), true;
      if (!show) return false;
      if (k === ' ' || k === 'PageDown' || k === 'ArrowRight') return call(ipc.next()), true;
      if (k === 'PageUp' || k === 'ArrowLeft') return call(ipc.prev()), true;
      if (/^\p{L}$/u.test(e.key) || e.key === '!') return openSearch(e.key), true;
      return false;
    })();
    if (handled) e.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />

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
  .error {
    margin: 24px;
    color: var(--tally-warn);
  }
  .toasts {
    position: fixed;
    left: 50%;
    bottom: 92px;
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
