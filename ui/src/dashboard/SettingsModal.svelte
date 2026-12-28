<script lang="ts">
  import { untrack } from 'svelte';
  import { ipc } from '../lib/ipc';
  import type { BibleLang, ConfigDto, SearchDefault, ShowQuickSettings, YoutubeMode } from '../lib/types';
  import Icon from './Icon.svelte';
  import { layer } from './keys';
  import Select from './Select.svelte';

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

  const youtubeModes = (['official', 'official-first', 'yt-dlp-first'] as const satisfies readonly YoutubeMode[]).map((m) => ({ value: m, label: m }));
  const langs = (['es', 'en'] as const satisfies readonly BibleLang[]).map((l) => ({ value: l, label: l }));
  const searchDefaults: { value: SearchDefault; label: string }[] = [
    { value: 'queue', label: 'Queue' },
    { value: 'play_now', label: 'Play now' },
  ];
  /** Empty text fields mean "not set": the config stores null, not "". */
  const orNull = (v: string | null) => (v?.trim() ? v.trim() : null);

  /** The last part of a path, and that without its extension. */
  const base = (path: string) => path.replace(/\/+$/, '').split('/').pop() ?? '';
  const stem = (path: string) => base(path).replace(/\.(json|tsv)$/i, '');

  /** Runs a picker; a failure shows like a failed save. */
  async function pick(open: () => Promise<string | null>): Promise<string | null> {
    try {
      return await open();
    } catch (e) {
      error = String(e);
      return null;
    }
  }

  async function browseFolder(f: ConfigDto['folders'][number]) {
    const picked = await pick(() => ipc.pickFolder(f.path));
    if (!picked) return;
    f.path = picked;
    if (!f.label?.trim()) f.label = base(picked);
  }

  async function browseBible(b: ConfigDto['bibles'][number]) {
    const picked = await pick(() => ipc.pickFile('bible', b.path));
    if (!picked) return;
    b.path = picked;
    if (!b.name?.trim()) b.name = stem(picked);
  }

  async function browseColors() {
    const picked = await pick(() => ipc.pickFile('json', draft?.colors));
    if (picked && draft) draft.colors = picked;
  }

  async function addFolder() {
    const picked = await pick(() => ipc.pickFolder());
    if (picked) draft?.folders.push({ path: picked, label: base(picked), bang: null });
  }

  async function addBible() {
    const picked = await pick(() => ipc.pickFile('bible'));
    if (picked) draft?.bibles.push({ lang: 'es', path: picked, name: stem(picked) });
  }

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
<div class="modal popup-surface" role="dialog" aria-label="Settings" use:layer={{ kind: 'dialog', close: onClose }}>
  <header><b>Settings</b><button class="x" aria-label="Close" onclick={onClose}><Icon name="x" /></button></header>
  <div class="body">
    {#if draft}
      <section>
        <h3>Folders</h3>
        {#each draft.folders as f, i (i)}
          <div class="trio">
            <div class="path-field">
              <input bind:value={f.path} placeholder="/path/to/folder" />
              <button class="browse" aria-label="Choose folder" title="Choose folder" onclick={() => browseFolder(f)}><Icon name="folder" size={14} /></button>
            </div>
            <input bind:value={f.label} placeholder="Label" />
            <input class="mono" bind:value={f.bang} placeholder="bang" />
            <button class="x" aria-label="Remove" onclick={() => draft?.folders.splice(i, 1)}><Icon name="x" size={13} /></button>
          </div>
        {/each}
        <button class="add" onclick={addFolder}>
          <Icon name="plus" size={13} />Folder
        </button>
      </section>

      <section>
        <h3>Bibles</h3>
        {#each draft.bibles as b, i (i)}
          <div class="trio">
            <div class="path-field">
              <input bind:value={b.path} placeholder="/path/to/bible" />
              <button class="browse" aria-label="Choose Bible file" title="Choose Bible file" onclick={() => browseBible(b)}><Icon name="doc" size={14} /></button>
            </div>
            <input bind:value={b.name} placeholder="Name" />
            <Select bind:value={b.lang} options={langs} ariaLabel="Language" />
            <button class="x" aria-label="Remove" onclick={() => draft?.bibles.splice(i, 1)}><Icon name="x" size={13} /></button>
          </div>
        {/each}
        <button class="add" onclick={addBible}>
          <Icon name="plus" size={13} />Bible
        </button>
      </section>

      <section>
        <h3>Online</h3>
        <div class="f"><span>YouTube</span>
          <Select bind:value={draft.youtube} options={youtubeModes} ariaLabel="YouTube" />
        </div>
        <label class="f"><span>YouTube API key</span><input type="password" bind:value={draft.youtubeApiKey} /></label>
        <label class="f"><span>Brave API key</span><input type="password" bind:value={draft.braveApiKey} /></label>
      </section>

      <section>
        <h3>Phone remote</h3>
        <label class="f"><span>Port</span><input class="mono" type="number" bind:value={draft.remotePort} placeholder="auto" /></label>
      </section>

      <section>
        <h3>Service hooks</h3>
        <label class="f"><span>On start</span><input class="mono" bind:value={draft.onServiceStart} placeholder="command" /></label>
        <label class="f"><span>On end</span><input class="mono" bind:value={draft.onServiceEnd} placeholder="command" /></label>
      </section>

      <section>
        <h3>Look &amp; search</h3>
        <div class="f"><span>Matugen colors</span>
          <div class="path-field">
            <input class="mono" aria-label="Matugen colors" bind:value={draft.colors} placeholder="~/.cache/matugen/colors.json" />
            <button class="browse" aria-label="Choose colors file" title="Choose colors file" onclick={browseColors}><Icon name="doc" size={14} /></button>
          </div>
        </div>
        <div class="f"><span>Search Enter</span>
          <Select bind:value={searchDefault} options={searchDefaults} ariaLabel="Search Enter" />
        </div>
      </section>
    {/if}
  </div>
  <footer>
    {#if error}<p class="err"><Icon name="warn" size={13} />{error}</p>{/if}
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
  input {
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
  /* A path input with a browse button inside its right edge. */
  .path-field {
    position: relative;
    display: flex;
    min-width: 0;
  }
  .path-field input {
    flex: 1;
    min-width: 0;
    padding-right: 34px;
  }
  .browse {
    position: absolute;
    top: 3px;
    right: 3px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 5px;
    color: var(--outline);
  }
  .browse:hover {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 8%, transparent);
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
    margin: 0 auto 0 0;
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
