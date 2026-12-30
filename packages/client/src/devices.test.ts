import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Device, Permissions } from '@pocketop/protocol';

import type { State } from './connection.ts';
import { atMost, everywhere, NO_RIGHTS, type Place, removeEverywhere, share } from './devices.ts';
import { parsePairingLinks } from './link.ts';

const HOST = { ...NO_RIGHTS, kill: true, invite: true };
const ALL = atMost({ kill: true, services: true, alerts: true, logs: true, settings: true, invite: true }, { ...HOST, services: true, alerts: true, logs: true, settings: true });

function place(name: string, permissions: Permissions, asked: unknown[] = []): Place {
  return {
    id: name,
    name,
    connection: {
      state: { permissions, device: `own-${name}` } as State,
      devices: async () => [],
      async invite(rights) {
        if (!permissions.invite) throw new Error('no');
        asked.push([name, rights]);
        return { hosts: ['100.64.0.7:7677'], fingerprint: 'f'.repeat(43), code: 'c'.repeat(22), name: 'its own name' };
      },
      act: async (request) => void asked.push([name, request]),
    },
  };
}

const device = (id: string, name: string, more: Partial<Device> = {}): Device => ({
  id,
  name,
  permissions: NO_RIGHTS,
  paired: 0,
  lastSeen: null,
  online: false,
  person: null,
  ...more,
});

test('shares what each machine allows, in one link', async () => {
  const asked: unknown[] = [];
  const own = { ...place('laptop', ALL, asked), onlyLook: true };
  const { link, count, left } = await share([place('atlas', HOST, asked), place('zeus', NO_RIGHTS), own], ALL);
  assert.deepEqual(asked, [
    ['atlas', HOST],
    ['laptop', NO_RIGHTS],
  ]);
  assert.equal(count, 2);
  assert.deepEqual(left, [{ name: 'zeus', why: 'no' }]);
  const links = parsePairingLinks(link!);
  assert.ok(typeof links === 'object');
  assert.deepEqual(links.map(({ name }) => name), ['atlas', 'laptop']);
  assert.equal((await share([place('zeus', NO_RIGHTS)], ALL)).link, null);
});

test('finds a device on all machines and removes it where it may', async () => {
  const asked: unknown[] = [];
  const atlas = place('atlas', HOST, asked);
  const zeus = place('zeus', HOST, asked);
  const found = everywhere([
    { place: atlas, devices: [device('1', 'Tablet', { lastSeen: 5 }), device('own-atlas', 'Pixel')] },
    { place: zeus, devices: [device('2', 'Tablet', { online: true, lastSeen: 9 }), device('3', 'Work', { permissions: ALL }), device('4', 'Book', { person: 'maya' })] },
  ]);
  assert.deepEqual(
    found.map(({ name, own, online, lastSeen, places }) => [name, own, online, lastSeen, places.length]),
    [
      ['Pixel', true, false, null, 1],
      ['Book', false, false, null, 1],
      ['Tablet', false, true, 9, 2],
      ['Work', false, false, null, 1],
    ],
  );
  assert.deepEqual(await removeEverywhere(found[2]!), []);
  assert.deepEqual(asked, [
    ['atlas', { type: 'revoke', device: '1' }],
    ['zeus', { type: 'revoke', device: '2' }],
  ]);
  for (const [index, why] of [[1, /device of maya/], [3, /may do more/]] as const) {
    const left = await removeEverywhere(found[index]!);
    assert.match(left[0]!.why, why);
  }
  assert.equal(asked.length, 2, 'nothing was asked that is refused anyway');
});
