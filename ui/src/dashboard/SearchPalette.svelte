<script lang="ts">
  import { untrack } from 'svelte';
  import { ipc } from '../lib/ipc';
  import type { SearchDefault, SearchHit, ShowQuickSettings } from '../lib/types';
  import Icon from './Icon.svelte';
  import { call, kindIcon, searchFeed } from './util.svelte';

  interface Props {
    initial: string;
    settings: ShowQuickSettings;
    onClose: () => void;
  }
  let { initial, settings, onClose }: Props = $props();

  const fallbackBangs = ['b', 'f', 'yt', 'gi', 't', 'x'];

  let text = $state(untrack(() => initial));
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

  $effect(() => {
    const q = text;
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
  const activeBang = $derived(
    response?.parsedScope.type === 'bang' ? response.parsedScope.bang : null,
  );
  const unknownBang = $derived(
    response?.parsedScope.type === 'unknown' ? response.parsedScope.bang : null,
  );
  const onRequest = $derived(
    response?.bangs.find((b) => b.bang === activeBang)?.onRequest ?? false,
  );

  function setBang(bang: string) {
    const rest = text.replace(/^!\S*\s*/, '');
    text = bang === activeBang ? rest : `!${bang} ${rest}`;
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
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      sel = Math.min(sel + 1, hits.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      sel = Math.max(sel - 1, 0);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const hit = hits[sel];
      if (hit) act(hit, e.shiftKey);
      else if (onRequest) search.run(text, true);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}></div>
<div class="pal" role="dialog" aria-label="Search">
  <div class="field">
    <Icon name="search" size={18} />
    <input
      bind:this={input}
      bind:value={text}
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
      <button class="chip" class:on={activeBang === b} onclick={() => setBang(b)}><i>!{b}</i></button>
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
        <span class="tb"><Icon name={kindIcon(h.resource.kind)} size={14} /></span>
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
    background: rgba(8, 7, 6, 0.42);
    backdrop-filter: blur(4px);
    animation: fadein 0.15s ease both;
  }
  @keyframes fadein {
    from {
      opacity: 0;
    }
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
    background: color-mix(in srgb, var(--surface-container) 94%, transparent);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--on-surface) 10%, #000),
      0 30px 80px rgba(0, 0, 0, 0.65);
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
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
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
    width: 52px;
    height: 29px;
    display: grid;
    place-items: center;
    border-radius: 4px;
    background: #0d0d0d;
    color: #bbb;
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
