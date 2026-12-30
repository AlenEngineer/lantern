import { expect, test } from 'bun:test';
import type { Scene } from '../lib/types';
import { drawn, youtubeId, type Drawn } from './scene';

const PLAYER = 'https://www.youtube-nocookie.com/embed/Hc-8A7NA-Uk?enablejsapi=1&playsinline=1';

// A video's resource id and src as the app sends them, how it is drawn, and the id YouTube's
// player gets. A pasted youtu.be link arrives as the watch link does.
const cases: [id: string, src: string, how: Drawn, video: string | null][] = [
  ['youtube:https://www.youtube.com/watch?v=Hc-8A7NA-Uk', PLAYER, 'youtube', 'Hc-8A7NA-Uk'],
  ['link:https://www.youtube.com/watch?v=Hc-8A7NA-Uk', PLAYER, 'youtube', 'Hc-8A7NA-Uk'],
  ['link:https://example.org/clip.mp4', 'https://example.org/clip.mp4', 'video', null],
  ['local:/home/ana/clip.mp4', 'http://127.0.0.1:4000/token/m/1', 'video', null],
];

test.each(cases)('%s from %s is drawn as %s, video id %s', (id, src, how, video) => {
  const scene = { resource: { id, kind: 'video' }, src, media: { type: 'timed' } } as unknown as Scene;
  expect([drawn(scene), youtubeId(scene)]).toEqual([how, video]);
});
