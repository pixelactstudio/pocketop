import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Alert, Event, Severity } from '@pocketop/protocol';

import {
  bringBack,
  checkNotifications,
  EMPTY_NOTIFICATIONS,
  eventsFrom,
  firingOn,
  follow,
  forget,
  hasNew,
  ignore,
  ignoredNow,
  inFrontOf,
  lists,
  markOf,
  matches,
  see,
  setInFront,
  type Notifications,
  type Report,
} from './notifications.ts';
import { DEFAULTS, type Tell } from './settings.ts';

const DAY = 86_400_000;
const NOW = 100 * DAY;
const ALL: Tell = { on: true, critical: true, warnings: true, services: true, ended: true };

const alert = (subject: string, since: number, severity: Severity = 'critical', rule = 'disk'): Alert => ({
  rule,
  subject,
  severity,
  message: `Disk ${subject}: 91% used`,
  since,
});
const event = (time: number, kind: 'alertFiring' | 'alertResolved', about: string | null, of = about): Event => ({
  time,
  kind,
  severity: 'critical',
  subject: 'disk',
  message: `Disk ${of}: 91% used`,
  about,
});

/** A phone that saves its state as text between two reports, as after a restart. */
class Phone {
  state: Notifications = EMPTY_NOTIFICATIONS;
  tell: Tell = ALL;
  now = NOW;

  hear(alerts: Alert[], events: Event[] = [], parts: Partial<Report> = {}): string[] {
    const report = { machine: 'atlas', time: this.now, alerts, events, ...parts };
    const next = follow(this.state, report, this.tell, this.now);
    this.state = checkNotifications(JSON.parse(JSON.stringify(next.state)));
    return next.tell.map(({ kind, note }) => `${kind} ${note.subject}`);
  }
  get rows() {
    const { fresh, earlier } = lists(this.state, this.now);
    const text = ({ subject, ended }: { subject: string; ended: number | null }) =>
      ended === null ? subject : `(${subject})`;
    return [fresh.map(text).join(' '), earlier.map(text).join(' ')];
  }
  get note() {
    return lists(this.state, this.now).fresh[0] ?? lists(this.state, this.now).earlier[0]!;
  }
}

test('an alert is told once, also after a restart', () => {
  const phone = new Phone();
  assert.deepEqual(phone.hear([alert('/', NOW - 5)]), ['firing /']);
  assert.deepEqual(phone.hear([alert('/', NOW - 5)], [event(NOW - 3, 'alertFiring', '/')]), []);
  phone.now += DAY;
  assert.deepEqual(phone.hear([alert('/', NOW - 5)]), []);
  assert.deepEqual(phone.hear([], [event(phone.now, 'alertResolved', '/')]), ['ended /']);
  assert.deepEqual(phone.hear([], [event(phone.now, 'alertResolved', '/')]), []);
  assert.equal(phone.state.notes.length, 1);
});

test('a machine that was unreachable tells what it missed, but nothing twice', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5)]);
  phone.now += DAY;
  const missed = [
    event(NOW + 10, 'alertResolved', '/'),
    event(NOW + 20, 'alertFiring', '/b'),
    event(NOW + 30, 'alertResolved', '/b'),
    event(NOW + 40, 'alertFiring', '/'),
    event(NOW + 50, 'alertResolved', '/'),
    event(NOW + 60, 'alertFiring', '/'),
  ];
  assert.deepEqual(phone.hear([alert('/', NOW + 55)], missed), ['ended /', 'firing /'], 'it is another one');
  assert.deepEqual(phone.rows, ['/ (/) (/b) (/)', '']);
  assert.deepEqual(phone.hear([alert('/', NOW + 55)], missed), []);
  assert.equal(phone.state.notes.length, 4, 'the same events change nothing');
});

test('an answer from before does not end or tell an alert again', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5)]);
  assert.deepEqual(phone.hear([]), ['ended /']);
  assert.deepEqual(phone.hear([alert('/', NOW - 5)]), []);
  assert.deepEqual(phone.rows, ['/', '']);
  assert.deepEqual(phone.hear([]), []);
});

test('tells only what is chosen, and not later when the choice changes', () => {
  const phone = new Phone();
  phone.tell = DEFAULTS.tell;
  const warning = alert('/b', NOW - 5, 'warning');
  const service = alert('nginx', NOW - 5, 'warning', 'service failed');
  assert.deepEqual(phone.hear([alert('/', NOW - 5), warning, service]), ['firing /']);
  phone.tell = ALL;
  assert.deepEqual(phone.hear([alert('/', NOW - 5), warning, service]), []);
  const got = phone.hear([alert('/', NOW - 5), alert('/b', NOW - 5), service]);
  assert.deepEqual(got, ['firing /b'], 'it got worse');
  phone.tell = { ...ALL, warnings: false, critical: false };
  assert.deepEqual(phone.hear([alert('ssh', NOW, 'warning', 'service failed'), alert('/c', NOW)]), [
    'ended /',
    'ended /b',
    'firing ssh',
  ]);
  phone.tell = { ...ALL, on: false };
  assert.deepEqual(phone.hear([alert('/d', NOW)]), []);
});

