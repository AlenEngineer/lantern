<!--
  A step's background music: the track, whether it keeps playing through
  the section, whether it ducks under a step's own sound, and a short list
  of tracks from the library to pick from.
-->
<script lang="ts">
  import { ipc } from '../../lib/ipc';
  import type { ResourceRef, Step } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import { call } from '../util.svelte';
  import Popover from './Popover.svelte';
  import Toggle from './Toggle.svelte';

  let { step }: { step: Step } = $props();

  const TRACKS_SHOWN = 40;

  let open = $state(false);
  let tracks = $state<ResourceRef[] | null>(null);

  /** The sound files of the library's top folders, read once when first opened. */
  async function loadTracks() {
    const tree = await ipc.folderTree();
    const lists = await Promise.all(tree.map((n) => ipc.listFolderFiles(n.path).catch(() => [])));
    const seen = new Set<string>();
    tracks = lists
      .flat()
      .filter((r) => r.kind === 'audio' && !seen.has(r.id) && seen.add(r.id))
      .slice(0, TRACKS_SHOWN);
  }

  $effect(() => {
    if (open && tracks === null) loadTracks().catch(() => (tracks = []));
  });

  const sound = $derived(step.sound);

  function set(resourceId: string, keepPlaying: boolean, duck: boolean) {
    call(ipc.setStepSound(step.id, { resourceId, keepPlaying, duck }));
  }
</script>

<Popover {open} label="Background music" align="right" onclose={() => (open = false)}>
  {#snippet button()}
    <button class="quiet-btn mb" class:has={!!sound} aria-expanded={open} onclick={() => (open = !open)}>
      <Icon name="music" size={13} /><span class="nm">{sound ? sound.resource.title : 'Music'}</span><Icon name="down" size={12} />
    </button>
  {/snippet}
  <div class="cur">
    <span class="k">Now</span>
    <b>{sound ? sound.resource.title : 'None'}</b>
  </div>
  <Toggle
    label="Keep playing through section"
    on={sound?.keepPlaying ?? false}
    disabled={!sound}
    onchange={(v) => sound && set(sound.resource.id, v, sound.duck)}
  />
  <Toggle
    label="Duck under video/audio"
    on={sound?.duck ?? false}
    disabled={!sound}
    onchange={(v) => sound && set(sound.resource.id, sound.keepPlaying, v)}
  />
  {#if sound}
    <div class="action-row rm">
      <button class="quiet-btn" onclick={() => call(ipc.setStepSound(step.id, null))}><Icon name="x" size={13} />Remove music</button>
    </div>
  {/if}
  <div class="k lh">Tracks</div>
  {#if tracks === null}
    <p class="hint">Reading the library…</p>
  {:else if !tracks.length}
    <p class="hint">No sound files in the library. Drag one from Backstage’s Library onto the stage.</p>
  {:else}
    <div class="list">
      {#each tracks as t (t.id)}
        <button
          class="list-row tr"
          class:sel={sound?.resource.id === t.id}
          onclick={() => set(t.id, sound?.keepPlaying ?? true, sound?.duck ?? true)}
        >
          <Icon name="music" size={12} /><span>{t.title}</span>
        </button>
      {/each}
    </div>
  {/if}
</Popover>

<style>
  .mb {
    max-width: 220px;
    padding: 6px 10px;
  }
  .mb.has {
    color: var(--on-surface-variant);
  }
  .nm {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .cur {
    margin-bottom: 6px;
  }
  .cur b {
    display: block;
    margin-top: 3px;
    font-size: 13.5px;
    font-weight: 600;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .k {
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .lh {
    margin: 14px 0 6px;
  }
  .rm {
    margin-top: 6px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--outline);
  }
  .list {
    max-height: 200px;
    overflow-y: auto;
  }
  .tr {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    font-size: 12.5px;
    color: var(--on-surface-variant);
  }
  .tr span {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
