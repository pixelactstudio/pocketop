import assert from 'node:assert/strict';
import { test } from 'node:test';

import { cleanLines, isAlert, isBattery, isEvent } from './check.ts';

test('cuts an alert that is too long, and does not drop it', () => {
  const alert = { rule: 'r'.repeat(65_000), subject: 's'.repeat(65_000), severity: 'critical', message: 'm'.repeat(65_000), since: 1 };
  assert.ok(isAlert(alert));
  assert.deepEqual([alert.rule.length, alert.subject.length, alert.message.length], [500, 500, 2000]);
  assert.ok(!isAlert({ ...alert, since: '1' }));
});

test('an event is cut to the same names as its alert', () => {
  const [rule, thing] = ['r'.repeat(501), `${'s'.repeat(499)}\u{1f600}`];
  const event = { time: 1, kind: 'alertFiring', severity: 'critical', subject: rule, message: 'x', about: thing };
  const alert = { rule, subject: thing, severity: 'critical', message: 'x', since: 1 };
  assert.ok(isEvent(event) && isAlert(alert));
  assert.deepEqual([event.subject, event.about], [alert.rule, alert.subject]);
  assert.ok(event.about.endsWith('s\ufffd'), 'no half character stays');
  const old: Record<string, unknown> = { time: 1, kind: 'agent', severity: 'info', subject: '', message: '\u{1f600}' };
  assert.ok(isEvent(old));
  assert.deepEqual([old.about, old.message], [null, '\u{1f600}']);
});

test('a line of a log shows what it holds', () => {
  assert.equal(cleanLines('a\u202eb\u0000c\u200b\n\td\r'), 'abc\n\td');
});

test('a battery of an older agent does not say how worn it is', () => {
  const old: Record<string, unknown> = { percent: 50, state: 'full', watts: null, secondsLeft: null };
  assert.ok(isBattery(old));
  assert.equal(old.health, null);
  assert.equal(old.cycles, null);
  assert.ok(isBattery({ ...old, health: 62.6, cycles: 212 }));
  assert.ok(!isBattery({ ...old, health: '63%' }));
});
