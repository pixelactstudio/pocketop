import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Event } from '@pocketop/protocol';
import { firedParts, rangeOf, targetOf, toldAt, waited } from './alerting.ts';
import { formOf } from './rules.ts';

test('the times that fired, with what lies between them', () => {
  const range = { from: 0, to: 100 };
  const parts = firedParts(
    [
      { from: 60, to: null },
      { from: -10, to: 20 },
      { from: 10, to: 15 },
    ],
    range,
  );
  assert.deepEqual(parts, [
    { from: 0, to: 20, state: 'failed' },
    { from: 20, to: 60, state: 'running' },
    { from: 60, to: 100, state: 'failed' },
  ]);
});

test('a graph of an alert shows a day, or more around one that is long', () => {
  const day = 86_400_000;
  const now = 100 * day;
  assert.deepEqual(rangeOf({ from: now - 3_600_000, to: null }, now), { from: now - day, to: now });
  assert.equal(rangeOf({ from: now - 4 * day, to: null }, now).from, now - 7 * day);
});

test('when a message was sent, and whether it waited for the quiet hours', () => {
  const event: Event = { time: 700, kind: 'alertFiring', severity: 'warning', subject: 'r', about: '/', message: 'Disk /: 91% used' };
  const alert = { rule: 'r', subject: '/', severity: 'warning' as const, message: event.message, from: 100, to: null };
  assert.equal(toldAt([event], alert, 1000), 700);
  assert.equal(toldAt([], alert, 1000), 100);
  assert.equal(waited('critical', '00:00-23:59', 0, 0), false);
  assert.equal(waited('warning', null, 0, 0), false);
  // Unknown hours: no time is better than a wrong one.
  assert.equal(waited('warning', undefined, 0, 0), true);
});

test('what a form watches', () => {
  const rule = { name: 'n', when: 'disk.used_percent["/"] > 90', severity: 'warning' as const, lasting: null, cooldown: null, except: [], notify: null, message: null };
  assert.deepEqual(targetOf(formOf(rule)), { what: 'disk.used_percent', which: '/', compare: '>', limit: 90 });
  assert.equal(targetOf(formOf({ ...rule, when: 'something else' })), null);
});
