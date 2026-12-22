import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Series } from '@pocketop/protocol';

import { combine, draw, nearest, niceTop, runs } from './series.ts';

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

test('a line breaks where data is missing', () => {
  const points = [0, 10, 20, 90, 100].map((time) => point(time, 1));
  assert.deepEqual(
    runs(points).map((run) => run.map(({ time }) => time)),
    [
      [0, 10, 20],
      [90, 100],
    ],
  );
  assert.deepEqual(runs([]), []);
});

test('draws within the box', () => {
  const box = { width: 100, height: 50, range: { from: 0, to: 100 }, top: 10 };
  const { line, area, peaks } = draw([point(0, 0, 5), point(50, 5, 20)], box);
  assert.equal(line, 'M0 50L50 25');
  assert.equal(area, 'M0 50L0 50L50 25L50 50Z');
  assert.equal(peaks, 'M0 50L0 25L50 0L50 50Z');
  assert.equal(draw([point(20, 5)], box).line, 'M20 25h0');
});

test('the top of a chart is a round number', () => {
  assert.equal(niceTop(0, 10), 1);
  assert.equal(niceTop(37, 10), 50);
  assert.equal(niceTop(1000, 10), 1000);
  assert.equal(niceTop(300 * 1024, 1024), 500 * 1024);
  assert.equal(niceTop(3 * 1024 ** 2, 1024), 5 * 1024 ** 2);
});

test('finds the point that was tapped', () => {
  const points = [0, 10, 20].map((time) => point(time, 1));
  assert.equal(nearest(points, 14)?.time, 10);
  assert.equal(nearest([], 14), null);
});