test('the first look at a machine brings its last week, but nothing new that is over', () => {
  const phone = new Phone();
  const events = [event(NOW - 9, 'alertFiring', '/a'), event(NOW - 8, 'alertResolved', '/a')];
  assert.equal(eventsFrom(phone.state, 'atlas', NOW), NOW - 7 * DAY);
  assert.deepEqual(phone.hear([alert('/', NOW - 5)], events), ['firing /']);
  assert.deepEqual(phone.rows, ['/', '(/a)']);
  assert.equal(eventsFrom(phone.state, 'atlas', NOW + DAY), NOW - 15 * 60_000);
  assert.equal(eventsFrom(phone.state, 'atlas', NOW - DAY / 24), NOW - DAY / 24 - 15 * 60_000, 'its clock was set back');
});

test('an older agent only names the thing in the message', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5), alert('/b', NOW - 5)]);
  phone.now += 100;
  phone.hear([alert('/b', NOW - 5)], [event(NOW - 4, 'alertFiring', null, '/'), event(NOW + 50, 'alertResolved', null, '/')]);
  assert.deepEqual(phone.state.notes.map(({ subject, ended }) => [subject, ended]).sort(), [
    ['/', NOW + 50],
    ['/b', null],
  ]);
});

test('seen, then ended, then gone after seven days', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5), alert('/b', NOW - 9)]);
  assert.ok(hasNew(phone.state, NOW));
  phone.state = see(phone.state);
  assert.ok(!hasNew(phone.state, NOW));
  phone.hear([alert('/', NOW - 5), alert('/c', NOW - 1)]);
  assert.deepEqual(phone.rows, ['/c', '(/b) /']);
  assert.deepEqual(
    [...lists(phone.state, NOW).earlier].map((note) => [matches(note, 'critical'), matches(note, 'ended')]),
    [[false, true], [true, false]],
  );
  phone.now += 7 * DAY;
  assert.deepEqual(phone.rows, ['/c', '/']);
  phone.hear([alert('/', NOW - 5)]);
  assert.equal(phone.state.notes.length, 2, 'it is also forgotten');
});

test('the dot of a machine', () => {
  const phone = new Phone();
  assert.equal(markOf(phone.state, 'atlas', NOW), null);
  phone.hear([alert('/', NOW - 5, 'info')]);
  assert.equal(markOf(phone.state, 'atlas', NOW), null);
  phone.hear([alert('/b', NOW - 5, 'warning')]);
  phone.state = see(phone.state);
  assert.deepEqual(markOf(phone.state, 'atlas', NOW), { severity: 'warning', isNew: false });
  phone.hear([alert('/b', NOW - 5, 'warning'), alert('/', NOW)]);
  assert.deepEqual(markOf(phone.state, 'atlas', NOW), { severity: 'critical', isNew: true });
  assert.deepEqual(firingOn(phone.state, 'atlas', NOW).map(({ subject }) => subject), ['/', '/b']);
  assert.equal(markOf(phone.state, 'forge', NOW), null);
  phone.state = ignore(phone.state, phone.note, 'day', NOW);
  assert.equal(markOf(phone.state, 'atlas', NOW)?.severity, 'warning', 'an ignored one has no dot');
});

test('ignored until it changes', () => {
  const phone = new Phone();
  const warning = alert('/', NOW - 5, 'warning');
  const start = () => {
    phone.state = EMPTY_NOTIFICATIONS;
    phone.hear([warning]);
    phone.state = ignore(phone.state, phone.note, 'change', NOW);
    phone.hear([{ ...warning, message: 'Disk /: 92% used' }]);
    assert.deepEqual(phone.rows, ['', ''], 'a little more is no change');
    assert.equal(ignoredNow(phone.state, NOW).length, 1);
  };
  start();
  assert.deepEqual(phone.hear([]), [], 'nobody wanted to know');
  assert.deepEqual(phone.hear([alert('/', NOW + 9, 'warning')]), ['firing /']);
  assert.equal(phone.rows[0], '/ (/)');
  start();
  phone.hear([alert('/', NOW - 5, 'critical')]);
  assert.equal(phone.rows[0], '/', 'it got worse');
});

