import assert from 'node:assert/strict';
import { test } from 'node:test';

import { curvesOf } from '@pocketop/client/past.ts';
import type { Event, EventKind } from '@pocketop/protocol';

import { again, leadsTo, peaksOf, perStep, runningNow, sinceOpened, stepped } from './logic.ts';

const HOUR = 3_600_000;

const event = (time: number, kind: EventKind, message: string, subject = 'nginx.service', about: string | null = null): Event => ({
  time,
  kind,
  severity: 'info',
  subject,
  about,
  message,
});

test('one step earlier and later, and back to now', () => {
  assert.equal(stepped(null, -1, HOUR, 10 * HOUR), 9 * HOUR);
  assert.equal(stepped(9 * HOUR, -1, HOUR, 10 * HOUR), 8 * HOUR);
  assert.equal(stepped(9 * HOUR, 1, HOUR, 10 * HOUR), null);
});

test('the same thing with other numbers is one group, and an end is not one of its own', () => {
  const groups = again([
    event(5, 'agent', 'Nothing was recorded for 3 min: asleep', ''),
    event(4, 'service', 'nginx.service failed'),
    event(3, 'alertResolved', 'Disk /: 80% used', 'disk full', '/'),
    event(3, 'alertFiring', 'Disk /: 93% used', 'disk full', '/'),
    event(2, 'service', 'nginx.service failed'),
    event(2, 'alertFiring', 'Disk /: 91% used', 'disk full', '/'),
    event(1, 'agent', 'Nothing was recorded for 12 min: asleep', ''),
    event(1, 'service', 'nginx.service started'),
    event(0, 'service', 'nginx.service failed'),
  ]);
  assert.deepEqual(
    groups.map((group) => [group[0].kind, group.length]),
    [['service', 3], ['agent', 2], ['alertFiring', 2]],
  );
});

test('every hour has its count, also one without events', () => {
  const from = new Date(2026, 0, 5, 10, 30).getTime();
  const points = perStep([event(from, 'port', 'a'), event(from + 2 * HOUR, 'port', 'b')], { from, to: from + 2 * HOUR }, HOUR);
  assert.deepEqual(
    points.map((point) => point.average),
    [1, 0, 1],
  );
  assert.equal(new Date(points[0]!.time).getHours(), 10);
});

test('an alert leads to itself and a service to its page', () => {
  assert.deepEqual(leadsTo(event(5, 'alertFiring', 'm', 'disk full', '/')), { page: 'alert', name: 'disk full', subject: '/', since: 5 });
  assert.deepEqual(leadsTo(event(0, 'service', 'm')), { page: 'service', name: 'nginx.service' });
  assert.equal(leadsTo(event(0, 'agent', 'm')), null);
});

test('peaks leave out what was never above zero', () => {
  const series = (metric: 'cpu.used_percent' | 'disk.read_rate', peak: number) => ({
    metric,
    label: '',
    points: [{ time: 1, average: peak / 2, peak }],
  });
  const peaks = peaksOf(curvesOf([series('cpu.used_percent', 92), series('disk.read_rate', 0)]));
  assert.deepEqual(
    peaks.map((peak) => [peak.name, peak.value, peak.time]),
    [['CPU', '92%', 1]],
  );
});

test('what runs now comes only from a reading made with the processes watched', () => {
  const state = (time: number, processes: boolean) =>
    ({
      live: { time, processes: [{ pid: 7, started: 3 }] },
      recent: [{ watched: { processes } }],
    }) as unknown as Parameters<typeof runningNow>[0];
  assert.equal(runningNow(state(100, true), 100), null);
  assert.equal(runningNow(state(101, false), 100), null);
  assert.deepEqual(runningNow(state(101, true), 100), new Set(['7 3']));
});

test('the night watch goes on until now, also after a day', () => {
  assert.deepEqual(sinceOpened(1000, 1000 + 30 * HOUR, 5), { from: 1005, to: 1005 + 30 * HOUR + 60_000 });
});
