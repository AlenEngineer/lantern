<script lang="ts">
  import { untrack } from 'svelte';
  import { ipc } from '../lib/ipc';
  import type { ConfigDto, SearchDefault, ShowQuickSettings, YoutubeMode } from '../lib/types';
  import Icon from './Icon.svelte';

  interface Props {
    settings: ShowQuickSettings;
    onClose: () => void;
  }
  let { settings, onClose }: Props = $props();

  let draft = $state<ConfigDto | null>(null);
  let searchDefault = $state<SearchDefault>(untrack(() => settings.searchDefault));
  let error = $state<string | null>(null);
  let saving = $state(false);

  $effect(() => {
    ipc.getConfig().then((c) => (draft = c), (e) => (error = String(e)));
  });

  const youtubeModes: YoutubeMode[] = ['official', 'official-first', 'yt-dlp-first'];
  /** Empty text fields mean "not set": the config stores null, not "". */
  const orNull = (v: string | null) => (v?.trim() ? v.trim() : null);

  async function save() {
    if (!draft) return;
    saving = true;
    error = null;
    try {
      await ipc.saveConfig({
        ...draft,
        braveApiKey: orNull(draft.braveApiKey),
        youtubeApiKey: orNull(draft.youtubeApiKey),
        colors: orNull(draft.colors),
        onServiceStart: orNull(draft.onServiceStart),
        onServiceEnd: orNull(draft.onServiceEnd),
        folders: draft.folders.filter((f) => f.path.trim()),
        bibles: draft.bibles.filter((b) => b.path.trim()),
      });
      if (searchDefault !== settings.searchDefault)
        await ipc.setQuickSettings({ ...settings, searchDefault });
      onClose();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}></div>
<div class="modal" role="dialog" aria-label="Settings">
  <header><b>Settings</b><button class="x" aria-label="Close" onclick={onClose}><Icon name="x" /></button></header>
  <div class="body">
    {#if error}<p class="err"><Icon name="warn" size={13} />{error}</p>{/if}
    {#if draft}
      <section>
        <h3>Folders</h3>
        {#each draft.folders as f, i (i)}
          <div class="trio">
            <input bind:value={f.path} placeholder="/path/to/folder" />
            <input bind:value={f.label} placeholder="Label" />
            <input class="mono" bind:value={f.bang} placeholder="bang" />
            <button class="x" aria-label="Remove" onclick={() => draft?.folders.splice(i, 1)}><Icon name="x" size={13} /></button>
          </div>
        {/each}
        <button class="add" onclick={() => draft?.folders.push({ path: '', label: null, bang: null })}>
          <Icon name="plus" size={13} />Folder
        </button>
      </section>

      <section>
        <h3>Bibles</h3>
        {#each draft.bibles as b, i (i)}
          <div class="trio">
            <input bind:value={b.path} placeholder="/path/to/bible" />
            <input bind:value={b.name} placeholder="Name" />
            <select bind:value={b.lang}><option value="es">es</option><option value="en">en</option></select>
            <button class="x" aria-label="Remove" onclick={() => draft?.bibles.splice(i, 1)}><Icon name="x" size={13} /></button>
          </div>
        {/each}
        <button class="add" onclick={() => draft?.bibles.push({ lang: 'es', path: '', name: null })}>
          <Icon name="plus" size={13} />Bible
        </button>
      </section>

      <section>
        <h3>Online</h3>
        <label class="f"><span>YouTube</span>
          <select bind:value={draft.youtube}>
            {#each youtubeModes as m (m)}<option value={m}>{m}</option>{/each}
          </select>
        </label>
        <label class="f"><span>YouTube API key</span><input type="password" bind:value={draft.youtubeApiKey} /></label>
        <label class="f"><span>Brave API key</span><input type="password" bind:value={draft.braveApiKey} /></label>
      </section>

      <section>
        <h3>Phone remote</h3>
        <label class="f"><span>On</span><input type="checkbox" bind:checked={draft.remote} /></label>
        <label class="f"><span>Port</span><input class="mono" type="number" bind:value={draft.remotePort} placeholder="auto" /></label>
      </section>

      <section>
        <h3>Service hooks</h3>
        <label class="f"><span>On start</span><input class="mono" bind:value={draft.onServiceStart} placeholder="command" /></label>
        <label class="f"><span>On end</span><input class="mono" bind:value={draft.onServiceEnd} placeholder="command" /></label>
      </section>

      <section>
        <h3>Look &amp; search</h3>
        <label class="f"><span>Matugen colors</span><input class="mono" bind:value={draft.colors} placeholder="~/.cache/matugen/colors.json" /></label>
        <label class="f"><span>Search Enter</span>
          <select bind:value={searchDefault}><option value="queue">Queue</option><option value="play_now">Play now</option></select>
        </label>
      </section>
    {/if}
  </div>
  <footer>
    <button class="btn" onclick={onClose}>Cancel</button>
    <button class="btn primary" disabled={!draft || saving} onclick={save}>Save</button>
  </footer>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: transparent;
  }
  .modal {
    position: fixed;
    z-index: 41;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(620px, calc(100vw - 48px));
    max-height: calc(100vh - 80px);
    display: flex;
    flex-direction: column;
    border-radius: 14px;
    background: var(--popup-bg);
    backdrop-filter: var(--popup-blur);
    -webkit-backdrop-filter: var(--popup-blur);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--on-surface) 12%, #000),
      0 30px 80px rgba(0, 0, 0, 0.55);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 18px;
  }
  header {
    border-bottom: 1px solid var(--hair);
  }
  header b {
    font-size: 16px;
  }
  header .x {
    margin-left: auto;
  }
  footer {
    justify-content: flex-end;
    border-top: 1px solid var(--hair);
  }
  .body {
    overflow-y: auto;
    padding: 4px 18px 16px;
  }
  h3 {
    margin: 18px 0 8px;
    font: 700 11px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--on-surface-variant);
  }
  input:not([type='checkbox']),
  select {
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    font: inherit;
    font-size: 13px;
    color: var(--on-surface);
    background: var(--surface-container-lowest);
    border: 0;
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .trio {
    display: grid;
    grid-template-columns: 1fr 120px 80px 28px;
    gap: 6px;
    margin-bottom: 6px;
  }
  .f {
    display: grid;
    grid-template-columns: 140px 1fr;
    gap: 10px;
    align-items: center;
    min-height: 38px;
    font-size: 13px;
    color: var(--on-surface-variant);
  }
  .f input[type='checkbox'] {
    justify-self: start;
    accent-color: var(--tally-cued);
  }
  .x {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 6px;
    color: var(--outline);
  }
  .x:hover {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 8%, transparent);
  }
  .add {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: 7px;
    font-size: 12.5px;
    color: var(--outline);
  }
  .add:hover {
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--tally-warn);
    font-size: 13px;
  }
  .btn {
    height: 34px;
    padding: 0 16px;
    border-radius: 8px;
    font-weight: 600;
    font-size: 13px;
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .btn.primary {
    color: var(--on-primary);
    background: var(--primary);
    box-shadow: none;
  }
  .btn[disabled] {
    opacity: 0.4;
    pointer-events: none;
  }
</style>
