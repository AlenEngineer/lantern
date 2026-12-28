import { expect, spyOn, test } from 'bun:test';
import { type Action, type KeyPress, type KeyState, focusOf, listenForKeys, openLayer, routeKey } from './keys';

const SHOW: KeyState = { show: true, detour: false, layers: [], focus: 'other', within: null, stray: false };
const PLAN = { show: false };
const HELD = { repeat: true };
const CTRL = { ctrlKey: true };
const TEXT = { tagName: 'INPUT', type: 'text' };

// What the key is, what is on screen, and what it does (null: the page's).
const cases: [string, Partial<KeyPress>, Partial<KeyState>, Action | null][] = [
  // Held down, a key moves the stage once.
  [' ', {}, {}, 'next'],
  [' ', HELD, {}, 'nothing'],
  [' ', {}, PLAN, null],
  ['ArrowRight', {}, {}, 'next'],
  ['PageDown', HELD, {}, 'nothing'],
  ['Enter', HELD, { focus: 'button' }, 'nothing'],
  ['Escape', HELD, { detour: true }, 'nothing'],
  ['b', { ...CTRL, ...HELD }, {}, 'nothing'],
  ['z', { ...CTRL, ...HELD }, {}, 'nothing'],
  ['z', { ...CTRL, ...HELD }, PLAN, 'undo'],
  ['a', HELD, { focus: 'text' }, null],
  // Space is a menu's button's, not a deck button's.
  [' ', {}, { layers: ['popup'], within: 'popup', focus: 'button' }, null],
  [' ', {}, { focus: 'button' }, 'next'],
  // Esc: what is on top, then the detour.
  ['Escape', {}, { layers: ['popup'], detour: true }, 'closeTop'],
  ['Escape', {}, { detour: true }, 'returnToPlan'],
  ['Escape', {}, { ...PLAN, layers: ['selection'], focus: 'text' }, null],
  // The clicker works but under a dialog; other keys are the field's or the slider's.
  ['PageDown', {}, { layers: ['search'], within: 'search', focus: 'text' }, 'next'],
  ['PageUp', {}, { focus: 'slider' }, 'prev'],
  ['PageDown', {}, { layers: ['dialog'] }, null],
  ['PageDown', {}, PLAN, null],
  ['ArrowRight', {}, { focus: 'slider' }, null],
  [' ', {}, { focus: 'slider' }, 'next'],
  [' ', {}, { focus: 'text' }, null],
  ['/', {}, { focus: 'text' }, null],
  ['z', CTRL, { focus: 'text' }, null],
  ['j', {}, {}, 'searchWith'],
  // Under a dialog nothing is pressed or opened.
  ['Enter', {}, { layers: ['dialog'], focus: 'button' }, 'nothing'],
  ['Enter', {}, { layers: ['dialog'], within: 'dialog', focus: 'button' }, null],
  ['k', CTRL, { layers: ['dialog'] }, 'nothing'],
  // A name field the show took away mid-word: its next space isn't Next.
  [' ', {}, { stray: true }, 'nothing'],
  ['PageDown', {}, { stray: true }, 'next'],
];

test.each(cases)('%s %j on %j: %s', (key, press, state, want) => {
  const ev = { key, repeat: false, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...press };
  expect(routeKey(ev, { ...SHOW, ...state })).toBe(want);
});

test('a field is typed in; sliders, checkboxes and buttons are not', () => {
  const focus = (el: object) => focusOf(el as unknown as EventTarget);
  expect([TEXT, { tagName: 'INPUT', type: 'number' }, { tagName: 'TEXTAREA' }, { isContentEditable: true }].map(focus)).toEqual(['text', 'text', 'text', 'text']);
  expect([{ tagName: 'INPUT', type: 'range' }, { tagName: 'INPUT', type: 'checkbox' }, { tagName: 'BUTTON' }, {}].map(focus)).toEqual(['slider', 'button', 'button', 'other']);
});

