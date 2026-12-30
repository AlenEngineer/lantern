import { expect, test } from 'bun:test';
import { newest } from './ipc';

test('a push that arrives after a newer one is dropped', () => {
  const taken: string[] = [];
  const take = newest<{ slide: string }>((s) => taken.push(s.slide));
  take({ seq: 1, slide: 'one' });
  take({ seq: 3, slide: 'three' });
  take({ seq: 2, slide: 'two' });
  take({ seq: 3, slide: 'three again' });
  take({ seq: 4, slide: 'four' });
  expect(taken).toEqual(['one', 'three', 'four']);
});
