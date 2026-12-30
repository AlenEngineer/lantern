import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, spyOn, test } from 'bun:test';
import { follow, ipc } from './ipc';

/** What a stage shows when push 2 is sent before it listens, then `pushes`. */
async function shown(pushes: number[], listens = true): Promise<number[]> {
  const page = { crypto } as unknown as Window & typeof globalThis;
  Object.assign(globalThis, { window: page });
  let sent = 1;
  let push = (_: number) => {};
  mockIPC(async (cmd, args) => {
    if (cmd === 'get_stage') return { seq: sent };
    await Bun.sleep(1);
    sent = 2;
    if (!listens) throw 'refused';
    const { handler } = args as { handler: number };
    push = (seq) => (page as any).__TAURI_INTERNALS__.runCallback(handler, { payload: { seq } });
    return handler;
  });
  const seen: number[] = [];
  await follow('stage', ipc.getStage, (s) => seen.push(s.seq), console.error).catch(() => {});
  await Bun.sleep(1);
  pushes.forEach((seq) => push(seq));
  return seen;
}

test('a window shows what changed as it opened, then only what is newer', async () => {
  expect(await shown([3, 5, 4, 5, 6])).toEqual([2, 3, 5, 6]);
});

test('a window that cannot listen still shows what it asks for', async () => {
  const warn = spyOn(console, 'warn').mockImplementation(() => {});
  expect(await shown([], false)).toEqual([2]);
  warn.mockRestore();
});
