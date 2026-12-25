import assert from 'node:assert/strict';
import test from 'node:test';

import { inSteps, nearest, over, passes, paths, runs, stack } from './path.ts';

test('a gap or a missing value splits the line', () => {
  assert.deepEqual(runs([0, 1, 2, 10, 11], [1, 1, 1, 1, 1], 2.5), [[0, 1, 2], [3, 4]]);
  assert.deepEqual(runs([0, 1, 2], [1, null, 1], 2.5), [[0], [2]]);
  assert.equal(paths([0, 1], [0, 10], [5, 6], 100).line, 'M0 5L10 6');
  assert.equal(paths([0], [3], [4], 100).line, 'M3 4h0');
});

test('layers add up from the rest at the foot', () => {
  assert.deepEqual(stack([[5], [3], [1]]), [[9], [4], [1]]);
  assert.deepEqual(stack([[5], [null]]), [[null], [null]]);
});

test('nearest picks the closer neighbour, also outside of the list', () => {
  assert.equal(nearest([0, 10, 20], 4), 0);
  assert.equal(nearest([0, 10, 20], 6), 1);
  assert.equal(nearest([0, 10, 20], -5), 0);
  assert.equal(nearest([0, 10, 20], 99), 2);
});

test('over finds where the curve is past the limit', () => {
  // Heights on a screen: smaller is higher. The limit lies at 50.
  const found = over([0, 10, 20, 30], [100, 0, 0, 100], 50, false);
  assert.deepEqual(found.spans, [[5, 25]]);
  assert.equal(found.area, 'M5 50L10 0L20 0L25 50Z');
  assert.deepEqual(over([0, 10], [0, 0], 50, false).spans, [[0, 10]]);
  assert.deepEqual(over([0, 10], [100, 100], 50, false).spans, []);
  assert.deepEqual(over([0, 10], [100, 0], 50, true).spans, [[0, 5]]);
});

test('a line through the place of a word', () => {
  const xs = [0, 50, 100];
  const box = [60, 90] as const;
  assert.equal(passes(xs, [80, 80, 80], box, [70, 90]), true);
  assert.equal(passes(xs, [80, 100, 40], box, [60, 70]), true, 'on its way from one value to the next');
  assert.equal(passes(xs, [80, 10, 10], box, [60, 90]), false, 'left of the word');
  assert.equal(passes(xs, [80, null, 80], box, [70, 90]), false);
});

test('steps come one after the other, and end when told', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  let now = 0;
  t.mock.method(performance, 'now', () => now);
  const run = (ms: number) => {
    for (let i = 0; i < ms; i++) {
      now++;
      t.mock.timers.tick(1);
    }
  };
  const seen: number[] = [];
  inSteps(4, 100, (step) => seen.push(step));
  run(24);
  assert.deepEqual(seen, []);
  run(1);
  assert.deepEqual(seen, [1]);
  run(1000);
  assert.deepEqual(seen, [1, 2, 3, 4]);

  const cut: number[] = [];
  const stop = inSteps(4, 100, (step) => cut.push(step));
  run(60);
  stop();
  run(1000);
  assert.deepEqual(cut, [1, 2]);
});
