import assert from 'node:assert/strict';
import { test } from 'node:test';

import { barsOf } from './bars.ts';

const minute = (time: number, lines: number, warnings = 0, errors = 0) => ({ time, lines, warnings, errors });

test('adds the minutes of a bar, shows empty ones and leaves out what is outside', () => {
  const minutes = [minute(-60_000, 9), minute(0, 3, 1, 1), minute(60_000, 2), minute(240_000, 9)];
  assert.deepEqual(barsOf(minutes, 0, 240_000, 120_000, 'all'), [
    { time: 0, value: 5, errors: 1 },
    { time: 120_000, value: 0, errors: 0 },
  ]);
  assert.equal(barsOf(minutes, 0, 120_000, 120_000, 'warning')[0]!.value, 2);
  assert.equal(barsOf(minutes, 0, 120_000, 120_000, 'critical')[0]!.value, 1);
});
