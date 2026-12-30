import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Everywhere } from '@pocketop/client/devices.ts';
import type { PairingLink } from '@pocketop/client/link.ts';
import { explain } from '@pocketop/client/reasons.ts';

import { addAll, removable, whyNot, type Added } from './sharing.ts';

const links = ['a', 'b', 'c'].map((id): PairingLink => ({ fingerprint: id, code: id, name: id, hosts: [`${id}:1`] }));

test('adds one after the other, and a failure does not stop the others', async () => {
  const tried: string[] = [];
  let results = new Map<string, Added>();
  const keep = (next: Map<string, Added>) => ((results = next), true);
  const has = ({ fingerprint }: PairingLink) => fingerprint === 'c';
  const add = async ({ fingerprint }: PairingLink) => {
    tried.push(fingerprint);
    if (fingerprint === 'b' && tried.length < 4) throw new Error(explain('code'));
  };

  assert.equal(await addAll(links, results, has, add, keep), false);
  assert.deepEqual(tried, ['a', 'b', 'c']);
  assert.equal(results.get('a'), 'added');
  assert.equal(results.get('c'), 'again');
  assert.match((results.get('b') as { why: string }).why, /Make a new link/);

  // Trying again only takes the one that did not work.
  assert.equal(await addAll(links, results, has, add, keep), true);
  assert.deepEqual(tried, ['a', 'b', 'c', 'b']);
  assert.equal(results.get('b'), 'added');
});

test('stops when nobody is looking any more', async () => {
  const tried: string[] = [];
  const add = async ({ fingerprint }: PairingLink) => void tried.push(fingerprint);
  assert.equal(await addAll(links, new Map(), () => false, add, () => tried.length === 0), false);
  assert.deepEqual(tried, ['a']);
});

test('says why a machine cannot be asked', () => {
  const allowed = { kill: false, services: false, alerts: false, logs: false, settings: false, invite: true };
  const state = { status: 'online', level: 9, permissions: allowed } as const;
  assert.equal(whyNot(state), null);
  assert.equal(whyNot({ ...state, status: 'offline' }), 'off');
  assert.equal(whyNot({ ...state, status: 'refused' }), 'off');
  assert.equal(whyNot({ ...state, status: 'connecting' }), 'connecting');
  assert.equal(whyNot({ ...state, level: 8 }), 'old', 'before the missing right, whose command it does not know');
  assert.equal(whyNot({ ...state, permissions: { ...allowed, invite: false } }), 'right');
});

test('never removes this phone, but another device of the same name', () => {
  const at = (machine: string, id: string) =>
    ({ place: { name: machine, connection: { state: { device: 'me' } } }, device: { id } }) as unknown as Everywhere['places'][number];
  const entry = { places: [at('atlas', 'me'), at('atlas', 'other'), at('nova', 'me')] } as Everywhere;
  assert.deepEqual(removable(entry).map(({ device }) => device.id), ['other']);
});
