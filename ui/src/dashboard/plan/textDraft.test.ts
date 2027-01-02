import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, test } from 'bun:test';
import { beforeLeavingPlan, ipc } from '../../lib/ipc';

// Bun runs the draft without Svelte's compiler: its state is a plain value.
Object.assign(globalThis, { $state: (v: unknown) => v, window: { crypto } });
const { TextDraft } = await import('./textDraft.svelte');

const leaving = { set_mode: () => ipc.setMode('show'), open_plan: () => ipc.openPlan('b'), new_plan: () => ipc.newPlan('B') };
test.each(Object.entries(leaving))('%s waits for the words on their way and those just typed', async (command, leave) => {
  const log: string[] = [];
  mockIPC(async (cmd, { text }: any) => {
    log.push(text ?? cmd);
    await Bun.sleep(20 / log.length); // the first save is answered last
    if (text) log.push(`${text} saved`);
  });
  const draft = new TextDraft();
  beforeLeavingPlan(() => draft.flush());
  draft.follow({ id: 1, textBody: '' } as any);
  draft.edit('one');
  draft.flush();
  draft.edit('two');
  await leave();
  expect(log).toEqual(['one', 'two', 'two saved', 'one saved', command]);
});
