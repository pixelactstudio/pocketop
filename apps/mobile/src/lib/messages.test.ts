import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isAlert } from './check.ts';
import { androidMessage, ignoreTapped, messagesToKeep, messagesUnseen, tellsNow } from './messages.ts';
import { EMPTY_NOTIFICATIONS, follow, idOf, isIgnored, see, type Note, type Notifications } from './notifications.ts';

const DAY = 86_400_000;
const NOW = new Date(2025, 11, 23, 8, 14).getTime();
const SINCE = new Date(2025, 11, 23, 6, 52).getTime();
const tell = { on: true, critical: true, warnings: true, services: true, ended: true };
const alert = {
  rule: 'service failed',
  subject: 'nginx.service',
  severity: 'critical' as const,
  message: 'Service nginx: failed',
  since: SINCE,
};
const hear = (state: Notifications, alerts: (typeof alert)[], now = NOW) =>
  follow(state, { machine: 'f', time: now, alerts, events: [] }, tell, now);

test('writes a message as in the design', () => {
  const [message] = hear(EMPTY_NOTIFICATIONS, [alert]).tell;
  const { id, link, ...shown } = androidMessage(message!, 'forge', NOW);
  assert.deepEqual(shown, {
    kind: 'firing',
    channel: 'critical',
    title: 'Service nginx: failed',
    text: 'forge, since 06:52',
    time: SINCE,
    secret: false,
  });
  assert.equal(id, idOf({ machine: 'f', ...alert }));
  assert.equal(link, `pocketop:///machine/f/alert?rule=service%20failed&subject=nginx.service&since=${SINCE}`);
});

test('takes control characters out of what a machine says', () => {
  const [message] = hear(EMPTY_NOTIFICATIONS, [{ ...alert, message: 'a\u202e\u0000b' }]).tell;
  assert.doesNotMatch(androidMessage(message!, 'x\u0007', NOW).title, /[\u0000-\u001f\u202e]/);
});

test('the end takes the place of the beginning', () => {
  const first = hear(EMPTY_NOTIFICATIONS, [alert]);
  const { state, tell: messages } = hear(first.state, [], NOW + 60_000);
  const over = androidMessage(messages[0]!, 'forge', NOW + 60_000);
  assert.deepEqual([over.id, over.channel, over.text], [first.tell[0]!.id, 'ended', 'forge, ended after 1 h 23 min']);
  assert.deepEqual(messagesToKeep(state, NOW), [`ended ${over.id}`]);
  const again = hear(state, [{ ...alert, since: NOW + 120_000 }], NOW + 120_000);
  assert.deepEqual(messagesToKeep(again.state, NOW + 120_000), [`firing ${over.id}`]);
});

test('the end is news, also of an alert that was seen', () => {
  const first = hear(EMPTY_NOTIFICATIONS, [alert]);
  const { state, tell: messages } = hear(see(first.state), [], NOW + 60_000);
  assert.deepEqual(messagesToKeep(state, NOW), [`ended ${messages[0]!.id}`]);
});

test('a message goes away when it was seen or is ignored', () => {
  const { state } = hear(EMPTY_NOTIFICATIONS, [alert]);
  const id = idOf(state.notes[0]!);
  assert.deepEqual(messagesToKeep(state, NOW), [`firing ${id}`]);
  assert.deepEqual(messagesToKeep(see(state), NOW), []);
  const ignored = ignoreTapped(state, [{ id, time: NOW }, { id: 'unknown', time: NOW }]);
  assert.deepEqual(messagesToKeep(ignored, NOW), []);
  const note: Note = state.notes[0]!;
  assert.equal(isIgnored(ignored.ignored, note, NOW + DAY - 1), true);
  assert.equal(isIgnored(ignored.ignored, note, NOW + DAY), false, 'a day from the tap');
});

test('what nobody has seen keeps its message when the page closes', () => {
  const first = hear(EMPTY_NOTIFICATIONS, [alert]).state;
  const { state } = hear(first, [alert, { ...alert, subject: 'b.service' }]);
  const left = see(state, first);
  assert.deepEqual(left.notes.map(({ seen }) => seen), [true, false]);
  assert.deepEqual(messagesUnseen(left, NOW), [`firing ${idOf(state.notes[1]!)}`]);
  assert.deepEqual(messagesUnseen(see(state), NOW), []);
  // It ended while nobody looked, which is news.
  const over = see(hear(first, [], NOW + 60_000).state, first);
  assert.deepEqual(messagesUnseen(over, NOW), [`ended ${idOf(state.notes[0]!)}`]);
});

test('says only what Android lets it tell', () => {
  const all = { allowed: true, blocked: [] };
  const critical = { on: true, critical: true, warnings: false, services: false, ended: true };
  assert.equal(tellsNow(critical, all), 'critical alerts');
  assert.equal(tellsNow(critical, { ...all, allowed: false }), null);
  assert.equal(tellsNow(critical, { ...all, blocked: ['critical'] }), null);
  assert.equal(tellsNow({ ...critical, on: false }, all), null);
  assert.equal(tellsNow({ ...critical, warnings: true }, { ...all, blocked: ['critical'] }), 'others');
});

test('half a character does not break the link', () => {
  const broken = { ...alert, subject: 'a\ud800'.repeat(400) };
  assert.ok(isAlert(broken));
  const [message] = hear(EMPTY_NOTIFICATIONS, [broken]).tell;
  assert.ok(androidMessage(message!, 'forge', NOW).link.length < 5000);
});
