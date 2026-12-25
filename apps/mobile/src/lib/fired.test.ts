import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { HistoryQuery, Metric, Series } from '@pocketop/protocol';

import { testsOf, type Test } from './condition.ts';
import { inSteps, metricsOf, MINUTE, tracksOf, wouldHaveFired } from './fired.ts';

const above: Test[] = [{ what: 'cpu.used_percent', compare: '>', limit: 90 }];
const series = (metric: Metric, values: number[], label = ''): Series => ({
  metric,
  label,
  points: values.map((average, index) => ({ time: index * MINUTE, average, peak: average })),
});
/** `1` is above the limit, `.` below. */
const track = (text: string, times = [...text].map((_, index) => index * MINUTE)) => [
  { name: '', times, values: [[...text].map((sign) => (sign === '1' ? 95 : 10))] },
];
const minutes = (text: string, lasting: number) =>
  wouldHaveFired(track(text), above, lasting * MINUTE).map(({ from, to }) => [from / MINUTE, to / MINUTE]);

test('it has to hold for the whole time', () => {
  assert.deepEqual(minutes('..111..', 4), []);
  assert.deepEqual(minutes('..1111.....', 4), [[2, 10]]);
  assert.deepEqual(minutes('.1.1..', 0), [[1, 3], [3, 5]], 'even for a moment');
});

test('a dip shorter than a tenth does not start it over', () => {
  const ten = '1'.repeat(5);
  assert.equal(minutes(`${ten}.${ten}${ten}`, 10).length, 1);
  assert.equal(minutes(`${ten}..${ten}`, 10).length, 0);
});

test('a value that hovers around the limit is one alert', () => {
  assert.deepEqual(minutes('11111..11...1......', 5), [[0, 18]]);
  assert.deepEqual(minutes('11111.....11111', 5), [[0, 10], [10, 15]]);
  assert.equal(wouldHaveFired(track('111'), above, 0)[0]!.isOver, false);
});

test('standby starts it over, and does not end an alert', () => {
  const times = [0, 1, 2, 500, 501, 502].map((minute) => minute * MINUTE);
  assert.deepEqual(wouldHaveFired(track('111111', times), above, 5 * MINUTE), []);
  assert.equal(wouldHaveFired(track('111111', times), above, 2 * MINUTE).length, 1);
});

test('all parts must hold for the same thing', () => {
  const condition = testsOf('disk.used_percent > 90 and disk.free_bytes < 10')!;
  const tracks = tracksOf(condition, ['/boot'], [
    series('disk.used_percent', [95, 95], '/'),
    series('disk.used_percent', [95, 95], '/data'),
    series('disk.used_percent', [99, 99], '/boot'),
    series('disk.free_bytes', [50, 50], '/'),
    series('disk.free_bytes', [50, 5], '/data'),
    series('disk.free_bytes', [1, 1], '/boot'),
  ]);
  assert.deepEqual(tracks.map(({ name }) => name), ['/', '/data']);
  const fired = wouldHaveFired(tracks, condition.tests, 0);
  assert.deepEqual(fired.map(({ name, from }) => [name, from]), [['/data', MINUTE]]);
});

test('knows what the history has no numbers for', () => {
  assert.deepEqual(metricsOf(testsOf('gpu.celsius > 95 and gpu.celsius < 120')!), ['gpu.celsius']);
  assert.equal(metricsOf(testsOf('process.cpu_percent > 300')!), null);
  assert.equal(metricsOf(testsOf('service failed')!), null);
});

test('a week in minutes comes in pieces that fit together', async () => {
  const asked: HistoryQuery[] = [];
  const history = async (query: HistoryQuery) => {
    asked.push(query);
    const { from, to } = query.range;
    // What query.rs does: the step that these points give.
    const step = Math.floor((to - from + query.points - 2) / (query.points - 1));
    const points = [];
    for (let time = from; time < to; time += step) points.push({ time, average: 1, peak: 1 });
    return [{ metric: 'cpu.load' as const, label: '', points }];
  };
  const to = 20_000 * MINUTE + 30_000;
  const [one] = await inSteps(history, ['cpu.load'], { from: to - 7 * 1440 * MINUTE, to }, MINUTE);
  assert.ok(asked.length <= 21 && asked.every(({ points }) => points <= 500));
  assert.equal(one!.points.length, 10_081);
  assert.ok(one!.points.every(({ time }, index, all) => index === 0 || time - all[index - 1]!.time === MINUTE));
});

test('is fast enough to follow a finger', () => {
  const values = Array.from({ length: 10_080 }, (_, index) => 50 + 50 * Math.sin(index / 50));
  const condition = testsOf('cpu.used_percent > 90')!;
  const tracks = tracksOf(condition, [], [series('cpu.used_percent', values)]);
  const start = performance.now();
  for (let limit = 0; limit < 100; limit++) wouldHaveFired(tracks, [{ ...above[0]!, limit }], 10 * MINUTE);
  assert.ok(performance.now() - start < 1000, 'a hundred steps');
});
