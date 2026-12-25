import assert from 'node:assert/strict';
import { test } from 'node:test';

import { checkSettings, costOf, DEFAULTS, EVERY, everyTitle, everyWords, hides, LOCK_AFTER, lockTitle, priceOf, tellsWhat } from './settings.ts';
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
  const old = checkSettings({ lock: true, tell: { on: true, critical: true } });
  assert.deepEqual([old.lock, old.lockAfter, old.every, old.onLockScreen, hides(old)], [true, 1, 15, true, true]);
  assert.equal(hides(checkSettings({})), false);
  assert.equal(hides(checkSettings({ lock: true, hide: false })), false);
  assert.equal(hides(checkSettings({ hide: true })), true);
  const wrong = checkSettings({ lockAfter: 2, every: 5, hide: 'yes' });
  assert.deepEqual([wrong.lockAfter, wrong.every, wrong.hide], [1, 15, null]);
  assert.deepEqual([checkSettings({ lockAfter: 0 }).lockAfter, checkSettings({ every: 0 }).every], [0, 0]);
});

test('says how often it reads and when it locks', () => {
  assert.deepEqual(EVERY.map(everyTitle), ['Every 15 min', 'Every 30 min', 'Every hour', 'Every 3 hours', 'Only when I open the app']);
  assert.deepEqual([everyWords(30), everyWords(60), everyWords(180)].map(({ upTo }) => upTo), ['30 minutes', 'an hour', '3 hours']);
  assert.deepEqual(LOCK_AFTER.map(lockTitle), ['At once', 'After 1 min', 'After 5 min', 'After 15 min', 'After 1 hour']);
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
