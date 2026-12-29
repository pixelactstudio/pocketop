import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { ProcessUsage } from '@pocketop/protocol';

import { asProcesses, inColors, levelOf, opensAt, shifted, stepsOf, windowOf } from './past.ts';

const DAY = 86_400_000;
const now = new Date(2026, 11, 23, 8, 14).getTime();

test('the stretch of time, and going earlier and later', () => {
  assert.deepEqual(windowOf('Day', null, now), { from: now - DAY, to: now });
  assert.equal(shifted('Week', null, -1, now), now - 7 * DAY);
  assert.equal(shifted('Week', now - 7 * DAY, 1, now), null, 'it follows now again');
  assert.equal(shifted('Day', null, 1, now), null);
});

test('a link to a moment opens at it', () => {
  assert.equal(opensAt(now - 3_600_000, now), null);
  assert.equal(opensAt(new Date(2026, 7, 25, 14, 30).getTime(), now), new Date(2026, 7, 26).getTime());
});

test('recorded amounts become the values of a moment', () => {
  const used: ProcessUsage = {
    pid: 7,
    started: 1,
    parent: null,
    name: 'ffmpeg',
    command: 'ffmpeg',
    user: 'jellyfin',
    service: null,
    container: 'jellyfin',
    cpuMs: 60_000,
    memory: 5,
    readBytes: 3000,
    writtenBytes: 0,
    downBytes: 0,
    upBytes: 600,
  };
  const [one] = asProcesses({ range: { from: 0, to: 30_000 }, exact: true, processes: [used] });
  assert.deepEqual([one!.cpu, one!.readRate, one!.upRate, one!.memory], [200, 100, 20, 5]);
});

test('the words of two lines get their colours', () => {
  assert.deepEqual(inColors('8.4 down, 1.9 MB/s up', ['down', 'up']), [
    '8.4 ',
    ['down', 'accent'],
    ', 1.9 MB/s ',
    ['up', 'accentSecond'],
    '',
  ]);
});

test('the steps of a year rise, also when all days are alike', () => {
  assert.deepEqual(stepsOf([10, 20, 30, 40, 50]), [20, 30, 40, 50]);
  const same = stepsOf([7, 7, 7]);
  assert.ok(same.every((step, at) => at === 0 || step > same[at - 1]!), same.join());
  assert.deepEqual([3, 20, 55].map((value) => levelOf(value, [10, 15, 20, 30])), [1, 4, 5]);
});
