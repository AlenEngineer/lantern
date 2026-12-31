import { expect, test } from 'bun:test';
import type { Scene } from '../lib/types';
import { drawn } from './scene';
import { openYouTube } from './youtube';

const PAGE = 'http://localhost:4000/yt/token/jNQXAC9IVRw';

test.each([
  ['video', PAGE, 'youtube'],
  ['video', 'http://127.0.0.1:4000/m/token/1', 'video'],
  ['video', 'https://example.org/yt/clip.mp4', 'video'],
  ['web', 'https://example.org/photo?id=7', 'picture'],
])('a %s at %s is drawn as %s', (kind, src, want) => {
  const scene = { src, resource: { id: 'link:x', kind }, media: { type: 'timed' } };
  expect(drawn(scene as unknown as Scene)).toBe(want as ReturnType<typeof drawn>);
});

test('only the player page is listened to, until it fails', () => {
  const hearing = new Set<(e: unknown) => void>();
  Object.assign(globalThis, {
    window: { addEventListener: (_: string, f: () => void) => hearing.add(f), removeEventListener: (_: string, f: () => void) => hearing.delete(f) },
    location: { origin: 'tauri://localhost' },
  });
  const contentWindow = { postMessage() {} };
  const heard: string[] = [];
  const frame = { contentWindow } as unknown as HTMLIFrameElement;
  openYouTube(frame, PAGE, (yt, what) => heard.push(`${what} ${yt.how.duration}`), (reason) => heard.push(reason));
  const say = (source: unknown, origin: string, data: unknown) => hearing.forEach((f) => f({ source, origin, data }));
  say({}, 'http://localhost:4000', { type: 'failed', reason: 'another window' });
  say(contentWindow, 'https://www.youtube.com', { type: 'failed', reason: 'another origin' });
  say(contentWindow, 'http://localhost:4000', { type: 'ready', state: 5, seconds: 0, duration: 19 });
  say(contentWindow, 'http://localhost:4000', { type: 'failed', reason: 'refused' });
  say(contentWindow, 'http://localhost:4000', { type: 'ready', state: 5, seconds: 0, duration: 20 });
  expect(heard).toEqual(['ready 19', 'refused']);
});
