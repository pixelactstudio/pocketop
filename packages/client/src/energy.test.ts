import assert from 'node:assert/strict';
import { test } from 'node:test';

import { energyBars, wattsByPart } from './energy.ts';
import type { Live } from './live.ts';

test('a day has one bar an hour, up to the end of the running one', () => {
  const now = new Date(2026, 4, 20, 14, 40).getTime();
  const day = energyBars('Day', now);
  assert.equal(day.from, new Date(2026, 4, 19, 15).getTime());
  assert.equal(day.end, new Date(2026, 4, 20, 15).getTime());
  assert.equal(day.start(now), new Date(2026, 4, 20, 14).getTime());
});

test('a year has the twelve months up to this one', () => {
  const year = energyBars('Year', new Date(2026, 1, 3).getTime());
  assert.equal(year.from, new Date(2025, 2, 1).getTime());
  assert.equal(year.end, new Date(2026, 2, 1).getTime());
});

test('only what is measured has watts', () => {
  const live = { cpu: null, gpus: [{ watts: null }, { watts: 30 }, { watts: 12 }] } as unknown as Live;
  assert.deepEqual(wattsByPart(live), [null, 42]);
});
