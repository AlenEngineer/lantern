<script lang="ts">
  import { ipc, on } from './lib/ipc';
  import type { AppSnapshot, ResourceRef } from './lib/types';
  import PlanPicker from './dashboard/PlanPicker.svelte';
  import PlanView from './dashboard/PlanView.svelte';
  import SearchPalette from './dashboard/SearchPalette.svelte';
  import SettingsModal from './dashboard/SettingsModal.svelte';
  import ShowView from './dashboard/ShowView.svelte';
  import TopBar from './dashboard/TopBar.svelte';
  import { call, toast, typing } from './dashboard/util.svelte';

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
    return () => {
      void unlisten.then((stop) => stop());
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

  // What went on stage without a plan this session, for "Keep as a plan".
  let session = $state<ResourceRef[]>([]);
  let lastProgram = -1;
  $effect(() => {
    const p = snapshot?.stage.program;
    if (!p || p.id === lastProgram) return;
    lastProgram = p.id;
    if (p.stepId === null) session.push(p.resource);
  });

  let searchText = $state<string | null>(null);
  let settingsOpen = $state(false);
  let menuOpen = $state(false);
  let pickerOpen = $state(false);

  function openSearch(prefill = '') {
    menuOpen = false;
    searchText = prefill;
  }

  /** Ctrl+O: another plan, but never out from under a show on air. */
  function openPicker() {
    menuOpen = false;
    const live = ['on_air', 'detour', 'covered', 'crash_pickup'].includes(snapshot?.showState ?? '');
    if (live) call(Promise.reject('End the show to open another plan'));
    else pickerOpen = true;
  }

  /**
   * PgDn/→ and PgUp/←: the next or previous frame, then the next or previous step.
   * Covered, they only lift the cover, onto the same slide.
   */
  function stepBy(dir: 1 | -1) {
    if (!snapshot) return;
    if (snapshot.stage.covered) return call(ipc.setCover(false));
    const p = snapshot.stage.program;
    if (p?.media.type === 'frames') {
      const to = p.media.frame + dir;
      const count = p.media.count ?? p.frames.length;
      if (to >= 0 && to < count) return call(ipc.goFrame(to));
    }
    if (dir === 1) return call(ipc.take());
    const steps = snapshot.plan?.steps ?? [];
    const now = steps.findIndex((s) => s.place === 'current');
    const prev = now > 0 ? steps[now - 1] : null;
    // Cueing a step already cued lets go of it, so only cue it if it isn't.
    if (prev) call((snapshot.stage.preview?.stepId === prev.id ? Promise.resolve() : ipc.cueStep(prev.id)).then(() => ipc.take()));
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
      if (k === 'F7') return call(ipc.setStageWindow(!snapshot.stageWindowOpen)), true;
      if (ctrl && k === 'k') return openSearch(), true;
      if (ctrl && k === 'b') return call(ipc.setCover(!snapshot.stage.cover)), true;
      if (ctrl && k === '1') return call(ipc.setMode('plan')), true;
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
      if (k === ' ') return call(ipc.take()), true;
      if (k === 'PageDown' || k === 'ArrowRight') return stepBy(1), true;
      if (k === 'PageUp' || k === 'ArrowLeft') return stepBy(-1), true;
      if (/^\p{L}$/u.test(e.key) || e.key === '!') return openSearch(e.key), true;
      return false;
    })();
    if (handled) e.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />

{#if snapshot}
  <div class="app">
    <TopBar {snapshot} bind:menuOpen onSearch={() => openSearch()} onSettings={() => (settingsOpen = true)} />
    {#if snapshot.mode === 'show'}
      <ShowView {snapshot} {session} />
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
    <PlanPicker current={snapshot.plan?.id ?? null} onClose={() => (pickerOpen = false)} />
  {/if}
  {#if settingsOpen}
    <SettingsModal settings={snapshot.showQuickSettings} onClose={() => (settingsOpen = false)} />
  {/if}
{:else if error}
  <p class="error">{error}</p>
{/if}
{#if toast.text}<div class="toast">{toast.text}</div>{/if}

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
  .toast {
    position: fixed;
    left: 50%;
    bottom: 92px;
    z-index: 50;
    transform: translateX(-50%);
    padding: 9px 14px;
    border-radius: 9px;
    font-size: 13px;
    background: var(--surface-container-highest);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.5);
    pointer-events: none;
  }
</style>
