<!--
  Backstage: the Library (search, or browse a folder's files) and Style
  (the look of the slide, its section or the whole plan). While Style is
  open, the outline lights up what it changes. Library items drag
  onto the outline to become steps, or onto the stage to dress the step.
-->
<script lang="ts">
  import { ipc } from '../../lib/ipc';
  import type {
    AppSnapshot,
    FolderTreeNode,
    LookDto,
    LookOverrideDto,
    LookPatch,
    LookTarget,
    ResourceRef,
    Section,
    Step,
    TextLayout,
  } from '../../lib/types';
  import Icon from '../Icon.svelte';
  import OverlayControls from '../OverlayControls.svelte';
  import Select from '../Select.svelte';
  import Thumb from '../Thumb.svelte';
  import TranslationFilter from '../TranslationFilter.svelte';
  import {
    bangGlyph,
    bangTitle,
    builtinBang,
    call,
    FALLBACK_BANGS,
    promoteBang,
    searchFeed,
    translationFilter,
  } from '../util.svelte';
  import { asset } from '../../stage/scene';
  import type { PlanFeedback, StyleScope } from './feedback.svelte';
  import { resourcePath, setDrag, showRunning } from './plan';
  import Segmented from './Segmented.svelte';
  import type { TextDraft } from './textDraft.svelte';

  interface Props {
    snapshot: AppSnapshot;
    step: Step | null;
    section: Section | null;
    draft: TextDraft;
    fx: PlanFeedback;
    insertAt: number;
    /** Shown as a drawer over the stage, with a close button. */
    drawer: boolean;
    onclose: () => void;
  }
  let { snapshot, step, section, draft, fx, insertAt, drawer, onclose }: Props = $props();

  const plan = $derived(snapshot.plan);
  let tab = $state<'library' | 'style'>('library');

  // ── Library: search ──
  let text = $state('');
  let chip = $state<string | null>(null);
  let input = $state<HTMLInputElement>();
  const search = searchFeed();
  const response = $derived(search.feed.response);
  const bangs = $derived(response?.bangs.length ? response.bangs.map((b) => b.bang) : FALLBACK_BANGS);
  const query = $derived(chip ? `!${chip} ${text}` : text);
  const searching = $derived(!!chip || !!text.trim());
  const translations = translationFilter(() => response);
  const hits = $derived(searching ? (response?.results ?? []).filter(translations.keeps) : []);
  /** An online source (YouTube, images): asked only on Enter. */
  const online = $derived(!!chip && (response?.bangs.find((b) => b.bang === chip)?.onRequest ?? ['yt', 'gi', 'g'].includes(chip)));
  /** The query last sent with Enter. */
  let submitted = $state<string | null>(null);
  const failed = $derived(searching ? (response?.groups.filter((g) => g.error) ?? []) : []);

  $effect(() => search.stop);
  let typed: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const q = query;
    if (!searching) return;
    typed = setTimeout(() => search.run(q, false), 150);
    return () => clearTimeout(typed);
  });

  /** Enter: ask every source the query names, the online ones too. */
  function submit() {
    if (!searching) return;
    clearTimeout(typed);
    submitted = query;
    search.run(query, true);
  }

  function promote(confirm: boolean): boolean {
    const p = chip ? null : promoteBang(text, bangs, confirm);
    if (!p) return false;
    chip = p.bang;
    text = p.rest;
    return true;
  }

  function toggleBang(bang: string) {
    if (!chip) text = text.replace(/^!\S*\s*/, '');
    chip = bang === chip ? null : bang;
    input?.focus();
  }

  function searchKey(e: KeyboardEvent) {
    if (e.key === 'Tab' && promote(true)) e.preventDefault();
    else if (e.key === 'Backspace' && chip && input?.selectionEnd === 0) {
      e.preventDefault();
      chip = null;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      submit();
    } else if (e.key === 'Escape' && (text || chip)) {
      e.stopPropagation();
      text = '';
      chip = null;
    }
  }

  // ── Library: folders ──
  let tree = $state<FolderTreeNode[]>([]);
  let folder = $state<string | null>(null);
  let files = $state<ResourceRef[] | null>(null);

  $effect(() => {
    ipc.folderTree().then(
      (t) => {
        tree = t;
        folder ??= t[0]?.path ?? null;
      },
      () => (tree = []),
    );
  });

  /** The top folders and the ones right under them, as one switcher; a
   * subfolder indented under its folder. */
  const folders = $derived(
    tree.flatMap((n) => [
      ...(n.total > 0 ? [{ value: n.path, label: `${n.name} · ${n.total}` }] : []),
      ...n.children.filter((c) => c.total > 0).map((c) => ({ value: c.path, label: `\u00a0\u00a0└ ${c.name} · ${c.total}` })),
    ]),
  );

  $effect(() => {
    const path = folder;
    files = null;
    if (!path) return;
    let live = true;
    ipc.listFolderFiles(path).then(
      (f) => live && (files = f),
      () => live && (files = []),
    );
    return () => (live = false);
  });

  const visual = $derived((files ?? []).filter((f) => f.kind === 'image' || f.kind === 'video'));
  const other = $derived((files ?? []).filter((f) => f.kind !== 'image' && f.kind !== 'video'));

  function dragOut(e: DragEvent, r: ResourceRef) {
    setDrag(e, { resource: r.id, resourceKind: r.kind, path: resourcePath(r) });
  }

  function addToPlan(r: ResourceRef) {
    if (plan) call(ipc.planAddStep(r.id, insertAt));
  }

  function useAsBackdrop(r: ResourceRef) {
    const path = resourcePath(r);
    if (path && target) setLook(target, { image: path, noImage: false });
  }

  function useAsMusic(r: ResourceRef) {
    if (!step) return;
    const p = ipc.setStepSound(step.id, { resourceId: r.id, keepPlaying: step.sound?.keepPlaying ?? true, duck: step.sound?.duck ?? true });
    fx.track(p, 'slide', step.id);
  }

  // ── Style ──
  type Scope = 'step' | 'section' | 'plan';
  const running = $derived(showRunning(snapshot));
  /** The section the style's Section scope dresses: the section picked, or the picked step's. */
  const scopeSection = $derived(section ?? (step?.section != null ? (plan?.sections[step.section] ?? null) : null));
  let chosen = $state<Scope | null>(null);
  const scope = $derived.by((): Scope | null => {
    const ok = (s: Scope | null) =>
      s === 'step' ? !!step : s === 'section' ? !!scopeSection : s === 'plan' ? !!plan && !running : false;
    if (ok(chosen)) return chosen;
    return step ? 'step' : scopeSection ? 'section' : ok('plan') ? 'plan' : null;
  });
  const target = $derived.by((): LookTarget | null => {
    if (scope === 'step' && step) return { scope: 'step', id: step.id };
    if (scope === 'section' && scopeSection) return { scope: 'section', id: scopeSection.id };
    if (scope === 'plan' && plan) return { scope: 'plan' };
    return null;
  });
  /** What the style changes, in words: the slide, its section, or the plan. */
  const scopeLine = $derived(
    scope === 'step' && step
      ? `Only this slide · ${step.title}`
      : scope === 'section' && scopeSection
        ? `All ${scopeSection.stepCount} ${scopeSection.stepCount === 1 ? 'slide' : 'slides'} in ${scopeSection.title}`
        : scope === 'plan' && plan
          ? `Whole plan · ${plan.name} (default)`
          : '',
  );
  const own = $derived<LookOverrideDto | null>(
    scope === 'step' ? (step?.look ?? null) : scope === 'section' ? (scopeSection?.look ?? null) : (plan?.look ?? null),
  );
  const look = $derived<LookDto>(
    (scope === 'step' ? step?.effectiveLook : scope === 'section' ? scopeSection?.effectiveLook : plan?.effectiveLook) ??
      snapshot.stage.look,
  );

  const SHOWN: Record<Scope, StyleScope> = { step: 'slide', section: 'section', plan: 'plan' };

  /** The outline shows what the Style tab changes, while it is open. */
  $effect(() => {
    fx.styleScope = tab === 'style' && scope ? SHOWN[scope] : null;
  });
  $effect(() => () => (fx.styleScope = null));

  function setLook(t: LookTarget, p: LookPatch) {
    fx.track(ipc.setLook(t, p), SHOWN[t.scope], t.scope === 'plan' ? undefined : t.id);
  }

  function patch(p: LookPatch) {
    if (target) setLook(target, p);
  }

  const LAYOUTS: { value: TextLayout; label: string }[] = [
    { value: 'centered', label: 'Centered' },
    { value: 'title_subtitle', label: 'Title + Subtitle' },
    { value: 'lower_third', label: 'Lower third' },
    { value: 'split', label: 'Split' },
  ];
  const isText = $derived(!!step && step.textBody !== null && !step.clock);

  const BACKGROUNDS = ['#0c0c0e', '#111827', '#1c1917', '#172554', '#1f1629'];
  const TEXT_COLORS = ['#ffffff', '#f5efe6', '#e2e8f0', '#fde68a'];
  const FONTS = [
    { value: '', label: 'Default', font: 'var(--ui)' },
    { value: 'Inter', label: 'Inter', font: "'Inter', sans-serif" },
    { value: 'Georgia, serif', label: 'Georgia', font: 'Georgia, serif' },
    { value: 'monospace', label: 'Monospace', font: 'var(--mono)' },
  ] as const;
  type Font = (typeof FONTS)[number]['value'];
  const SIZE_MIN = 40;
  const SIZE_MAX = 140;
  const SIZE_STEP = 10;

  const font = $derived<Font>((FONTS.find((f) => f.value === (look.font ?? ''))?.value ?? '') as Font);
  const size = $derived(look.maxSize);

  let dim = $state(0);
  $effect(() => {
    dim = look.dim;
  });

  const same = (a: string | null | undefined, b: string) => a?.toLowerCase() === b.toLowerCase();

  type Key = 'background' | 'image' | 'noImage' | 'dim' | 'text' | 'font' | 'maxSize';
  const BACKDROP_KEYS: Key[] = ['image', 'noImage', 'background', 'dim'];
  const TYPE_KEYS: Key[] = ['font', 'maxSize', 'text'];
  const sets = (l: LookOverrideDto | null | undefined, keys: Key[]) =>
    !!l && keys.some((k) => (k === 'noImage' ? l.noImage : l[k] != null && l[k] !== ''));

  /** Whether the scope edited has its own backdrop, or its own type: what Reset undoes. */
  const ownBackdrop = $derived(sets(own, BACKDROP_KEYS));
  const ownType = $derived(sets(own, TYPE_KEYS));
