// The one owner of the keyboard: what is open on top, whether the operator is
// typing, and what each key does. Nothing else listens for keys on the window;
// an element may handle a key of its own, and calls preventDefault to keep it.

/** What can be open over the dashboard. A `dialog` lets through only Esc, F7,
 * Ctrl+B, Ctrl+1 and Ctrl+2; `search` the clicker's and the Ctrl keys that open
 * something too; a `popup` (a menu, a popover) keeps only the keys of the
 * button in focus; a `field` is a name being typed; `selection` is Plan's
 * picked step, let go last. */
export type LayerKind = 'dialog' | 'search' | 'popup' | 'field' | 'selection';
export interface Layer {
  kind: LayerKind;
  close: () => void;
  node?: HTMLElement;
}

/** Open layers, the top one last. */
const layers: Layer[] = [];

/** Puts a layer on top; the function returned takes it off, wherever it is. */
export function openLayer(l: Layer): () => void {
  // A menu left open behind the search or a dialog would sit over it.
  if (l.kind === 'dialog' || l.kind === 'search') layers.filter((o) => o.kind === 'popup').forEach((o) => o.close());
  if (l.kind === 'selection') layers.unshift(l);
  else layers.push(l);
  return () => {
    const at = layers.indexOf(l);
    if (at >= 0) layers.splice(at, 1);
  };
}

/** `use:layer`: the element is a layer while it is mounted. A dialog or a
 * field takes the keyboard as it opens, so Enter can't press what is under it. */
export function layer(node: HTMLElement, l: Omit<Layer, 'node'>) {
  const entry: Layer = { ...l, node };
  const off = openLayer(entry);
  if (l.kind === 'dialog') {
    node.tabIndex = -1;
    node.style.outline = 'none';
  }
  if (l.kind === 'dialog' || l.kind === 'field') node.focus();
  return { update: (next: Omit<Layer, 'node'>) => void Object.assign(entry, next), destroy: off };
}

/** What has the keyboard, as far as keys care. */
export type Focus = 'text' | 'slider' | 'button' | 'other';

const BUTTONS = ['checkbox', 'radio', 'button', 'submit', 'reset', 'color', 'file', 'image'];

/** Text is typed in a field, not on a slider, a checkbox or a button. */
export function focusOf(target: EventTarget | null): Focus {
  const el = target as Partial<HTMLInputElement> | null;
  if (el?.tagName === 'INPUT') return el.type === 'range' ? 'slider' : BUTTONS.includes(el.type ?? '') ? 'button' : 'text';
  if (el?.tagName === 'TEXTAREA' || el?.isContentEditable) return 'text';
  return el?.tagName === 'BUTTON' ? 'button' : 'other';
}

export type Action =
  | 'closeTop'
  | 'returnToPlan'
  | 'stageWindow'
  | 'cover'
  | 'plan'
  | 'show'
  | 'search'
  | 'searchWith'
  | 'settings'
  | 'openPlan'
  | 'undo'
  | 'next'
  | 'prev'
  /** Ours, and it does nothing: the page doesn't get it either. */
  | 'nothing';

export type KeyPress = Pick<KeyboardEvent, 'key' | 'repeat' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>;

export interface KeyState {
  /** Show mode, not Plan. */
  show: boolean;
  detour: boolean;
  /** The open layers' kinds, the top one last. */
  layers: readonly LayerKind[];
  focus: Focus;
  /** The layer the focus is in. */
  within: LayerKind | null;
  /** Typing goes on into a field that is gone. */
  stray: boolean;
}

/** What a key does now; null leaves it to the page. */
export function routeKey(ev: KeyPress, s: KeyState): Action | null {
  const action = decide(ev, s);
  if (!ev.repeat) return action;
  // Held down, a key is one press. Only Plan's undo goes on, as in any editor.
  if (action) return action === 'undo' && !s.show ? action : 'nothing';
  return ev.key === 'Enter' && s.show && s.focus !== 'text' ? 'nothing' : null;
}

