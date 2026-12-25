import assert from 'node:assert/strict';
import { test } from 'node:test';

import { checkSettings, costOf, DEFAULTS, priceOf, tellsWhat } from './settings.ts';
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