/** The listener on a stand-in window, in Show on a detour. `press` says
 * whether the page lost the key; `did` is what was done. */
function listen() {
  const page = new EventTarget();
  Object.assign(globalThis, { window: page });
  const did: string[] = [];
  const act = new Proxy({}, { get: (_, action: string) => () => void did.push(action) }) as Parameters<typeof listenForKeys>[1];
  const stop = listenForKeys(() => ({ show: true, detour: true }), act);
  const press = (key: string, more: object = {}, target: object = page) => {
    const ev = Object.assign(new Event('keydown', { cancelable: true }), { key, code: key, repeat: false, ...more });
    page.dispatchEvent(Object.defineProperty(ev, 'target', { value: target }));
    return ev.defaultPrevented;
  };
  return { page, did, press, stop };
}

test('Esc closes the layers last to first, then ends the detour; a lost release misreads no press', () => {
  const { page, did, press, stop } = listen();
  const open = (kind: 'dialog' | 'popup' | 'selection') => {
    const off = openLayer({ kind, close: () => (off(), did.push(kind)) });
  };

  open('popup');
  open('dialog'); // closes the menu it would open under
  open('popup');
  open('selection'); // goes to the bottom, whenever it is made
  for (let i = 0; i < 4; i++) press('Escape');
  expect(did).toEqual(['popup', 'popup', 'dialog', 'selection', 'returnToPlan']);

  did.length = 0;
  press('F7');
  press('F7', HELD);
  page.dispatchEvent(new Event('blur'));
  press('F7', HELD);
  expect(did).toEqual(['stageWindow', 'stageWindow']);
  stop();
});

test('the page loses a key that did something, and keeps the others', () => {
  const { press, stop } = listen();
  expect([press(' '), press(' ', HELD), press('Tab'), press(' ', {}, TEXT)]).toEqual([true, true, false, false]);
  stop();
});

// A letter is typed in a field at 0 ms, then these keys, on the page or still in
// the field: whether a Space then is Next, or belongs to the typing and is dropped.
const typing: [string, [ms: number, key: string, more?: object, target?: object][], string[]][] = [
  ['Space straight after is dropped', [[500, ' ']], []],
  ['more letters go on with it', [[900, 'b'], [1100, ' ']], []],
  ['so does Backspace in the field', [[900, 'Backspace', {}, TEXT], [1100, ' ']], []],
  ['it ends by itself', [[1100, ' ']], ['next']],
  ['PgDn in the field does not go on with it', [[900, 'PageDown', {}, TEXT], [1100, ' ']], ['next', 'next']],
  ['nor starts it', [[1100, 'PageDown', {}, TEXT], [1200, ' ']], ['next', 'next']],
  ['nor PgUp or Shift after it', [[800, 'PageUp'], [900, 'Shift'], [1100, ' ']], ['prev', 'next']],
  ['Ctrl+2 in the field ends it', [[100, '2', CTRL, TEXT], [200, ' ']], ['show', 'next']],
  ['Ctrl+C in the field does not', [[100, 'c', CTRL, TEXT], [200, ' ']], []],
  ['Enter ends it', [[100, 'Enter'], [200, ' ']], ['next']],
  ['Tab ends it', [[100, 'Tab'], [200, ' ']], ['next']],
  ['Esc ends it', [[100, 'Escape'], [200, ' ']], ['returnToPlan', 'next']],
  ['a click ends it', [[100, 'click'], [200, ' ']], ['next']],
];

test.each(typing)('typing in a field that went away: %s', (_, keys, want) => {
  const { page, did, press, stop } = listen();
  let now = 0;
  const clock = spyOn(performance, 'now').mockImplementation(() => now);
  press('a', {}, TEXT);
  for (const [ms, key, more, target] of keys) {
    now = ms;
    if (key === 'click') page.dispatchEvent(new Event('pointerdown'));
    else press(key, more, target);
  }
  clock.mockRestore();
  stop();
  expect(did).toEqual(want);
});