function decide(ev: KeyPress, s: KeyState): Action | null {
  const k = ev.key.length === 1 ? ev.key.toLowerCase() : ev.key;
  const text = s.focus === 'text';
  const dialog = s.layers.includes('dialog');
  const modal = dialog || s.layers.includes('search');

  if (k === 'Escape') {
    const top = s.layers.at(-1);
    if (top) return top === 'selection' && text ? null : 'closeTop';
    return s.detour ? 'returnToPlan' : null;
  }
  if (k === 'F7') return 'stageWindow';
  if (ev.ctrlKey || ev.metaKey) {
    if (k === 'b') return s.show ? 'cover' : 'nothing';
    if (k === '1') return 'plan';
    if (k === '2') return 'show';
    // Nothing opens over a dialog: the search would be typed in unseen under it.
    if (k === 'k') return dialog ? 'nothing' : 'search';
    if (k === ',') return dialog ? 'nothing' : 'settings';
    if (k === 'o') return dialog ? 'nothing' : 'openPlan';
    // No redo command exists yet, so Ctrl+Shift+Z does nothing.
    if (k === 'z' && !text && !modal) return ev.shiftKey ? 'nothing' : 'undo';
    return null;
  }
  if (ev.altKey) return null;
  // The clicker is in someone else's hand: only a dialog stops it.
  if (s.show && !dialog && k === 'PageDown') return 'next';
  if (s.show && !dialog && k === 'PageUp') return 'prev';
  if (modal && s.within === null && (k === ' ' || k === 'Enter')) return 'nothing';
  if (text || modal) return null;
  if (s.show && s.stray && (k.length === 1 || k.startsWith('Arrow'))) return 'nothing';
  if (k === '/') return 'search';
  if (!s.show) return null;
  if (k === ' ') return s.within === 'popup' && s.focus === 'button' ? null : 'next';
  if (k === 'ArrowRight' || k === 'ArrowLeft') return s.focus === 'slider' ? null : k === 'ArrowRight' ? 'next' : 'prev';
  return /^\p{L}$/u.test(k) || k === '!' ? 'searchWith' : null;
}

/** How long after a letter the next key still belongs to the same typing. */
const STRAY_MS = 1000;

/** Listens for keys on the window, the only place that does. `closeTop` and
 * `nothing` are done here; `act` does the rest. */
export function listenForKeys(
  state: () => { show: boolean; detour: boolean } | null,
  act: Record<Exclude<Action, 'closeTop' | 'nothing'>, (key: string) => void>,
): () => void {
  /** When text was last typed; long ago once Enter, Esc, Tab, a shortcut or a
   * click ended it. */
  let typedAt = -Infinity;
  /** The last key pressed, until the window loses the focus. The webview calls
   * a press a repeat when the last one's release went to another window, as
   * F7's does to the stage it opens. */
  let down: string | null = null;

  const keydown = (e: KeyboardEvent) => {
    const now = performance.now();
    const focus = focusOf(e.target);
    const stray = focus !== 'text' && now - typedAt < STRAY_MS;
    const repeat = e.repeat && down === e.code;
    down = e.code;

    const s = state();
    const within = layers.filter((l) => l.node?.contains(e.target as Node)).at(-1)?.kind ?? null;
    const { key, ctrlKey, metaKey, altKey, shiftKey } = e;
    const action =
      s && !e.defaultPrevented
        ? routeKey(
            { key, repeat, ctrlKey, metaKey, altKey, shiftKey },
            { ...s, layers: layers.map((l) => l.kind), focus, within, stray },
          )
        : null;

    // Only a key that types goes on with the typing: not the clicker, an arrow
    // or a modifier on its own. A shortcut of ours ends it, as Enter does.
    const ctrl = ctrlKey || metaKey;
    const types = (key.length === 1 && !ctrl && !altKey) || (focus === 'text' && (key === 'Backspace' || key === 'Delete'));
    if (['Enter', 'Escape', 'Tab'].includes(key) || (ctrl && action)) typedAt = -Infinity;
    else if (types && (focus === 'text' || stray)) typedAt = now;

    if (!action) return;
    e.preventDefault();
    if (action === 'closeTop') layers.at(-1)?.close();
    else if (action !== 'nothing') act[action](key);
  };
  const lost = () => (down = null);
  const clicked = () => (typedAt = -Infinity);
  window.addEventListener('keydown', keydown);
  window.addEventListener('blur', lost);
  window.addEventListener('pointerdown', clicked, true);
  return () => {
    window.removeEventListener('keydown', keydown);
    window.removeEventListener('blur', lost);
    window.removeEventListener('pointerdown', clicked, true);
  };
}
