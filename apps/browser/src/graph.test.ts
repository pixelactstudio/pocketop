import assert from 'node:assert/strict';
import test from 'node:test';

import { broken, nearest, paths, snap, ticks } from './graph.ts';

test('a line breaks where there is no value, and its area closes to the floor', () => {
  const { line, area } = paths([[0, 1], [10, 2], [20, null], [30, 3]], 100);
  assert.equal(line, 'M0.00 1.00L10.00 2.00M30.00 3.00');
  assert.equal(area, 'M0.00 1.00L10.00 2.00L10.00 100L0.00 100ZM30.00 3.00L30.00 100L30.00 100Z');
});

test('records that are far apart have a hole between them', () => {
  const points = [{ time: 0, value: 1 }, { time: 10, value: 2 }, { time: 100, value: 3 }];
  assert.deepEqual(broken(points, 10).map(({ value }) => value), [1, 2, null, 3]);
});

test('a time snaps to a step, to now at the end, and finds only a value that is near', () => {
  assert.equal(snap(0.52, 1000, 1000, 100), 500);
  assert.equal(snap(0.98, 1000, 1000, 100), 1000);
  assert.equal(snap(-1, 1000, 1000, 100), 0);
  const points = [{ time: 100 }, { time: 200 }];
  assert.equal(nearest(points, 190, 50)?.time, 200);
  assert.equal(nearest(points, 400, 50), null);
});

test('the times of an axis are whole hours of this computer, and leave room for "Now"', () => {
  const to = new Date(2026, 5, 10, 14, 20).getTime();
  const found = ticks('24h', to, 600).map(({ time }) => new Date(time));
  assert.ok(found.length >= 3);
  for (const at of found) assert.equal(at.getMinutes() + (at.getHours() % 3), 0);
  for (const { share } of ticks('24h', to, 600)) assert.ok(share * 600 >= 20 && (1 - share) * 600 >= 48);
});
