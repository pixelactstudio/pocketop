import assert from 'node:assert/strict';
import test from 'node:test';

import { waysTo, waysWords } from './ways.ts';

const machine = { id: 'a', name: 'atlas', hosts: ['192.168.1.20:7677', '100.84.12.31:7677', '[fd7a:115c:a1e0::1]:7677'], ssh: 'me@atlas' };
const over = (via: string | null, device = 'x', status: 'online' | 'offline' = 'online') => waysTo(machine, { status, device, via });

test('the way in use comes first', () => {
  const ways = over('[fd7a:115c:a1e0::1]:7677');
  assert.equal(waysWords(ways), 'Tailscale, also Local network, SSH');
  assert.deepEqual(ways[0]!.to, [
    { text: '[fd7a:115c:a1e0::1]:7677', isUsed: true },
    { text: '100.84.12.31:7677', isUsed: false },
  ]);
  assert.equal(waysWords(over('me@atlas', 'ssh')), 'SSH, also Local network, Tailscale');
  // One that the list does not have yet.
  assert.equal(waysWords(over('8.8.8.8:7677')), 'Direct, also Local network, Tailscale, SSH');
});

test('without a connection, none is in use', () => {
  assert.equal(waysWords(over('me@atlas', 'ssh', 'offline')), null);
  assert.equal(over('me@atlas', 'ssh', 'offline').length, 3);
  assert.equal(waysWords(waysTo({ id: 'this', name: 'a' }, { status: 'online', device: 'this', via: null })), null);
});
