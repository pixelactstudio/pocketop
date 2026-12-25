import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Series } from '@pocketop/protocol';

import { combine, niceTop } from './series.ts';

const point = (time: number, average: number, peak = average) => ({ time, average, peak });
const series = (label: string, points: Series['points']): Series => ({ metric: 'network.down_rate', label, points });

test('combines interfaces even when one was not always there', () => {
  const two = [
    series('eth0', [point(10, 1), point(20, 2, 4)]),
    series('wlan0', [point(0, 5), point(20, 3, 3)]),
  ];
  assert.deepEqual(combine(two, 'sum'), [point(0, 5), point(10, 1), point(20, 5, 7)]);
  assert.deepEqual(combine(two, 'max').at(-1), point(20, 3, 4));
  assert.deepEqual(two[0]!.points[1], point(20, 2, 4), 'does not change what the machine sent');
  assert.deepEqual(combine([], 'sum'), []);
});

test('the top of a chart is a round number', () => {
  assert.equal(niceTop(0, 10), 1);
  assert.equal(niceTop(37, 10), 50);
  assert.equal(niceTop(1000, 10), 1000);
  assert.equal(niceTop(300 * 1024, 1024), 500 * 1024);
  assert.equal(niceTop(3 * 1024 ** 2, 1024), 5 * 1024 ** 2);
});
