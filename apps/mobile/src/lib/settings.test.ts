import assert from 'node:assert/strict';
import { test } from 'node:test';

import { checkSettings, costOf, DEFAULTS, EVERY, everyTitle, everyWords, heldWords, LOCK_AFTER, locksWhen, lockTitle, priceOf, tellsWhat, widgetsRead } from './settings.ts';
import { inMemory, load } from './storage.ts';

test('settings survive, and what is wrong becomes the default', () => {
  const storage = inMemory();
  assert.deepEqual(load(storage, 'settings', checkSettings), DEFAULTS);
  const own = { ...DEFAULTS, scale: 'F', cost: { on: true, price: 0.3, currency: 'kr' }, lock: true };
  storage.write('settings', JSON.stringify(own));
  assert.deepEqual(load(storage, 'settings', checkSettings), own);
  storage.write('settings', '{"theme": "pink", "lock": 1, "tell": {"warnings": true}, "cost": {"on": true}}');
  assert.deepEqual(load(storage, 'settings', checkSettings), {
    ...DEFAULTS,
    tell: { ...DEFAULTS.tell, warnings: true },
  });
  storage.write('settings', '{');
  assert.deepEqual(load(storage, 'settings', checkSettings), DEFAULTS);
});

test('settings from before keep their meaning', () => {
  const old = checkSettings({ lock: true, hide: null, onLockScreen: false, tell: { on: true, critical: true } });
  assert.deepEqual([old.lock, old.lockAfter, old.every, old.hide], [true, 1, 15, true]);
  assert.ok(!('onLockScreen' in old), 'Android decides that now');
  assert.equal(checkSettings({ lock: true, hide: false }).hide, false);
  const wrong = checkSettings({ lockAfter: 2, every: 5, hide: 'yes' });
  assert.deepEqual([wrong.lockAfter, wrong.every, wrong.hide], [1, 15, true]);
  assert.deepEqual([checkSettings({ lockAfter: 0 }).lockAfter, checkSettings({ every: 0 }).every], [0, 0]);
});

test('says how often it reads and when it locks', () => {
  assert.deepEqual(EVERY.map(everyTitle), ['Every 15 minutes', 'Every 30 minutes', 'Every hour', 'Every 3 hours', 'Only when I open the app']);
  assert.deepEqual([everyWords(30), everyWords(60), everyWords(180)].map(({ upTo }) => upTo), ['30 minutes', 'an hour', '3 hours']);
  assert.deepEqual(LOCK_AFTER.map(lockTitle), ['At once', 'After 1 minute', 'After 5 minutes', 'After 15 minutes', 'After 1 hour']);
  assert.equal(locksWhen(DEFAULTS, true), 'Off');
  assert.equal(locksWhen({ ...DEFAULTS, lock: true }, true), 'After 1 minute');
  assert.equal(locksWhen({ ...DEFAULTS, lock: true }, false), 'This phone has no screen lock');
});

test('says how the widgets are read, and when that is later than chosen', () => {
  const now = new Date(2025, 11, 23, 8, 14).getTime();
  const last = new Date(2025, 11, 23, 5, 10).getTime();
  assert.equal(widgetsRead(15, null, last, now), 'Read every 15 minutes');
  assert.equal(widgetsRead(60, null, null, now), 'Read every hour');
  assert.equal(widgetsRead(0, 'restricted', last, now), 'Read only when I open the app');
  assert.equal(widgetsRead(15, 'late', last, now), 'Last read 05:10, later than chosen');
  assert.equal(widgetsRead(15, 'restricted', last, now), 'Last read 05:10, later than chosen');
  assert.equal(widgetsRead(15, 'late', now - 60_000, now), 'Read later than chosen', 'the app was just open');
  assert.equal(widgetsRead(15, 'restricted', null, now), 'The phone does not let it read');
});

test('says on the page Widgets what holds the readings back', () => {
  const now = new Date(2025, 11, 23, 8, 14).getTime();
  const last = new Date(2025, 11, 23, 5, 10).getTime();
  const why = 'It seems that the phone holds Pocketop back to save battery.';
  assert.deepEqual(heldWords('late', 15, last, now, true)?.texts[0], `Last read at 05:10, but every 15 minutes is chosen. ${why} Notifications come late too.`);
  assert.equal(heldWords('late', 60, now - 60_000, now, false)?.texts[0], `Every hour is chosen, but the readings come later. ${why}`);
  assert.equal(heldWords('restricted', 0, last, now, false)?.title, 'The phone does not let it read');
  assert.equal(heldWords('late', 0, last, now, true), null);
});

test('without a price there is no money', () => {
  const cost = { on: false, price: 0.3, currency: '€' };
  assert.equal(costOf({ ...DEFAULTS, cost }), null);
  assert.deepEqual(costOf({ ...DEFAULTS, cost: { ...cost, on: true } }), { price: 0.3, currency: '€' });
  assert.equal(costOf({ ...DEFAULTS, cost: { ...cost, on: true, price: null } }), null);
  assert.equal(priceOf(' 0,30 '), 0.3);
  for (const text of ['', '0', '-1', 'free', '1.000,5']) assert.equal(priceOf(text), null, text);
});

test('says what the phone tells', () => {
  assert.equal(tellsWhat(DEFAULTS.tell), 'Of critical alerts');
  assert.equal(tellsWhat({ ...DEFAULTS.tell, warnings: true, services: true }), 'Of critical alerts, warnings and failed services');
  assert.equal(tellsWhat({ ...DEFAULTS.tell, on: false }), 'Off');
});
