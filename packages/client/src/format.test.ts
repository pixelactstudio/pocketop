import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  ago,
  bytes,
  capacity,
  cores,
  count,
  cpuHours,
  cpuTime,
  dates,
  day,
  degrees,
  diskUse,
  duration,
  energy,
  free,
  heat,
  listed,
  money,
  offsetName,
  partOf,
  percentage,
  period,
  periodMs,
  share,
  shareExactly,
  since,
  size,
  sizeParts,
  span,
  speed,
  speeds,
  when,
} from './format.ts';

test('sizes have at most three digits', () => {
  for (const [size, text] of [
    [0, '0 B'],
    [999, '999 B'],
    [1000, '1.0 K'],
    [1536, '1.5 K'],
    [102_400, '100 K'],
    [12_025_908_428, '11.2 G'],
    [700 * 1024 ** 3, '700 G'],
  ] as const) {
    assert.equal(bytes(size), text);
  }
});

test('durations show the two largest units', () => {
  assert.equal(duration(5), '0m 05s');
  assert.equal(duration(3600 * 4 + 60 * 12), '4h 12m');
  assert.equal(duration(86_400 * 3 + 3600 * 4), '3d 4h');
  assert.equal(cpuTime(850), '850 ms');
  assert.equal(cpuTime(12_400), '12.4 s');
  assert.equal(cpuTime(3_600_000), '1h 00m');
});

test('small percentages keep a digit', () => {
  assert.deepEqual([0, 0.4, 9.94, 9.96, 100].map(percentage), ['0 %', '0.4 %', '9.9 %', '10 %', '100 %']);
});

test('says how long ago', () => {
  const now = Date.UTC(2026, 0, 10);
  const before = (seconds: number) => ago(now - seconds * 1000, now);
  assert.equal(before(-5), 'just now');
  assert.equal(before(300), '5 min ago');
  assert.equal(before(7200), '2 h ago');
  assert.equal(before(86_400), 'yesterday');
  assert.equal(before(86_400 * 3), '3 days ago');
});

const [MB, GB, TB] = [1024 ** 2, 1024 ** 3, 1024 ** 4];
const each = <T>(write: (value: T) => string, cases: [T, string][]) => {
  for (const [value, text] of cases) assert.equal(write(value), text);
};

test('sizes and speeds as in the design', () => {
  each(size, [[0, '0 B'], [18 * MB, '18 MB'], [412 * MB, '412 MB'], [39 * GB, '39.0 GB'], [260 * GB, '260 GB'], [1000 * MB, '1.0 GB']]);
  assert.deepEqual(sizeParts(39 * GB), { number: '39.0', unit: 'GB' });
  each(speed, [[0, '0 kB/s'], [38 * 1024, '38 kB/s'], [0.1 * MB, '0.1 MB/s'], [8.4 * MB, '8.4 MB/s'], [214 * MB, '214 MB/s'], [1200 * MB, '1.2 GB/s']]);
  assert.equal(speeds(0.4 * MB, 37 * MB, ['down', 'up']), '0.4 down, 37 MB/s up');
  assert.equal(diskUse(186 * MB, 52 * MB), '186 MB/s read, 52 written');
  assert.equal(diskUse(3 * MB, 0), '3.0 MB/s read');
  assert.equal(diskUse(0, 100), 'Idle');
  assert.equal(diskUse(900, 2.8 * MB), '2.8 MB/s written');
});

test('parts of a whole have one unit', () => {
  assert.equal(partOf(14.6 * TB, 16 * TB), '14.6 of 16.0 TB');
  assert.equal(partOf(7.1 * GB, 12 * GB), '7.1 of 12 GB');
  assert.equal(partOf(290 * GB, 476 * GB), '290 of 476 GB');
  assert.equal(partOf(1.2 * GB, 8 * GB), '1.2 of 8 GB');
  assert.equal(partOf(412 * MB, 500 * MB), '412 of 500 MB');
  assert.equal(free(14.6 * TB, 16 * TB), '1.4 of 16.0 TB free');
  assert.equal(capacity(7.6 * GB), '7.6 GB');
});

test('numbers', () => {
  each(cores, [[610, '6.1 cores'], [2240, '22.4 cores'], [90, '0.9 cores'], [31, '0.31 cores'], [6, '0.06 cores'], [0.3, '0.003 cores'], [0.01, '0 cores'], [100, '1.0 cores']]);
  each(share, [[91.9, '91%'], [99.99, '99%'], [0.29 * 100, '29%'], [0.5, '0.5%'], [0, '0%'], [640, '640%']]);
  each(shareExactly, [[99.51, '99.5%'], [99.998, '100%']]);
  each(count, [[1464, '1,464'], [999, '999'], [1234567, '1,234,567']]);
  each(energy, [[0.43, '0.43 kWh'], [1.6, '1.6 kWh'], [1234.5, '1,235 kWh']]);
  assert.equal(money(1234.5, '€'), '1,234.50 €');
  each(cpuHours, [[81 * 3.6e6, '81 h'], [7 * 3.6e6, '7.0 h'], [17_300 * 3.6e6, '17,300 h'], [60_000, '1 min'], [20_000, '20 s'], [0, '0 s']]);
  assert.equal(heat(61, 'C'), '61 °C');
  assert.equal(heat(61, 'F'), '142 °F');
  assert.equal(degrees(10, 'F'), '18°', 'a difference has no zero to move');
});

test('lengths of time', () => {
  const minute = 60_000;
  each(span, [[174 * minute, '2 h 54 min'], [120 * minute, '2 h'], [140 * 60 * minute, '5 d 20 h'], [52 * minute, '52 min'], [30_000, '30 s']]);
  each(period, [['10m', '10 min'], ['1d', '1 day'], ['14d', '14 days'], ['30s', '30 s'], ['soon', 'soon']]);
  assert.equal(periodMs('1.5h'), 5_400_000);
  assert.equal(periodMs('5'), null);
});

test('moments', () => {
  const at = (day: number, hour: number, minute = 0, month = 11, year = 2026) =>
    new Date(year, month, day, hour, minute).getTime();
  const now = at(23, 8, 14);
  assert.equal(when(at(23, 5, 20), now), '05:20');
  assert.equal(when(at(18, 4, 2), now), 'Fri 04:02');
  assert.equal(when(at(24, 8, 14), now), 'Thu 08:14');
  assert.equal(when(at(16, 4, 2), now), 'Wed 16 Dec 04:02', 'not the same as today');
  assert.equal(when(at(21, 14, 10, 7), now), 'Fri 21 Aug 14:10');
  assert.equal(when(at(23, 1, 0, 11, 2025), now), '23 Dec 2025 01:00');
  assert.equal(since(at(10, 3, 0, 10), now), 'since 10 Nov');
  assert.equal(since(at(22, 17, 40), now), 'since Tue 17:40');
  assert.equal(day(now), 'Wed 23 Dec');
  assert.equal(dates(at(16, 1), now), '16 to 23 Dec');
  assert.equal(dates(at(30, 1, 0, 10), at(3, 1)), '30 Nov to 3 Dec');
  assert.equal(listed(['a', 'b', 'c']), 'a, b and c');
});

test('names a disk', async () => {
  const { diskName } = await import('./format.ts');
  assert.deepEqual(['/', 'C:\\', '/srv/media'].map(diskName), ['Disk /', 'Disk C:', '/srv/media']);
});

test('names the offset of a clock from UTC', () => {
  assert.equal(offsetName(60), 'UTC+01:00');
  assert.equal(offsetName(-210), 'UTC-03:30');
  assert.equal(offsetName(0), 'UTC+00:00');
});
