import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { parsePairingLink, splitHost } from './link.ts';

const F = 'f'.repeat(43);
const C = 'c'.repeat(22);
const good = `pocketop://pair?v=1&h=100.64.0.7:7677&f=${F}&c=${C}&n=work%20station`;

test('reads a link', () => {
  assert.deepEqual(parsePairingLink(`  ${good}\n`), {
    hosts: ['100.64.0.7:7677'],
    fingerprint: F,
    code: C,
    name: 'work station',
  });
});

test('agrees with the agent', () => {
  const file = new URL('../../../../docs/protocol-vectors.json', import.meta.url);
  const { link, fingerprint } = JSON.parse(readFileSync(file, 'utf8'));
  const { hosts, code, name } = link;
  assert.deepEqual(parsePairingLink(link.text), { hosts, fingerprint, code, name });
});

test('keeps the order of several addresses', () => {
  const link = parsePairingLink(good.replace('&f=', '&h=%5Bfd7a::1%5D:7677&h=box.lan:1&f='));
  assert.ok(typeof link === 'object');
  assert.deepEqual(link.hosts, ['100.64.0.7:7677', '[fd7a::1]:7677', 'box.lan:1']);
  assert.deepEqual(splitHost(link.hosts[1]!), { host: 'fd7a::1', port: 7677 });
});

test('says what is wrong with a link', () => {
  const problem = (link: string) => {
    const result = parsePairingLink(link);
    assert.equal(typeof result, 'string', link);
    return result as string;
  };
  assert.match(problem('https://example.com/pair?v=1'), /not a Pocketop pairing link/);
  assert.match(problem(good.replace('v=1', 'v=2')), /newer version/);
  for (const [part, broken] of [
    [F, 'short'],
    [C, `${C}x`],
    ['&h=100.64.0.7:7677', ''],
    [':7677', ''],
    [':7677', ':0'],
    [':7677', ':70000'],
    ['100.64.0.7', 'user@host'],
    ['100.64.0.7', 'host%2Fpath'],
  ]) {
    assert.match(problem(good.replace(part!, broken!)), /incomplete/, broken);
  }
});

test('a name cannot hide or reorder text', () => {
  const link = parsePairingLink(good.replace('work%20station', `a%E2%80%AEb%0A${'x'.repeat(100)}`));
  assert.ok(typeof link === 'object');
  assert.equal(link.name, `ab${'x'.repeat(62)}`);
  const unnamed = parsePairingLink(good.replace('work%20station', ''));
  assert.ok(typeof unnamed === 'object');
  assert.equal(unnamed.name, '100.64.0.7:7677');
});
