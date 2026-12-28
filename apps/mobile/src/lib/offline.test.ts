import assert from 'node:assert/strict';
import { test } from 'node:test';

import { addressOf, answerOf, checksFor, nextTry } from './offline.ts';

const lan = { host: '192.168.1.34:7677', reason: 'network' };
const tailnet = { host: '[fd7a:115c:a1e0::1]:7677', reason: 'network' };
const titles = (...tried: (typeof lan)[]) => checksFor('drift', tried).map(({ title }) => title);

test('says what was tried', () => {
  assert.deepEqual([lan, tailnet].map(addressOf), ['192.168.1.34', 'fd7a:115c:a1e0::1']);
  assert.deepEqual(['network', 'certificate', 'something'].map((reason) => answerOf({ host: '', reason })), ['No answer', 'Another computer', 'Refused']);
  assert.deepEqual([nextTry(12_500, 1000), nextTry(1000, 1000), nextTry(null, 0)], ['Trying again in 12 s', 'Trying now', 'Trying now']);
});

test('says what to check, and names Tailscale only where it is used', () => {
  assert.deepEqual(titles(lan), ['Is drift on and awake?', 'Same network as this phone?', 'Does Pocketop run there?']);
  assert.equal(checksFor('drift', [lan])[1]!.second, undefined);
  assert.match(checksFor('drift', [lan, tailnet])[1]!.second!, /Tailscale/);
  assert.equal(titles(tailnet)[1], 'Is Tailscale on?');
  assert.equal(titles({ ...lan, reason: 'certificate' }, tailnet)[0], 'Did drift get a new address?');
  assert.deepEqual(titles({ ...lan, reason: 'limit' }), ['Wait a minute']);
});
