import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Event, Port } from '@pocketop/protocol';

import { byProgram, isFresh, groupPorts, lastFirst, placeName, placeOf, wayTo, type OpenPort } from './addresses.ts';
import { isLongterm, LONGTERM_CHECKED, shortKernel } from './kernels.ts';
import { inOrder, matching, movedTo, slotAt, tagsOf, type Listed } from './order.ts';

test('where an address leads', () => {
  for (const [place, addresses] of [
    ['tailscale', ['100.64.0.0', '100.127.255.255', 'fd7a:115c:a1e0::7', '[fd7a:115c:a1e0:ab12::7]', '::ffff:100.84.12.7']],
    ['private', ['10.1.2.3', '172.16.0.1', '172.31.0.1', '192.168.1.24', '169.254.0.1', 'fd00::1', 'fe80::1%eth0']],
    ['public', ['100.63.0.1', '100.128.0.1', '172.32.0.1', '192.169.0.1', '203.0.113.9', '2001:db8::1', 'vault.example.net']],
    ['machine', ['127.0.0.1', '127.0.0.53', '::1', '::ffff:127.0.0.1']],
    ['all', ['0.0.0.0', '::', '*']],
  ] as const) {
    for (const address of addresses) assert.equal(placeOf(address), place, address);
  }
  assert.equal(placeName('192.168.1.24'), 'Local network');
  assert.equal(placeName('203.0.113.9'), null);
  assert.equal(wayTo('[fd7a:115c:a1e0::7]:7677'), 'Tailscale, fd7a:115c:a1e0::7');
  assert.equal(wayTo('192.168.1.20:7677'), 'Direct, 192.168.1.20');
});

test('open ports by who can reach them', () => {
  const port = (address: string, port: number, process: string): Port => ({ protocol: 'tcp', address, port, pid: 1, process });
  const event = (time: number, message: string): Event => ({
    time, kind: 'port', severity: 'info', subject: 'TCP port 3000', message, about: null,
  });
  const groups = groupPorts(
    [port('127.0.0.1', 3000, 'node'), port('::', 443, 'nginx'), port('0.0.0.0', 443, 'nginx'), port('0.0.0.0', 22, 'sshd'), port('100.84.12.1', 3000, 'node')],
    [event(5, 'node opened TCP port 3000 to the network'), event(9, 'node opened TCP port 3000 to this machine')],
  );
  assert.deepEqual(
    groups.map(({ place, addresses, ports }) => [place, addresses.length, ports.map(({ port, opened }) => [port, opened])]),
    [
      ['all', 2, [[22, null], [443, null]]],
      ['tailscale', 1, [[3000, 5]]],
      ['machine', 1, [[3000, 9]]],
    ],
  );
});

test('a program with several ports is one entry', () => {
  const open = (port: number, process: string | null, protocol: 'tcp' | 'udp' = 'tcp'): OpenPort => ({ protocol, address: '::', port, pid: 1, process, opened: null });
  const found = byProgram([open(22, 'sshd'), open(443, 'web'), open(444, 'web'), open(5353, 'dns'), open(5353, 'dns', 'udp'), open(8000, 'web'), open(8001, 'web'), open(8002, 'web')]);
  assert.deepEqual(
    found.map(({ ports, protocols, numbers }) => [ports.length, protocols, numbers]),
    [
      [1, 'tcp', '22'],
      [5, 'tcp', '443, 444, 8000 to 8002'],
      [2, 'tcp, udp', '5353'],
    ],
  );
});

test('what opened with the machine is not new', () => {
  const at = (opened: number | null): OpenPort => ({ protocol: 'tcp', address: '::', port: 1, pid: 1, process: 'a', opened });
  const [yesterday, booted, minute] = [1000, 5_000_000, 60_000];
  assert.ok(!isFresh(at(null), yesterday, booted));
  assert.ok(!isFresh(at(booted + 2 * minute), yesterday, booted));
  assert.ok(isFresh(at(booted + 20 * minute), yesterday, booted));
  assert.ok(!isFresh(at(500), yesterday, 0));
});

test('longterm kernels', () => {
  assert.equal(shortKernel('6.12.63-amd64'), '6.12');
  assert.equal(shortKernel('25H2'), '25H2');
  assert.ok(isLongterm('6.12.63-amd64', 'Debian 13'));
  assert.ok(!isLongterm('6.1', 'macOS 26') && !isLongterm('25H2', 'Windows 11') && !isLongterm(null, 'Debian'));
  assert.ok(!isLongterm('6.120.1', 'Debian 13') && !isLongterm('7.0.0-22-generic', 'Ubuntu 26.04'));
  assert.match(LONGTERM_CHECKED, /^\d{4}-\d\d-\d\d$/);
});

test('the order of the machines', () => {
  const machine = (name: string, parts: Partial<Listed> = {}): Listed => ({ name, tags: [], status: 'online', mark: null, ...parts });
  const all = [
    machine('drift', { status: 'offline', mark: { severity: 'critical', isNew: true } }),
    machine('pico', { tags: ['home'] }),
    machine('nova', { tags: ['home', 'desk'] }),
    machine('atlas', { mark: { severity: 'warning', isNew: true } }),
    machine('forge', { mark: { severity: 'critical', isNew: false } }),
  ];
  const names = (some: Listed[]) => some.map(({ name }) => name).join(' ');
  assert.equal(names(inOrder(all)), 'forge atlas nova pico drift');
  assert.equal(names(inOrder([...all, machine('box', { status: 'connecting' })])), 'forge atlas box nova pico drift');
  assert.equal(names(matching(all, ' HOM')), 'pico nova');
  assert.equal(matching(all, '').length, 5);
  assert.deepEqual(tagsOf(all), [{ tag: 'desk', machines: 1 }, { tag: 'home', machines: 2 }]);
});

test('the order of the user', () => {
  const offline: Listed = { name: 'b', tags: [], status: 'offline', mark: null };
  const online: Listed = { name: 'a', tags: [], status: 'online', mark: null };
  assert.deepEqual(inOrder([offline, online], true), [offline, online]);
  assert.deepEqual(movedTo(['a', 'b', 'c'], 'a', 'c'), ['b', 'c', 'a']);
  assert.deepEqual(movedTo(['a', 'b', 'c'], 'c', 'a'), ['c', 'a', 'b']);
  assert.deepEqual(movedTo(['a', 'b'], 'a', 'gone'), ['a', 'b']);
  const heights = [100, 60, 100];
  assert.equal(slotAt(heights, 0, 0), 0);
  assert.equal(slotAt(heights, 0, 30), 0);
  assert.equal(slotAt(heights, 0, 31), 1);
  assert.equal(slotAt(heights, 0, 999), 2);
  assert.equal(slotAt(heights, 2, -31), 1);
  assert.equal(slotAt(heights, 2, -999), 0);
});

test('starts with the address that worked the last time', () => {
  const hosts = ['a:1', 'b:1', 'c:1'];
  assert.deepEqual(lastFirst(hosts, 'c:1'), ['c:1', 'a:1', 'b:1']);
  assert.deepEqual(lastFirst(hosts, 'old:1'), hosts);
  assert.deepEqual(lastFirst(hosts, undefined), hosts);
});
