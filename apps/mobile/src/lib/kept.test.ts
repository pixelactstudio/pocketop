import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Kept } from './kept.ts';

const pages = (...keys: string[]) => ({ routes: keys.map((key) => ({ key })) });
const first = () => 'first';

test('a value is given back once, and only after a restart', () => {
  const kept = new Kept<ReturnType<typeof pages>>();
  kept.start(false);
  kept.keep('a filter', 'Failed');
  assert.equal(kept.value('a filter', first), 'first');

  kept.start(true);
  assert.equal(kept.value('a filter', first), 'Failed');
  kept.keep('a filter', 'Failed');
  assert.equal(kept.value('a filter', first), 'first');

  kept.start(false);
  assert.equal(kept.value('a filter', first), 'first');
});

test('the pages come back once, and a link wins over them', () => {
  const kept = new Kept<ReturnType<typeof pages>>();
  kept.start(false);
  kept.show(pages('a', 'b'), 0);
  kept.start(true);
  assert.deepEqual(kept.takePages(0), pages('a', 'b'));
  assert.equal(kept.takePages(0), undefined);

  // Native counted a link that JavaScript has not heard of.
  kept.show(pages('a'), 0);
  kept.start(true);
  assert.equal(kept.takePages(1), undefined);

  // JavaScript heard of it before anything opened.
  kept.show(pages('a'), 1);
  kept.start(true);
  kept.linked();
  assert.equal(kept.takePages(1), undefined);

  kept.show(pages('a'), 1);
  kept.start(false);
  assert.equal(kept.takePages(1), undefined);
});

test('what belonged to a closed page goes', () => {
  const kept = new Kept<{ routes: { key: string; state?: ReturnType<typeof pages> }[] }>();
  kept.start(false);
  kept.keep('tab rule:Disk almost full', 'typed');
  kept.keep('gone filter', 'Failed');
  kept.show({ routes: [{ key: 'machine', state: pages('tab') }] }, 0);
  kept.start(true);
  assert.equal(kept.value('tab rule:Disk almost full', first), 'typed');
  assert.equal(kept.value('gone filter', first), 'first');

  kept.forget('tab rule:Disk almost full');
  assert.equal(kept.value('tab rule:Disk almost full', first), 'first');
});
