<script lang="ts">
  import { untrack } from 'svelte';
  import { ipc } from '../lib/ipc';
  import type { SearchDefault, SearchHit, ShowQuickSettings } from '../lib/types';
  import Icon from './Icon.svelte';
  import Thumb from './Thumb.svelte';
  import { bangGlyph, call, searchFeed } from './util.svelte';

  interface Props {
    initial: string;
    settings: ShowQuickSettings;
    onClose: () => void;
  }
  let { initial, settings, onClose }: Props = $props();

  const fallbackBangs = ['b', 'f', 'yt', 'gi', 't', 'x'];

  let text = $state(untrack(() => initial));
  /** The bang the search is scoped to, without its `!`; `text` is then
   * the query alone. */
  let chip = $state<string | null>(null);
  let sel = $state(0);
  let input: HTMLInputElement;
  const search = searchFeed();
  const response = $derived(search.feed.response);

  $effect(() => {
    input.focus();
    const end = untrack(() => text.length);
    input.setSelectionRange(end, end);
    return search.stop;
  });

  const query = $derived(chip ? `!${chip} ${text}` : text);
  $effect(() => {
    const q = query;
    const id = setTimeout(() => search.run(q, false), 120);
    return () => clearTimeout(id);
  });
  $effect(() => {
    void response;
    sel = 0;
  });

  const hits = $derived(response?.results ?? []);
  const groupName = $derived(new Map(response?.groups.map((g) => [g.sourceId, g.name]) ?? []));
  const bangs = $derived(
    response?.bangs.length ? response.bangs.map((b) => b.bang) : fallbackBangs,
  );
  $effect(() => {
    void bangs;
    untrack(() => promote(false));
  });
  const unknownBang = $derived(
    response?.parsedScope.type === 'unknown' ? response.parsedScope.bang : null,
  );
  const onRequest = $derived(response?.bangs.find((b) => b.bang === chip)?.onRequest ?? false);
  const chipName = $derived(response?.bangs.find((b) => b.bang === chip)?.name ?? '');

  /**
   * Turns a typed `!bang` into the chip: at once when no other bang
   * starts with it, else once a space (or Tab, when `confirm`) ends it,
   * so `!g` still lets `!gi` be typed.
   */
  function promote(confirm: boolean): boolean {
    const m = chip ? null : /^!(\S+)(\s[\s\S]*)?$/.exec(text);
    if (!m) return false;
    const bang = m[1].toLowerCase();
    if (!bangs.includes(bang)) return false;
    const ended = m[2] !== undefined || confirm;
    if (!ended && bangs.some((b) => b !== bang && b.startsWith(bang))) return false;
    chip = bang;
    text = (m[2] ?? '').trimStart();
    return true;
  }

  function setBang(bang: string) {
    if (!chip) text = text.replace(/^!\S*\s*/, '');
    chip = bang === chip ? null : bang;
    input.focus();
  }

  function setDefault(d: SearchDefault) {
    call(ipc.setQuickSettings({ ...settings, searchDefault: d }));
  }

  function act(hit: SearchHit, alternate: boolean) {
    const queue = (settings.searchDefault === 'queue') !== alternate;
    call(queue ? ipc.queueAdd(hit.resource.id) : ipc.playNow(hit.resource.id));
    onClose();
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Tab' && promote(true)) {
      e.preventDefault();
    } else if (e.key === 'Backspace' && chip && input.selectionEnd === 0) {
      e.preventDefault();
      chip = null;
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      sel = Math.min(sel + 1, hits.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      sel = Math.max(sel - 1, 0);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const hit = hits[sel];
      if (hit) act(hit, e.shiftKey);
      else if (onRequest) search.run(query, true);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}></div>
<div class="pal" role="dialog" aria-label="Search">
  <div class="field">
    <Icon name="search" size={18} />
    {#if chip}
      {@const g = bangGlyph(chip)}
      <span class="active" title={chipName}><Icon name={g.icon} size={14} />{g.label}</span>
    {/if}
    <input
      bind:this={input}
      bind:value={text}
      oninput={() => promote(false)}
      onkeydown={keydown}
      placeholder="Search everything, or start with a !bang"
      spellcheck="false"
    />
    <div class="etog">
      <span class="el">Enter</span>
      <button class="q" class:on={settings.searchDefault === 'queue'} onclick={() => setDefault('queue')}>Queue</button>
      <button class="p" class:on={settings.searchDefault === 'play_now'} onclick={() => setDefault('play_now')}>Play now</button>
    </div>
  </div>
  <div class="bangs">
    {#each bangs as b (b)}
      <button class="chip" class:on={chip === b} onclick={() => setBang(b)}>
        <Icon name={bangGlyph(b).icon} size={12} /><i>!{b}</i>
      </button>
    {/each}
  </div>
  <div class="res">
    {#each hits as h, i (h.resource.id + h.sourceId)}
      <button
        class="hit"
        class:pick={i === sel}
        onmouseenter={() => (sel = i)}
        onclick={(e) => act(h, e.shiftKey)}
      >
        <span class="tb"><Thumb resource={h.resource} /></span>
        <span class="tt">
          <b>{h.resource.title}</b>
          {#if h.warning}
            <small class="warn"><Icon name="warn" size={11} />{h.warning}</small>
          {:else}
            <small>{h.resource.facts}</small>
          {/if}
        </span>
        <span class="x">{groupName.get(h.sourceId) ?? ''}</span>
      </button>
    {:else}
      {#if unknownBang}
        <div class="nores mono">!{unknownBang} ?</div>
      {:else if onRequest && text.trim()}
        <div class="nores"><span class="kb">↵</span></div>
      {:else if response && !response.busy && text.trim()}
        <div class="nores">0</div>
      {/if}
    {/each}
    {#if response?.busy}<div class="busy"></div>{/if}
    {#each response?.groups.filter((g) => g.error) ?? [] as g (g.sourceId)}
      <div class="nores warn"><Icon name="warn" size={12} />{g.name} · {g.error}</div>
    {/each}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 44px 0 0 0;
    z-index: 25;
    background: transparent;
  }
  .pal {
    position: fixed;
    z-index: 30;
    left: 50%;
    top: 74px;
    width: min(640px, calc(100vw - 48px));
    transform: translateX(-50%);
    padding-bottom: 6px;
    border-radius: 16px;
    background: var(--popup-bg);
    backdrop-filter: var(--popup-blur);
    -webkit-backdrop-filter: var(--popup-blur);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--on-surface) 12%, #000),
      0 30px 80px rgba(0, 0, 0, 0.55);
    animation: drop 0.16s ease both;
  }
  @keyframes drop {
    from {
      opacity: 0;
      transform: translate(-50%, -6px);
    }
  }
  .field {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 58px;
    padding: 0 10px 0 18px;
    border-bottom: 1px solid var(--hair);
    color: var(--on-surface-variant);
  }
  .active {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 11px 0 9px;
    border-radius: 14px;
    font-size: 13px;
    font-weight: 600;
    color: var(--on-surface);
    background: color-mix(in srgb, var(--primary) 22%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 40%, transparent);
  }
  .active :global(svg) {
    color: var(--primary);
  }
  .field input {
    flex: 1;
    font: 500 17px var(--mono);
    color: var(--on-surface);
    caret-color: var(--primary);
  }
  .field input::placeholder {
    font: 14.5px var(--ui);
    color: var(--outline);
  }
  .etog {
    display: inline-flex;
    align-items: center;
    height: 30px;
    padding: 2px;
    border-radius: 15px;
    background: var(--surface-container-lowest);
  }
  .el {
    padding: 0 8px 0 10px;
    font: 600 11px/1 var(--mono);
    color: var(--outline);
  }
  .etog button {
    height: 26px;
    padding: 0 11px;
    border-radius: 13px;
    font-size: 12px;
    font-weight: 600;
    color: var(--on-surface-variant);
  }
  .etog button.on.q {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--tally-cued) 22%, var(--surface-container-high));
  }
  .etog button.on.p {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--tally-warn) 22%, var(--surface-container-high));
  }
  .bangs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 10px 14px 2px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    color: var(--on-surface-variant);
    background: color-mix(in srgb, var(--on-surface) 6%, transparent);
  }
  .chip:hover {
    background: color-mix(in srgb, var(--on-surface) 11%, transparent);
  }
  .chip i {
    font: 600 11.5px var(--mono);
    font-style: normal;
    color: var(--primary);
  }
  .chip.on {
    background: color-mix(in srgb, var(--primary) 18%, transparent);
  }
  .res {
    max-height: 56vh;
    overflow-y: auto;
    padding-top: 6px;
  }
  .hit {
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    width: calc(100% - 16px);
    margin: 0 8px;
    padding: 7px 8px;
    border-radius: 9px;
  }
  .hit.pick {
    background: color-mix(in srgb, var(--on-surface) 8%, var(--surface-container));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--on-surface) 14%, transparent);
  }
  .tb {
    display: block;
    width: 52px;
    height: 29px;
  }
  .tt b,
  .tt small {
    display: flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tt b {
    font-size: 13.5px;
    font-weight: 600;
  }
  .tt small {
    font-size: 12px;
    color: var(--on-surface-variant);
  }
  .warn {
    color: var(--tally-warn) !important;
  }
  .x {
    font: 500 11.5px var(--mono);
    color: var(--outline);
  }
  .nores {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 14px 18px 10px;
    font-size: 13px;
    color: var(--outline);
  }
  .kb {
    font: 500 12px/1 var(--mono);
  }
  .busy {
    height: 2px;
    margin: 6px 18px 0;
    border-radius: 1px;
    background: linear-gradient(90deg, transparent, var(--primary), transparent) 0 0 / 40% 100% no-repeat;
    animation: slide 1s linear infinite;
  }
  @keyframes slide {
    from {
      background-position: -40% 0;
    }
    to {
      background-position: 140% 0;
    }
  }
</style>
