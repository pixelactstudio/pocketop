import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Alert, Event, EventKind } from '@pocketop/protocol';

import { gapAt, gaps, pastAlerts, ran } from './events.ts';

const HOUR = 3_600_000;
const event = (time: number, kind: EventKind, subject: string, message: string, about: string | null = null): Event => ({
  time,
  kind,
  severity: 'warning',
  subject,
  message,
  about,
});

test('an alert goes from its beginning to its end', () => {
  const events = [
    event(9, 'alertResolved', 'disk', 'Disk /a: 80% used', '/a'),
    event(5, 'alertFiring', 'disk', 'Disk /b: 91% used', '/b'),
    event(1, 'alertFiring', 'disk', 'Disk /a: 91% used', '/a'),
    event(0, 'alertResolved', 'disk', 'Disk /c: 1% used', '/c'),
  ];
  const seen = (alerts?: Alert[]) => pastAlerts(events, alerts).map(({ subject, from, to }) => [subject, from, to]);
  assert.deepEqual(seen(), [['/b', 5, null], ['/a', 1, 9]]);
  const b: Alert = { rule: 'disk', subject: '/b', severity: 'warning', message: 'Disk /b: 91% used', since: 3 };
  assert.deepEqual(seen([b]), [['/b', 3, null], ['/a', 1, 9]], 'the alert knows since when it holds');
  assert.deepEqual(seen([]), [['/a', 1, 9]], 'nobody knows when the other one ended');
});

test('an older agent only names the thing in the message', () => {
  const events = [
    event(1, 'alertFiring', 'disk', 'Disk /a: 91% used'),
    event(2, 'alertFiring', 'disk', 'Disk /b: 91% used'),
    event(3, 'alertResolved', 'disk', 'Disk /a: 80% used'),
  ];
  const b: Alert = { rule: 'disk', subject: '/b', severity: 'warning', message: 'Disk /b: 91% used', since: 2 };
  assert.deepEqual(
    pastAlerts(events, [b]).map(({ subject, to }) => [subject, to]),
    [['/b', null], ['Disk /a', 3]],
  );
});

test('gaps have a length and a reason', () => {
  const morning = 100 * HOUR;
  const events = [
    event(morning, 'agent', '', 'Nothing was recorded for 6 h 50 min: the machine was asleep or did not respond'),
    event(10 * HOUR, 'agent', '', 'Nothing was recorded for 5 min: the agent was not running'),
    event(80 * HOUR, 'agent', '', 'Nothing was recorded for 2 d 3 h: the machine was off or restarted'),
    event(1, 'agent', '', 'The agent started'),
  ];
  const all = gaps(events);
  assert.deepEqual(all.map(({ why, from, to }) => [why, to - from]), [
    ['agent', 5 * 60_000],
    ['off', 51 * HOUR],
    ['asleep', 6 * HOUR + 50 * 60_000],
  ]);
  assert.equal(gapAt(all, morning - HOUR)?.why, 'asleep');
  assert.equal(gapAt(all, morning), null);
  const last = 80 * HOUR - 51 * HOUR - 30 * 60_000;
  const points = [last - 60_000, last, 80 * HOUR].map((time) => ({ time, average: 1, peak: 1 }));
  assert.equal(gaps(events, points)[1]!.from, last, 'it begins where the curve ends');
});

test('how long a service ran', () => {
  const day = 24 * HOUR;
  const range = { from: 0, to: 30 * day };
  const nginx = (hour: number, what: string) => event(hour * HOUR, 'service', 'nginx', `nginx ${what}`);
  const events = [
    nginx(100, 'failed'),
    nginx(102, 'started'),
    nginx(300, 'was restarted'),
    nginx(718.5, 'failed. This happens often, so not all of it is recorded'),
    event(5, 'service', 'nginx2', 'nginx2 failed'),
  ];
  const result = ran(events, 'nginx', range, 'failed');
  assert.deepEqual(result.failed, { times: 2, ms: 3.5 * HOUR });
  assert.equal(result.percent!.toFixed(1), '99.5');
  assert.deepEqual(result.parts.map(({ state }) => state), ['running', 'failed', 'running', 'failed']);
  assert.equal(ran([], 'nginx', range, 'running').percent, 100);
  assert.equal(ran([], 'nginx', range, 'stopped').percent, 0);
});

test('nobody knows whether it ran while nothing was recorded', () => {
  const range = { from: 0, to: 10 };
  const events = [event(2, 'container', 'a', 'a stopped')];
  const result = ran(events, 'a', range, 'running', [{ from: 4, to: 8, why: 'asleep' }]);
  assert.deepEqual(result.parts, [
    { from: 0, to: 2, state: 'running' },
    { from: 2, to: 4, state: 'stopped' },
    { from: 8, to: 10, state: 'running' },
  ]);
  assert.equal(result.percent!.toFixed(0), '67');
  const through = ran([], 'a', range, 'failed', [{ from: 4, to: 8, why: 'off' }]);
  assert.equal(through.failed.times, 1, 'one failure that lasted over a gap');
});
