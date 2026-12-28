import { expect, test } from 'bun:test';
import { type Action, type KeyPress, type KeyState, isTyping, listenForKeys, openLayer, routeKey } from './keys.svelte';

const SHOW: KeyState = { show: true, detour: false, layers: [], focus: 'other', within: null, stray: false };
const PLAN = { show: false };
const HELD = { repeat: true };
const CTRL = { ctrlKey: true };

// What the key is, what is on screen, and what it does (null: the page's).
const cases: [string, Partial<KeyPress>, Partial<KeyState>, Action | null][] = [
  // Held down, a key moves the stage once.
  [' ', {}, {}, 'next'],
  [' ', HELD, {}, 'nothing'],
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

test('text fields are typed in; sliders, checkboxes and buttons are not', () => {
  const typed = (el: object) => isTyping(el as unknown as EventTarget);
  expect([{ tagName: 'INPUT', type: 'text' }, { tagName: 'INPUT', type: 'number' }, { tagName: 'TEXTAREA' }, { isContentEditable: true }].map(typed)).toEqual([true, true, true, true]);
  expect([{ tagName: 'INPUT', type: 'range' }, { tagName: 'INPUT', type: 'checkbox' }, { tagName: 'BUTTON' }].map(typed)).toEqual([false, false, false]);
});

test('Esc closes the layers last to first, then ends the detour; lost releases and lost fields misread no press', () => {
  const page = new EventTarget();
  Object.assign(globalThis, { window: page });
  const did: string[] = [];
  const log = (what: string) => () => void did.push(what);
  const act = new Proxy({}, { get: (_, action: string) => log(action) }) as Parameters<typeof listenForKeys>[1];
  const stop = listenForKeys(() => ({ show: true, detour: true }), act);
  const press = (key: string, repeat = false, target: object = page) => {
    const ev = Object.assign(new Event('keydown'), { key, code: key, repeat });
    page.dispatchEvent(Object.defineProperty(ev, 'target', { value: target }));
  };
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
  press('F7', true);
  page.dispatchEvent(new Event('blur'));
  press('F7', true);
  expect(did).toEqual(['stageWindow', 'stageWindow']);

  did.length = 0;
  press('a', false, { tagName: 'INPUT', type: 'text' });
  press(' '); // the field went away mid-name
  page.dispatchEvent(new Event('pointerdown'));
  press(' ');
  expect(did).toEqual(['next']);
  stop();
});
