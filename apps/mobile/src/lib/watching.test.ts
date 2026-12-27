import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AlertRule, Event } from '@pocketop/protocol';

import { NOTHING, type Live } from './live.ts';
import { boundsOf, laneName, nearestTrack, optionValue, presentText, stateFirings, stepOf, thin, typedNumber, unitWord, withLimit } from './watching.ts';

const GB = 1024 ** 3;

test('values beside what can be watched', () => {
  const disks = [
    { mount: '/', total: 100 * GB, used: 40 * GB },
    { mount: '/srv', total: 1000 * GB, used: 900 * GB },
  ];
  const containers = [{ name: 'a', running: true }, { name: 'b', running: false }];
  const live = { ...NOTHING, disks, containers } as unknown as typeof NOTHING;
  assert.equal(optionValue(live, 'disk.used_percent', '', 'C'), '90%');
  assert.equal(optionValue(live, 'disk.used_percent', '/', 'C'), '40%');
  assert.equal(optionValue(live, 'disk.free_bytes', '', 'C'), '60.0 GB');
  assert.equal(optionValue(live, 'container stopped', '', 'C'), '1 of 2 now');
  assert.equal(optionValue(live, 'cpu.watts', '', 'C'), undefined);
  assert.equal(laneName('disk.used_percent', '/'), 'Disk /');
  assert.equal(laneName('memory.used_percent', ''), 'Memory');
});

test('the scale of the graph of a rule', () => {
  assert.deepEqual(boundsOf('disk.used_percent', [85, 91], 90), { bottom: 80, top: 100 });
  assert.deepEqual(boundsOf('cpu.used_percent', [3, 99], 70), { bottom: 0, top: 100 });
  assert.deepEqual(boundsOf('temperature.celsius', [40, 80], 97), { bottom: 30, top: 110 });
  assert.deepEqual(boundsOf('disk.free_bytes', [500 * GB], 10 * GB), { bottom: 0, top: 1000 * GB });
  assert.deepEqual(boundsOf('cpu.load', [], null), { bottom: 0, top: 1 });
  assert.deepEqual(boundsOf('battery.watts', [3], -5), { bottom: -5, top: 5 });
  assert.equal(boundsOf('disk.used_percent', [40], -5).bottom, -5);
  assert.equal(stepOf('disk.used_percent', 100), 1);
  assert.equal(stepOf('disk.free_bytes', 1000 * GB), 5 * GB);
});

test('a moved limit keeps the text of the condition', () => {
  assert.equal(typedNumber('disk.free_bytes', 1.5 * GB, 'GB'), '1.5');
  assert.equal(
    withLimit('temperature.celsius > 97 and temperature.celsius < 120', 85),
    'temperature.celsius > 85 and temperature.celsius < 120',
  );
  assert.equal(
    withLimit('disk["/a>1"].free_bytes<2GB and disk.used_percent > 97', 3 * GB),
    'disk["/a>1"].free_bytes<3GB and disk.used_percent > 97',
  );
  assert.equal(withLimit('network.up_rate > 5MB/s', 7 * 1024 ** 2), 'network.up_rate > 7MB/s');
  assert.equal(withLimit('something later', 1), 'something later');
});

test('what is drawn keeps what stands out', () => {
  const points = [1, 9, 2, 3, 0, 4].map((value) => ({ value }));
  assert.deepEqual(thin(points, 3, false).map(({ value }) => value), [9, 3, 4]);
  assert.deepEqual(thin(points, 3, true).map(({ value }) => value), [1, 2, 0]);
  const tracks = [
    { name: 'a', times: [0], values: [[50]] },
    { name: 'b', times: [0], values: [[90]] },
  ];
  assert.equal(nearestTrack(tracks, false)!.name, 'b');
  assert.equal(nearestTrack(tracks, true)!.name, 'a');
});

test('how often a container or a service would have fired', () => {
  const MINUTE = 60_000;
  const event = (kind: 'service' | 'container', subject: string, minute: number, what: string): Event => ({
    time: minute * MINUTE,
    kind,
    severity: 'info',
    subject,
    message: `${subject} ${what}`,
    about: null,
  });
  const range = { from: 0, to: 100 * MINUTE };
  const events = [
    event('container', 'shop', 10, 'stopped'),
    event('container', 'shop', 20, 'started'),
    event('container', 'shop', 50, 'stopped'),
    event('container', 'shop', 51, 'started'),
    event('service', 'nginx.service', 90, 'failed'),
  ];
  const running = () => 'running' as const;
  const found = stateFirings(events, { state: 'container stopped', which: 'shop' }, 5 * MINUTE, range, running);
  assert.deepEqual(found, [{ name: 'shop', from: 10 * MINUTE, to: 20 * MINUTE, isOver: true }]);
  const failed = stateFirings(events, { state: 'service failed', which: '' }, 0, range, () => 'failed');
  assert.deepEqual(failed, [{ name: 'nginx.service', from: 90 * MINUTE, to: 100 * MINUTE, isOver: false }]);
  assert.equal(stateFirings(events, { state: 'service stopped', which: 'nginx' }, 0, range, () => 'failed').length, 1);
  // It never changed, and is stopped now.
  assert.equal(stateFirings([], { state: 'container stopped', which: 'db' }, MINUTE, range, () => 'stopped').length, 1);
});

test('an alert that fires says the value as it is now', () => {
  const rule = (when: string, message: string | null = null): AlertRule => ({
    source: 'own',
    on: true,
    goesTo: [],
    settings: { name: 'r', when, lasting: null, severity: 'warning', cooldown: null, notify: null, except: [], message },
  });
  const live = {
    ...NOTHING,
    memory: { total: 100, used: 70, available: 30, swapTotal: 0, swapUsed: 0 },
    disks: [{ mount: '/', total: 100 * GB, used: 96 * GB, readRate: 0, writeRate: 0 }],
  } as Live;
  const said = (subject: string, message: string, when: string, own?: string) =>
    presentText({ subject, message }, rule(when, own ?? null), live, 'C');
  assert.equal(said('', 'Memory: 44% used', 'memory.used_percent > 10'), 'Memory: 70% used');
  assert.equal(said('/', 'Disk /: 92% used', 'disk.used_percent["/"] > 50'), 'Disk /: 96% used');
  assert.equal(said('/', 'Disk /: 9.0 GB free', 'disk.free_bytes < 10GB'), 'Disk /: 4.0 GB free');
  // Two numbers, a text of its own, a thing that is gone or not named: as the agent said it.
  assert.equal(said('/', 'Disk /: 92% used, 8 GB free', 'disk.used_percent > 90 and disk.free_bytes < 10GB'), 'Disk /: 92% used, 8 GB free');
  assert.equal(said('', 'Full: 44% used', 'memory.used_percent > 10', 'Full: {value}'), 'Full: 44% used');
  assert.equal(said('/srv', 'Disk /srv: 92% used', 'disk.used_percent > 50'), 'Disk /srv: 92% used');
  assert.equal(said('', 'Disk /srv: 92% used', 'disk.used_percent > 50'), 'Disk /srv: 92% used');
  assert.equal(presentText({ subject: '', message: 'Memory: 44% used' }, null, live, 'C'), 'Memory: 44% used');
});

test('the word behind the number of an alert', () => {
  assert.equal(unitWord('disk.used_percent'), 'used');
  assert.equal(unitWord('disk.inodes_used_percent'), 'of inodes');
  assert.equal(unitWord('disk.busy_percent'), 'busy');
});
