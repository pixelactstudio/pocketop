import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Point, Series } from '@pocketop/protocol';

import { batteryEnd, batteryLine, batterySince, batteryTimes } from './battery.ts';
import { averagePerDay, ENERGY_STEP, hourOf, kwh, kwhByPart, kwhPer, monthOf } from './energy.ts';
import { midnight } from './format.ts';
import { averageOf, busiestMoments, daysOf, factsOf, highestToday, nearestToLimit, summary } from './range.ts';

const HOUR = 3_600_000;
const at = (month: number, day: number, hour = 0) => new Date(2026, month - 1, day, hour).getTime();
const point = (time: number, average: number, peak = average): Point => ({ time, average, peak });

test('averages and peaks', () => {
  assert.deepEqual(summary([point(1, 10, 20), point(2, 30, 92), point(3, 20, 92)]), { average: 20, peak: 92, at: 2 });
  assert.equal(summary([]), null);
  const night = [point(at(12, 22, 23), 99), point(at(12, 23, 3), 50, 92)];
  assert.deepEqual(highestToday(night, at(12, 23, 8)), { average: 50, peak: 92, at: at(12, 23, 3) });
});

test('busiest moments: only the higher direction', () => {
  assert.deepEqual(
    busiestMoments({ cpu: [point(1, 5, 92)], received: [point(2, 1, 9)], sent: [point(3, 1, 42)], read: [point(4, 0)] }),
    [
      { what: 'cpu', value: 92, time: 1 },
      { what: 'sent', value: 42, time: 3 },
    ],
  );
});

test('the sensor that came nearest to its limit', () => {
  const sensor = (label: string, celsius: number, critical: number | null) => ({ label, celsius, critical });
  const recorded: Series[] = [{ metric: 'temperature.celsius', label: 'SSD', points: [point(7, 50, 79)] }];
  const found = nearestToLimit([sensor('CPU', 61, 95), sensor('Case', 90, null), sensor('SSD', 47, 82)], recorded);
  assert.deepEqual(
    found.map(({ label, highest, left, at }) => [label, highest, left, at]),
    [
      ['SSD', 79, 3, 7],
      ['CPU', 61, 34, null],
      ['Case', 90, null, null],
    ],
  );
});

test('the days of a year', () => {
  const now = at(5, 10, 8);
  // Nothing before 28 April, and nothing from 2 to 4 May.
  const hours = (month: number, day: number, value: number) =>
    Array.from({ length: 12 }, (_, index) => point(at(month, day, index * 2), value));
  const points = [
    ...hours(4, 28, 1), ...hours(4, 29, 61), ...hours(4, 30, 20), ...hours(5, 1, 6),
    ...hours(5, 5, 7), ...hours(5, 6, 8), ...hours(5, 7, 8), ...hours(5, 8, 8), ...hours(5, 9, 8),
    point(at(5, 10, 0), 0.5),
  ];
  const days = daysOf(points, { from: at(4, 1), to: now }, 'average');
  assert.equal(days.length, 40);
  assert.equal(days[0]!.value, null);
  const { busiest, quietest, off } = factsOf(days, now);
  assert.deepEqual([busiest?.time, busiest?.value], [at(4, 29), 61]);
  assert.deepEqual([quietest?.time, quietest?.value], [at(5, 1), 6], 'neither the first day nor today');
  assert.deepEqual(off, [{ from: at(5, 2), to: at(5, 4) }]);
  assert.equal(averageOf(days.filter(({ time }) => time < at(5, 1)))!.toFixed(1), '27.3');
  assert.equal(daysOf(hours(5, 1, 10), { from: at(5, 1), to: at(5, 2) }, 'sum')[0]!.value, 10 * 86_400);
  assert.deepEqual(factsOf([], now), { busiest: null, quietest: null, off: [] });
});

test('kWh from watts', () => {
  const now = at(12, 23, 8);
  const day = Array.from({ length: 32 }, (_, index) => point(midnight(now) + index * ENERGY_STEP, 100));
  assert.equal(kwh(day, ENERGY_STEP, now).toFixed(6), '0.800000');
  assert.equal(kwh([point(now - 1.8e6, 1000)], HOUR, now), 0.5, 'the hour is not over');
  const cpu: Series = { metric: 'cpu.watts', label: '', points: day };
  const gpu: Series = { metric: 'gpu.watts', label: 'A', points: day.slice(0, 16) };
  const parts = kwhByPart([cpu, gpu, { ...gpu, label: 'B' }], ENERGY_STEP, now);
  assert.deepEqual([parts.processor, parts.graphics, parts.total].map((value) => value?.toFixed(1)), ['0.8', '0.8', '1.6']);
  assert.deepEqual(kwhByPart([], ENERGY_STEP, now), { processor: null, graphics: null, total: null });
  const hours = kwhPer(day, ENERGY_STEP, now, hourOf);
  assert.deepEqual([hours.length, hours[3]!.time, hours[3]!.kwh.toFixed(2)], [8, at(12, 23, 3), '0.10']);
  assert.equal(monthOf(now), at(12, 1));
  assert.equal(averagePerDay(10, at(12, 1), at(12, 6)), 2);
});

test('where the battery ends', () => {
  const battery = { percent: 64, state: 'discharging' as const, watts: 11.4, secondsLeft: 12_000, health: null, cycles: null };
  assert.deepEqual(batteryLine(battery, 1000), [
    { time: 1000, value: 64 },
    { time: 12_001_000, value: 0 },
  ]);
  assert.equal(batteryLine({ ...battery, state: 'charging' }, 0)[1]!.value, 100);
  assert.equal(batteryEnd({ ...battery, state: 'full' }, 0), null);
  assert.equal(batteryEnd({ ...battery, secondsLeft: null }, 0), null);
});

test('how long it ran on battery', () => {
  const discharging = [0, 0, 1, 1, 0, 0.5, 1].map((value, index) => point(index, value));
  assert.equal(batterySince(discharging, true), 5);
  assert.equal(batterySince(discharging, false), null, 'it runs down now');
  assert.equal(batterySince(discharging.slice(2, 4), true), null, 'it began earlier');
  const percent = [100, 100, 90, 80, 85, 85, 80].map((value, index) => point(index, value));
  assert.deepEqual(batteryTimes(discharging, percent, 10), { onBattery: 35, charging: 15 });
});
