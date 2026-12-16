<!-- A labelled on/off switch. -->
<script lang="ts">
  interface Props {
    on: boolean;
    label: string;
    disabled?: boolean;
    onchange: (on: boolean) => void;
  }
  let { on, label, disabled = false, onchange }: Props = $props();
</script>

<button
  type="button"
  class="tog"
  role="switch"
  aria-checked={on}
  {disabled}
  onclick={() => onchange(!on)}
>
  <span class="lb">{label}</span>
  <span class="sw" class:on><span class="kn"></span></span>
</button>

<style>
  .tog {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 34px;
    font-size: 13px;
    color: var(--on-surface);
  }
  .tog[disabled] {
    cursor: default;
    opacity: 0.45;
  }
  .lb {
    flex: 1;
    min-width: 0;
  }
  .sw {
    position: relative;
    flex: none;
    width: 34px;
    height: 20px;
    border-radius: 10px;
    background: var(--surface-container-highest);
    box-shadow: inset 0 0 0 1px var(--hair);
    transition: background-color 0.15s;
  }
  .sw.on {
    background: var(--primary-container);
  }
  .kn {
    position: absolute;
    left: 3px;
    top: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--outline);
    transition: transform 0.15s, background-color 0.15s;
  }
  .sw.on .kn {
    transform: translateX(14px);
    background: var(--on-primary-container);
  }
</style>
