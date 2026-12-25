<!--
  The logo's and the corner clock's controls, shared by Show Mode's
  Overlays popover and Plan Mode's Style tab: each change hands the whole
  set of overlays, changed, to `onset`.
-->
<script lang="ts">
  import { ipc } from '../lib/ipc';
  import type { OverlayCorner, OverlaysDto } from '../lib/types';
  import Icon from './Icon.svelte';
  import Segmented from './plan/Segmented.svelte';
  import Toggle from './plan/Toggle.svelte';
  import { call } from './util.svelte';

  let { overlays, onset }: { overlays: OverlaysDto; onset: (next: OverlaysDto) => void } = $props();

  const CORNERS: { value: OverlayCorner; label: string; title: string }[] = [
    { value: 'top_left', label: 'TL', title: 'Top left' },
    { value: 'top_right', label: 'TR', title: 'Top right' },
    { value: 'bottom_left', label: 'BL', title: 'Bottom left' },
    { value: 'bottom_right', label: 'BR', title: 'Bottom right' },
  ];

  const logo = $derived(overlays.logo);
  const clock = $derived(overlays.clock);
  const fileName = $derived(logo.path?.split('/').pop() ?? null);

  /** The slider's value while dragged; the saved one otherwise. */
  let opacity = $state(85);
  $effect(() => {
    opacity = logo.opacity;
  });

  const setLogo = (patch: Partial<OverlaysDto['logo']>) => onset({ ...overlays, logo: { ...logo, ...patch } });
  const setClock = (patch: Partial<OverlaysDto['clock']>) => onset({ ...overlays, clock: { ...clock, ...patch } });

  function choose() {
    call(
      ipc.pickFile('image', logo.path).then((path) => {
        if (path) onset({ ...overlays, logo: { ...overlays.logo, path, enabled: true } });
      }),
    );
  }
</script>

<div class="ov">
  <div class="k">Logo</div>
  <Toggle
    label={fileName ? 'Show logo' : 'Show logo (choose an image)'}
    on={logo.enabled}
    disabled={!logo.path}
    onchange={(v) => setLogo({ enabled: v })}
  />
  <div class="file">
    <button class="quiet-btn pick" title={logo.path ?? undefined} onclick={choose}>
      <Icon name="image" size={13} /><span>{fileName ?? 'Choose image'}</span>
    </button>
    {#if logo.path}
      <button class="quiet-btn clr" aria-label="Clear the logo" title="Clear" onclick={() => setLogo({ path: null, url: null, enabled: false })}>
        <Icon name="x" size={13} />
      </button>
    {/if}
  </div>
  <div class="row">
    <span class="lb">Corner</span>
    <Segmented ariaLabel="Logo corner" value={logo.corner} options={CORNERS} onchange={(v) => setLogo({ corner: v })} />
  </div>
  <label class="row">
    <span class="lb">Opacity</span>
    <input type="range" min="10" max="100" step="5" bind:value={opacity} onchange={() => setLogo({ opacity })} />
    <span class="num val">{opacity}%</span>
  </label>

  <div class="k gap">Corner clock</div>
  <Toggle label="Show the time" on={clock.enabled} onchange={(v) => setClock({ enabled: v })} />
  <div class="row">
    <span class="lb">Corner</span>
    <Segmented ariaLabel="Clock corner" value={clock.corner} options={CORNERS} onchange={(v) => setClock({ corner: v })} />
  </div>
</div>

<style>
  .ov {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .k {
    font: 700 10.5px/1 var(--ui);
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--outline);
  }
  .gap {
    margin-top: 10px;
  }
  .file {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .pick {
    flex: 1;
    min-width: 0;
  }
  .pick span {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .clr {
    flex: none;
    padding: 8px 9px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
  }
  .lb {
    width: 58px;
    flex: none;
    font-size: 12.5px;
    color: var(--on-surface-variant);
  }
  input[type='range'] {
    flex: 1;
    min-width: 0;
    accent-color: var(--primary);
  }
  .val {
    width: 38px;
    text-align: right;
    font-size: 12px;
    color: var(--outline);
  }
</style>
