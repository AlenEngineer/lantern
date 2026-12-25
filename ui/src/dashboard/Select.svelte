<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte';

  interface Props {
    value: T;
    /** `font`: a font family to draw the option (and the trigger, when picked) in. */
    options: readonly { value: T; label: string; font?: string }[];
    ariaLabel?: string;
    disabled?: boolean;
  }
  let { value = $bindable(), options, ariaLabel, disabled = false }: Props = $props();

  const id = `select-${Math.random().toString(36).slice(2, 9)}`;
  let trigger = $state<HTMLButtonElement>();
  let menu = $state<HTMLDivElement>();
  let open = $state(false);
  let active = $state(0);
  let pos = $state({ left: 0, top: 0, width: 0, above: false });

  const current = $derived(options.find((o) => o.value === value));

  /** The tallest the menu grows before it scrolls, in pixels. */
  const MENU_MAX = 360;

  // The option the keys reach stays in sight in a menu that scrolls.
  $effect(() => {
    if (open) menu?.querySelector(`#${id}-${active}`)?.scrollIntoView({ block: 'nearest' });
  });

  /**
   * The menu lives under <body>: a transformed or filtered ancestor (the
   * modal) would otherwise anchor `position: fixed` to itself.
   */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }

  function place() {
    if (!trigger) return;
    const r = trigger.getBoundingClientRect();
    const height = Math.min(options.length * 38 + 10, MENU_MAX);
    const above = r.bottom + 4 + height > window.innerHeight && r.top - 4 - height > 0;
    pos = { left: r.left, top: above ? r.top - 4 : r.bottom + 4, width: r.width, above };
  }

  function show() {
    if (disabled) return;
    place();
    active = Math.max(0, options.findIndex((o) => o.value === value));
    open = true;
  }

  function close(refocus = false) {
    open = false;
    if (refocus) trigger?.focus();
  }

  function pick(i: number) {
    value = options[i].value;
    close(true);
  }

  function keydown(e: KeyboardEvent) {
    const k = e.key;
    if (!open) {
      if (k === 'Enter' || k === ' ' || k === 'ArrowDown' || k === 'ArrowUp') {
        e.preventDefault();
        show();
      }
      return;
    }
    if (k === 'Escape') {
      // The Settings modal also closes on Escape; this one is ours.
      e.stopPropagation();
      e.preventDefault();
      close(true);
    } else if (k === 'ArrowDown') {
      e.preventDefault();
      active = (active + 1) % options.length;
    } else if (k === 'ArrowUp') {
      e.preventDefault();
      active = (active - 1 + options.length) % options.length;
    } else if (k === 'Home' || k === 'End') {
      e.preventDefault();
      active = k === 'Home' ? 0 : options.length - 1;
    } else if (k === 'Enter' || k === ' ') {
      e.preventDefault();
      pick(active);
    } else if (k === 'Tab') {
      close();
    }
  }

  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!trigger?.contains(t) && !menu?.contains(t)) close();
    };
    const dismiss = (e: Event) => {
      if (!menu?.contains(e.target as Node)) close();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('scroll', dismiss, true);
    window.addEventListener('resize', dismiss);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('scroll', dismiss, true);
      window.removeEventListener('resize', dismiss);
    };
  });
</script>

<button
  bind:this={trigger}
  type="button"
  class="trigger"
  role="combobox"
  aria-label={ariaLabel}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={id}
  aria-activedescendant={open ? `${id}-${active}` : undefined}
  {disabled}
  onclick={() => (open ? close() : show())}
  onkeydown={keydown}
>
  <span class="label" style:font-family={current?.font}>{current?.label ?? ''}</span>
  <Icon name="down" size={13} />
</button>

{#if open}
  <div
    use:portal
    bind:this={menu}
    {id}
    class="menu popup-surface"
    class:above={pos.above}
    role="listbox"
    aria-label={ariaLabel}
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:min-width="{pos.width}px"
  >
    {#each options as o, i (o.value)}
      <!-- Focus stays on the trigger (aria-activedescendant); keys go there. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id="{id}-{i}"
        class="list-row opt"
        class:sel={i === active}
        role="option"
        tabindex="-1"
        aria-selected={o.value === value}
        onpointerdown={(e) => e.preventDefault()}
        onpointerenter={() => (active = i)}
        onclick={() => pick(i)}
      >
        <span style:font-family={o.font}>{o.label}</span>
        {#if o.value === value}<span class="dot" aria-hidden="true"></span>{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .trigger {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    font-size: 13px;
    color: var(--on-surface);
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
    transition: box-shadow 0.12s;
  }
  .trigger:hover:not([disabled]),
  .trigger[aria-expanded='true'] {
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .trigger:focus-visible {
    outline: 0;
    box-shadow: inset 0 0 0 1px var(--outline-variant);
  }
  .trigger[disabled] {
    opacity: 0.4;
    cursor: default;
  }
  .trigger :global(.i) {
    color: var(--outline);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }
  .menu {
    position: fixed;
    z-index: 60;
    max-height: 360px;
    overflow-y: auto;
    padding: 5px;
    border-radius: 10px;
  }
  .menu.above {
    transform: translateY(-100%);
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    font-size: 13px;
    color: var(--on-surface);
    cursor: pointer;
    white-space: nowrap;
  }
  .opt span:first-child {
    flex: 1;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--primary);
  }
</style>
