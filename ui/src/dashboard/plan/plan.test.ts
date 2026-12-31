import { expect, test } from 'bun:test';
import type { Step } from '../../lib/types';
import { stepScene } from './plan';

const LOOPBACK = 'http://127.0.0.1:4000/token/m/1';

// A step's resource, and what the editing monitor loads for it.
const cases: [id: string, kind: string, src: string | null, want: string | null][] = [
  ['local:/home/ana/cruz.jpg', 'image', LOOPBACK, LOOPBACK],
  ['brave:cruz', 'image', 'https://example.org/cruz.jpg', 'https://example.org/cruz.jpg'],
  ['link:https://example.org/photo?id=7', 'web', 'https://example.org/photo?id=7', 'https://example.org/photo?id=7'],
  ['link:https://example.org/clip.mp4', 'video', 'https://example.org/clip.mp4', 'https://example.org/clip.mp4'],
];

test.each(cases)('the preview of %s (%s, src %s) loads %s', (id, kind, src, want) => {
  const step = { id: 1, title: 'Cruz', kind, textBody: null, clock: null, resource: { id, title: 'Cruz', kind, facts: kind, src } };
  expect(stepScene(step as unknown as Step).src).toBe(want);
});