</script>

{#snippet hover(r: ResourceRef)}
  <span class="acts">
    {#if r.kind === 'image' && resourcePath(r) && target}
      <button title="Use as the backdrop of the {scope === 'step' ? 'slide' : scope}" onclick={() => useAsBackdrop(r)}>Backdrop</button>
    {/if}
    {#if r.kind === 'audio' && step}
      <button title="Play under this step" onclick={() => useAsMusic(r)}>♪ Music</button>
    {/if}
    {#if plan}
      <button title="Add to the plan" onclick={() => addToPlan(r)}>+ Plan</button>
    {/if}
  </span>
{/snippet}

<aside class="back" class:drawer>
  <header class="hd">
    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={tab === 'library'} class:on={tab === 'library'} onclick={() => (tab = 'library')}>Library</button>
      <button role="tab" aria-selected={tab === 'style'} class:on={tab === 'style'} onclick={() => (tab = 'style')}>Style</button>
    </div>
    {#if drawer}
      <button class="close" aria-label="Close Backstage" onclick={onclose}><Icon name="x" size={14} /></button>
    {/if}
  </header>

  {#if tab === 'library'}
    <div class="find">
      <Icon name="search" size={14} />
      {#if chip}
        {@const g = bangGlyph(chip)}
        <span class="chip on"><Icon name={g.icon} size={12} />{g.label}</span>
      {/if}
      <input
        bind:this={input}
        bind:value={text}
        placeholder={chip ? 'Search…' : 'Search, or start with a !bang'}
        spellcheck="false"
        oninput={() => promote(false)}
        onkeydown={searchKey}
      />
    </div>
    <div class="bangs">
      {#each bangs as b (b)}
        {@const g = bangGlyph(b)}
        {@const title = bangTitle(b, response)}
        <button class="chip" class:on={chip === b} {title} aria-label={title} onclick={() => toggleBang(b)}>
          <Icon name={g.icon} size={12} />{#if !builtinBang(b)}<i class="tag">!{b}</i>{:else if chip === b}<span>{g.label}</span>{/if}
        </button>
      {/each}
    </div>
    <TranslationFilter filter={translations} />

    <div class="scroll">
      {#if searching}
        {#each hits as h (h.resource.id + h.sourceId)}
          <div
            class="hit list-row"
            role="button"
            tabindex="0"
            draggable="true"
            ondragstart={(e) => dragOut(e, h.resource)}
            ondblclick={() => addToPlan(h.resource)}
            onkeydown={(e) => e.key === 'Enter' && addToPlan(h.resource)}
          >
            <span class="tb"><Thumb resource={h.resource} /></span>
            <span class="tt"><b>{h.resource.title}</b><small>{h.warning ?? h.resource.facts}</small></span>
            {#if plan}<button class="add" aria-label="Add to the plan" onclick={() => addToPlan(h.resource)}><Icon name="plus" size={13} /></button>{/if}
          </div>
        {:else}
          {#if online && text.trim() && submitted !== query}
            <p class="hint">Press Enter to search {chip ? bangGlyph(chip).label : ''}</p>
          {:else if response?.busy}
            <p class="hint">Searching…</p>
          {:else if !failed.length}
            <p class="hint">Nothing found.</p>
          {/if}
        {/each}
        {#if response?.busy && hits.length}
          <p class="hint">Searching…</p>
        {/if}
        {#each failed as g (g.sourceId)}
          <p class="hint warn"><Icon name="warn" size={12} />{g.name}: {g.error}</p>
        {/each}
      {:else}
        {#if folders.length}
          <div class="folders">
            <Select ariaLabel="Folder" options={folders} bind:value={() => folder ?? '', (v) => (folder = v || null)} />
          </div>
        {:else}
          <p class="hint">No library folders yet: add them in Settings.</p>
        {/if}
        {#if files === null && folder}
          <p class="hint">Reading the folder…</p>
        {:else if files && !files.length}
          <p class="hint">Nothing in this folder itself.</p>
        {/if}
        {#if visual.length}
          <div class="grid">
            {#each visual as r (r.id)}
              <div class="tile" role="listitem" draggable="true" ondragstart={(e) => dragOut(e, r)} title={r.title}>
                <span class="pic"><Thumb resource={r} /></span>
                <span class="cap">{r.title}</span>
                {@render hover(r)}
              </div>
            {/each}
          </div>
        {/if}
        {#each other as r (r.id)}
          <div class="file list-row" role="listitem" draggable="true" ondragstart={(e) => dragOut(e, r)}>
            <Icon name={r.kind === 'audio' ? 'music' : 'doc'} size={13} />
            <span class="nm">{r.title}</span>
            {@render hover(r)}
          </div>
        {/each}
      {/if}
    </div>
  {:else}
    <div class="scroll style">
      <Segmented
        ariaLabel="What the style changes"
        value={scope}
        options={[
          { value: 'step', label: 'Slide', disabled: !step },
          { value: 'section', label: 'Section', disabled: !scopeSection },
          { value: 'plan', label: 'Plan', disabled: !plan || running, title: running ? 'The show is on' : undefined },
        ]}
        onchange={(v) => (chosen = v)}
      />
      {#if scopeLine}
        <p class="target" title={scopeLine}>{scopeLine}</p>
      {/if}
      {#if running}
        <p class="hint">The plan’s look stays as it is while the show is on.</p>
      {/if}

      {#if !target}
        <p class="hint">Open a plan to dress its stage.</p>
      {:else}
        {#if scope === 'step' && isText}
          <div class="grp">
            <div class="k">Layout</div>
            <div class="layouts">
              {#each LAYOUTS as l (l.value)}
                <button class="lay" class:on={draft.layout === l.value} aria-pressed={draft.layout === l.value} onclick={() => draft.setLayout(l.value)}>
                  <span class="mini {l.value}"><i></i><i></i></span>
                  <span>{l.label}</span>
                </button>
              {/each}
            </div>
          </div>
        {/if}

        <div class="grp">
          <div class="row">
            <span class="k">Backdrop</span>
          </div>
          <div class="bd" style:background={look.background}>
            {#if look.image}<img src={asset(look.image)} alt="" style:opacity={1 - look.dim / 100} />{/if}
          </div>
          <label class="row">
            <span class="lb">Dim</span>
            <input
              type="range"
              min="0"
              max="100"
              step="5"
              bind:value={dim}
              onchange={() => patch({ dim })}
            />
            <span class="num val">{dim}%</span>
          </label>
          <div class="sw">
            {#each BACKGROUNDS as c (c)}
              <button class="dot" class:on={same(look.background, c)} style:background={c} aria-label="Background {c}" onclick={() => patch({ background: c })}></button>
            {/each}
          </div>
          <div class="action-row">
            <button class="quiet-btn" disabled={!look.image} onclick={() => patch({ noImage: true })}>Clear image</button>
            {#if ownBackdrop}
              <button class="quiet-btn" onclick={() => patch({ image: null, noImage: false, dim: null, background: null })}>Reset</button>
            {/if}
          </div>
        </div>

        <div class="grp">
          <div class="row">
            <span class="k">Typography</span>
          </div>
          <div class="row">
            <span class="lb">Font</span>
            <span class="sel">
              <Select ariaLabel="Font" options={FONTS} bind:value={() => font, (v) => patch({ font: v || null })} />
            </span>
          </div>
          <div class="row">
            <span class="lb">Text size</span>
            <span class="stepper">
              <button aria-label="Smaller" disabled={size <= SIZE_MIN} onclick={() => patch({ maxSize: Math.max(SIZE_MIN, size - SIZE_STEP) })}>−</button>
              <span class="num">{size}</span>
              <button aria-label="Larger" disabled={size >= SIZE_MAX} onclick={() => patch({ maxSize: Math.min(SIZE_MAX, size + SIZE_STEP) })}>+</button>
            </span>
            {#if own?.maxSize != null}
              <button class="reset" onclick={() => patch({ maxSize: null })}>Reset</button>
            {/if}
          </div>
          <div class="row">
            <span class="lb">Color</span>
            <div class="sw">
              {#each TEXT_COLORS as c (c)}
                <button class="dot" class:on={same(look.text, c)} style:background={c} aria-label="Text {c}" onclick={() => patch({ text: c })}></button>
              {/each}
            </div>
          </div>
          {#if ownType}
            <div class="action-row">
              <button class="quiet-btn" onclick={() => patch({ font: null, maxSize: null, text: null })}>Reset</button>
            </div>
          {/if}
        </div>

        {#if scope === 'plan'}
          <div class="grp">
            <div class="row">
              <span class="k">Overlays</span>
            </div>
            <OverlayControls
              overlays={snapshot.stage.overlays}
              onset={(next) => fx.track(ipc.setOverlays(next), 'plan')}
            />
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</aside>

<style>
  .back {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-dim);
    border-left: 1px solid var(--hair);
  }
  .back.drawer {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 30;
    width: 316px;
    box-shadow: -24px 0 60px var(--shadow);
  }
  .hd {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    min-height: 64px;
    padding: 12px 14px 10px;
    border-bottom: 1px solid var(--hair);
  }
  .tabs {
    display: flex;
    gap: 4px;
    flex: 1;
  }
  .tabs button {
    height: 30px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--outline);
  }
  .tabs button:hover {
    color: var(--on-surface-variant);
  }
  .tabs button.on {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 7%, transparent);
  }
  .close {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--outline);
  }
  .close:hover {
    background: color-mix(in srgb, var(--on-surface) 7%, transparent);
  }
  .find {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    margin: 12px 12px 0;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--outline);
    background: var(--surface-container-low);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .find input {
    flex: 1;
    color: var(--on-surface);
  }
  /* One row, whatever the bangs: icons, the picked one named. */
  .bangs {
    display: flex;
    gap: 4px;
    padding: 8px 12px 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .bangs .chip {
    flex: none;
    min-width: 28px;
    justify-content: center;
    padding: 0 8px;
  }
  .folders {
    padding: 6px 4px 10px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border-radius: 12px;
    font-size: 11.5px;
    color: var(--outline);
    box-shadow: inset 0 0 0 1px var(--hair);
    white-space: nowrap;
  }
  .chip:hover {
    color: var(--on-surface-variant);
  }
  .chip.on {
    color: var(--on-primary-container);
    background: var(--primary-container);
    box-shadow: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 8px 16px;
  }
  .hint {
    margin: 10px 6px;
    font-size: 12px;
    color: var(--outline);
  }
  .hint.warn {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--tally-warn);
  }
  .chip .tag {
    font: 600 11px var(--mono);
    font-style: normal;
  }
  .hit {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 6px 8px;
    cursor: grab;
  }
  .tb {
    display: block;
    height: 24px;
  }
  .tt {
    min-width: 0;
  }
  .tt b,
  .tt small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tt b {
    font-size: 12.5px;
    font-weight: 600;
  }
  .tt small {
    font-size: 11px;
    color: var(--outline);
  }
  .add {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 6px;
    color: var(--outline);
    opacity: 0;
  }
  .hit:hover .add,
  .hit:focus-within .add {
    opacity: 1;
  }
  .add:hover {
    color: var(--on-surface);
    background: color-mix(in srgb, var(--on-surface) 8%, transparent);
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    padding: 0 4px 8px;
  }
  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    cursor: grab;
  }
  .pic {
    display: block;
    aspect-ratio: 16 / 9;
  }
  .cap {
    font-size: 11px;
    color: var(--on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .acts {
    display: flex;
    gap: 4px;
    opacity: 0;
    transition: opacity 0.12s;
  }
  .tile .acts {
    position: absolute;
    left: 4px;
    right: 4px;
    top: 4px;
    flex-wrap: wrap;
  }
  .tile:hover .acts,
  .tile:focus-within .acts,
  .file:hover .acts,
  .file:focus-within .acts {
    opacity: 1;
  }
  .acts button {
    height: 22px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    color: var(--on-surface);
    background: var(--popup-bg);
    -webkit-backdrop-filter: var(--popup-blur);
    backdrop-filter: var(--popup-blur);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .acts button:hover {
    background: var(--surface-container-highest);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 8px 8px;
    font-size: 12.5px;
    color: var(--on-surface-variant);
    cursor: grab;
  }
  .file .nm {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--on-surface);
  }

  .style {
    padding: 14px 14px 20px;
  }
  .grp {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 0;
    border-bottom: 1px solid var(--hair);
  }
  .grp:last-child {
    border-bottom: 0;
  }
  .k {
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
  }
  .row .k {
    flex: 1;
  }
  .lb {
    width: 64px;
    flex: none;
    font-size: 12.5px;
    color: var(--on-surface-variant);
  }
  .target {
    margin: 8px 2px 0;
    font-size: 11.5px;
    color: var(--on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .layouts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .lay {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px;
    border-radius: 9px;
    font-size: 11.5px;
    color: var(--on-surface-variant);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .lay:hover {
    background: color-mix(in srgb, var(--on-surface) 5%, transparent);
  }
  .lay.on {
    color: var(--on-surface);
    box-shadow: inset 0 0 0 1.5px var(--primary);
  }
  /* A layout in miniature: two bars, the title and the line under it. */
  .mini {
    position: relative;
    display: block;
    aspect-ratio: 16 / 9;
    border-radius: 5px;
    background: var(--surface-container-lowest);
  }
  .mini i {
    position: absolute;
    height: 5px;
    border-radius: 2px;
    background: var(--on-surface-variant);
  }
  .mini i + i {
    height: 3px;
    opacity: 0.55;
  }
  .mini.centered i {
    left: 22%;
    right: 22%;
    top: 40%;
  }
  .mini.centered i + i {
    left: 30%;
    right: 30%;
    top: 54%;
  }
  .mini.title_subtitle i {
    left: 18%;
    right: 18%;
    top: 36%;
    height: 7px;
  }
  .mini.title_subtitle i + i {
    left: 30%;
    right: 30%;
    top: 58%;
    height: 3px;
  }
  .mini.lower_third::before {
    content: '';
    position: absolute;
    left: 6%;
    bottom: 10%;
    width: 60%;
    height: 30%;
    border-radius: 3px;
    background: color-mix(in srgb, var(--on-surface) 14%, transparent);
  }
  .mini.lower_third i {
    left: 10%;
    width: 40%;
    bottom: 26%;
  }
  .mini.lower_third i + i {
    width: 30%;
    bottom: 16%;
  }
  .mini.split::before {
    content: '';
    position: absolute;
    left: 9%;
    top: 28%;
    bottom: 28%;
    width: 2px;
    background: var(--primary);
    opacity: 0.7;
  }
  .mini.split i {
    left: 14%;
    width: 46%;
    top: 36%;
  }
  .mini.split i + i {
    width: 34%;
    top: 54%;
  }
  .bd {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .bd img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  input[type='range'] {
    flex: 1;
    accent-color: var(--primary);
  }
  .val {
    width: 38px;
    text-align: right;
    font-size: 12px;
    color: var(--outline);
  }
  .sw {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .dot {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--on-scrim) 18%, transparent);
  }
  .dot.on {
    box-shadow:
      inset 0 0 0 1px color-mix(in srgb, var(--on-scrim) 18%, transparent),
      0 0 0 2px var(--surface-dim),
      0 0 0 3.5px var(--primary);
  }
  .sel {
    flex: 1;
    min-width: 0;
  }
  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: 9px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  .stepper button {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    text-align: center;
    color: var(--on-surface-variant);
  }
  .stepper button:hover:not([disabled]) {
    background: var(--surface-container-highest);
  }
  .stepper button[disabled] {
    opacity: 0.35;
    cursor: default;
  }
  .stepper .num {
    min-width: 34px;
    text-align: center;
    font-size: 13px;
  }
  .reset {
    margin-left: auto;
    font-size: 12px;
    color: var(--outline);
  }
  .reset:hover {
    color: var(--on-surface-variant);
  }
  .quiet-btn[disabled] {
    opacity: 0.4;
    cursor: default;
  }
</style>
