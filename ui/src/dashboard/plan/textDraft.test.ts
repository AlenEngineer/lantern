import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, test } from 'bun:test';
import { beforeLeavingPlan, ipc } from '../../lib/ipc';

// Bun runs the draft without Svelte's compiler: its state is a plain value.
Object.assign(globalThis, { $state: (v: unknown) => v, window: { crypto } });
const { TextDraft } = await import('./textDraft.svelte');

const leaving: [string, () => Promise<unknown>][] = [
  ['show,plan', () => Promise.all([ipc.setMode('show'), ipc.setMode('plan')])],
  ['open_plan', () => ipc.openPlan('b')],
  ['new_plan', () => ipc.newPlan('B')],
];
test.each(leaving)('%s waits for the words on their way, those just typed and those typed meanwhile', async (sent, leave) => {
  const log: string[] = [];
  mockIPC(async (cmd, { text, mode }: any) => {
    log.push(text ?? mode ?? cmd);
    await Bun.sleep(20 / log.length); // the first save is answered last
    if (text) log.push(`${text} saved`);
  });
  const draft = new TextDraft();
  beforeLeavingPlan({ save: () => [draft.flush()] });
  draft.follow({ id: 1, textBody: '' } as any);
  draft.edit('one');
  draft.flush();
  draft.edit('two');
  const left = leave();
  await Bun.sleep(0);
  draft.edit('three');
  await left;
  expect(log.join()).toBe(`one,two,two saved,one saved,three,three saved,${sent}`);
});

test('going to Plan waits its turn, and leaves what is being typed alone', async () => {
  const log: string[] = [];
  mockIPC((_, { mode }: any) => void log.push(mode));
  beforeLeavingPlan({ save: () => (log.push('save'), []) });
  await Promise.all([ipc.setMode('show'), ipc.setMode('plan')]);
  expect(log.join()).toBe('save,show,plan');
});
