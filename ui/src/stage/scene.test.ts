import { expect, test } from 'bun:test';
import type { ResourceRef, Scene } from '../lib/types';
import { drawnSecond, pictureFailed } from './scene';

test.each([
  ['web', 0, /^not a picture, or it didn't load$/],
  ['image', 0, /^couldn't load the picture$/],
  ['document', 1, /^couldn't load the page$/],
  ['document', 3, null],
] as const)('a %s of %d pages whose picture fails is reported as %p', (kind, pages, want) => {
  const report = pictureFailed({ resource: { kind }, frames: Array(pages).fill({}) } as unknown as Scene);
  if (want) expect(report).toEqual({ type: 'failed', reason: expect.stringMatching(want) });
  else expect(report).toBeNull();
});

test('a second item is tried as a picture, and named when it fails', () => {
  const second = { kind: 'web', title: 'example.org', src: 'https://example.org/' } as ResourceRef;
  expect(drawnSecond(second, null)).toEqual({ picture: second.src! });
  expect(drawnSecond(second, second.src!)).toEqual({ text: 'example.org', reference: null });
});
