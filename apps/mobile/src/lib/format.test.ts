import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ago, bytes, cpuTime, duration, percentage } from './format.ts';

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