test('another run of an ignored service stays ignored', () => {
  const phone = new Phone();
  const run = (number: string, since: number) => ({ ...alert(`dump@${number}-0.service`, since), rule: 'service failed' });
  phone.hear([run('1-22', NOW - 9), run('2-33', NOW - 5)]);
  const newest = phone.state.notes.find(({ since }) => since === NOW - 5)!;
  const before = phone.state;
  phone.state = ignore(before, newest, 'change', NOW);
  assert.equal(hasNew(phone.state, NOW), false, 'those before it go with it');
  assert.deepEqual(phone.hear([run('1-22', NOW - 9), run('2-33', NOW - 5), run('3-44', NOW + 1)]), ['firing dump@3-44-0.service']);
  phone.state = ignore(before, newest, 'day', NOW);
  assert.deepEqual(phone.hear([run('3-44', NOW + 1)]), []);
  assert.deepEqual(phone.hear([{ ...run('3-44', NOW + 1), subject: 'web.service' }]), ['firing web.service']);
});

test('ignored for a day or always, and undone', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5)]);
  const before = phone.state;
  phone.state = ignore(phone.state, phone.note, 'day', NOW);
  assert.ok(!hasNew(phone.state, NOW));
  assert.deepEqual(phone.hear([]), []);
  assert.deepEqual(phone.hear([alert('/', NOW + 5)]), [], 'also when it fires again');
  assert.equal(hasNew(phone.state, NOW + DAY), true);
  assert.equal(ignoredNow(phone.state, NOW + DAY).length, 0);

  phone.state = ignore(before, lists(before, NOW).fresh[0]!, 'always', NOW);
  phone.now += 100 * DAY;
  assert.deepEqual(phone.hear([alert('/', phone.now)]), []);
  assert.deepEqual(phone.rows, ['', '']);
  assert.deepEqual(phone.hear([alert('/', NOW), alert('/b', NOW)]), ['firing /b'], 'only this one thing');
  assert.deepEqual(bringBack(ignore(before, before.notes[0]!, 'change', NOW), before.notes[0]!), before);

  phone.state = before;
  phone.hear([]);
  phone.state = ignore(phone.state, phone.state.notes[0]!, 'change', NOW);
  assert.equal(phone.state.ignored[0]!.until, 'always', 'what has ended does not change any more');
});

test('kept in front until it ends', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5), alert('/b', NOW - 5)]);
  phone.state = setInFront(phone.state, phone.state.notes[0]!, true);
  const names = () => inFrontOf(phone.state, 'atlas', NOW).map(({ subject }) => subject);
  assert.deepEqual(names(), ['/']);
  phone.hear([alert('/b', NOW - 5)]);
  phone.hear([alert('/', NOW), alert('/b', NOW - 5)]);
  assert.deepEqual(names(), []);
});

test('machines do not mix', () => {
  const phone = new Phone();
  phone.hear([alert('/', NOW - 5)]);
  assert.deepEqual(phone.hear([alert('/', NOW - 5)], [], { machine: 'forge' }), ['firing /']);
  assert.equal(phone.hear([], [], { machine: 'forge' }).length, 1);
  assert.equal(markOf(phone.state, 'atlas', NOW)?.severity, 'critical');
  assert.deepEqual(forget(forget(phone.state, 'atlas'), 'forge'), EMPTY_NOTIFICATIONS);
});

test('what was saved wrong is left out', () => {
  assert.deepEqual(checkNotifications('?'), EMPTY_NOTIFICATIONS);
  const saved = { notes: [{ ...alert('/', 1), machine: 'a', ended: null }, null, {}], ignored: [3], read: { a: 'x', b: 2 } };
  const { notes, ignored, read } = checkNotifications(saved);
  assert.deepEqual([notes.length, notes[0]!.decided, ignored, read], [1, 'critical', [], { b: 2 }]);
});

test('a warning that becomes critical is told again, once', () => {
  const phone = new Phone();
  assert.deepEqual(phone.hear([alert('/', NOW - 5, 'warning')]), ['firing /']);
  assert.deepEqual(phone.hear([alert('/', NOW - 5, 'critical')]), ['firing /']);
  assert.deepEqual(phone.hear([alert('/', NOW - 5, 'critical')]), []);
  assert.deepEqual(phone.hear([alert('/', NOW - 5, 'warning')]), []);
  assert.deepEqual(phone.hear([alert('/', NOW - 5, 'critical')]), []);
  assert.deepEqual(phone.hear([]), ['ended /']);
});

test('a machine whose clock is an hour behind loses nothing', () => {
  const HOUR = DAY / 24;
  const phone = new Phone();
  phone.hear([], [], { time: NOW - HOUR });
  phone.now += HOUR / 4;
  const there = phone.now - HOUR;
  // It fired and ended between the two.
  const events = [event(there - 5 * 60_000, 'alertFiring', '/'), event(there - 60_000, 'alertResolved', '/')];
  assert.ok(eventsFrom(phone.state, 'atlas', there) <= events[0]!.time);
  phone.hear([], events, { time: there });
  assert.deepEqual(phone.rows, ['(/)', '']);
  // Without the event of its end, it ended now, on its own clock.
  phone.hear([alert('/srv', there)], [], { time: there });
  phone.hear([], [], { time: there + 60_000 });
  assert.equal(phone.state.notes.find(({ subject }) => subject === '/srv')!.ended, there + 60_000);
});
