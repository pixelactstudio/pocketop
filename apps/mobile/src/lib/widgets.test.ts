import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { EMPTY_NOTIFICATIONS, follow, ignore, type Notifications } from './notifications.ts';
import type { Curve, Reading } from './reading.ts';
import { valuesOf, widgetData, type WidgetSource } from './widgets.ts';

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const HOUR = 3_600_000;
/** 08:14 in UTC, so that the file is the same everywhere. */
const NOW = 1_766_477_640_000;

const curve = (...values: number[]): Curve => values.map((value, index) => [NOW - (values.length - index) * 900_000, value]);
const reading: Reading = {
  time: NOW,
  system: 'Ubuntu 26.04',
  kernel: '6.17',
  cpu: 34.2,
  peak: 92,
  memory: { used: 39 * GB, total: 64 * GB },
  disk: { mount: '/srv/media', used: 91, total: 100 },
  network: { down: 8.4 * MB, up: 1.9 * MB },
  disks: { read: 214 * MB, written: 61 * MB },
  battery: { percent: 64, state: 'discharging', watts: 9, secondsLeft: 12_000 },
  day: {
    cpu: curve(8, 12, 92, 34),
    memory: curve(50, 61),
    disk: curve(91, 91),
    down: curve(5, 8e6),
    up: curve(1, 2e6),
    read: curve(3, 4),
    written: curve(1, 2),
    battery: curve(80, 64),
  },
  programs: [
    { name: 'jellyfin', parts: [20, 25] },
    { name: 'postgres', parts: [12, 14] },
    { name: 'immich', parts: [6, 8] },
    { name: 'nginx', parts: [3, 3] },
    { name: 'sshd', parts: [1, 2] },
  ],
};
const source = (name: string, parts: Partial<WidgetSource> = {}): WidgetSource => ({
  id: `id-${name}`,
  name,
  lastSeen: NOW,
  reading,
  away: false,
  ...parts,
});
const tell = { on: true, critical: true, warnings: true, services: true, ended: true };
const hear = (state: Notifications, machine: string, ...alerts: Parameters<typeof follow>[1]['alerts']) =>
  follow(state, { machine, time: NOW, alerts, events: [] }, tell, NOW).state;
const nginx = {
  rule: 'service failed',
  subject: 'nginx.service',
  severity: 'critical' as const,
  message: 'Service nginx: failed',
  since: NOW - HOUR,
};
const media = {
  rule: 'disk almost full',
  subject: '/srv/media',
  severity: 'warning' as const,
  message: 'Disk /srv/media: 91% used',
  since: NOW - 30 * HOUR,
};
const info = { ...nginx, rule: 'busy', severity: 'info' as const };

test('writes the values as in the design', () => {
  const values = valuesOf(reading);
  const words = Object.entries(values).map(([name, value]) => [name, value!.number, value!.unit, value!.beside].join(' | '));
  assert.deepEqual(words, [
    'cpu | 34 | % | Peak 92%',
    'memory | 39.0 | GB | of 64 GB',
    'disk | 91 | % | /srv/media',
    'network | 8.4 | MB/s down | 1.9 up',
    'disks | 214 | MB/s read | 61 written',
    'battery | 64 | % | 3 h 20 min left',
  ]);
  const slow = valuesOf({ ...reading, network: { down: 2 * MB, up: 5 * 1024 } });
  assert.equal(slow.network!.beside, '5 kB/s up');
  const full = valuesOf({ ...reading, battery: { percent: 100, state: 'full', watts: null, secondsLeft: null } });
  assert.deepEqual([full.battery!.beside, full.battery!.charging], ['Full', false]);
  assert.equal(valuesOf(null).cpu, null);
});

test('what fired comes first, and what was not reached comes last', () => {
  const machines = [source('pico'), source('drift', { away: true }), source('atlas'), source('forge'), source('nova')];
  let state = hear(EMPTY_NOTIFICATIONS, 'id-forge', nginx, info);
  state = hear(state, 'id-atlas', media);
  const names = (list: WidgetSource[], at = state) => widgetData('dark', list, at, NOW).machines.map(({ name }) => name);
  assert.deepEqual(names(machines), ['forge', 'atlas', 'nova', 'pico', 'drift']);
  const nobody = machines.map((machine) => ({ ...machine, away: true }));
  assert.deepEqual(names(nobody), ['forge', 'atlas', 'drift', 'nova', 'pico'], 'then the last values count');
  const ignored = ignore(state, state.notes.find(({ rule }) => rule === nginx.rule)!, 'day', NOW);
  assert.deepEqual(names(machines, ignored), ['atlas', 'forge', 'nova', 'pico', 'drift']);
});

test('the layers of the memory stand on everything else and never reach above the whole', () => {
  const layers = (memory: number[], ...programs: number[][]) =>
    valuesOf({
      ...reading,
      day: { ...reading.day, memory: curve(...memory) },
      programs: programs.map((parts, index) => ({ name: `${index}`, parts })),
    }).memory!.layers;
  assert.deepEqual(layers([50, 61], [20, 25], [12.3, 14]), [[30, 36], [17.7, 22]]);
  // Shared memory counts for each program.
  assert.deepEqual(layers([50], [40], [30], [5]), [[35], [5], [0]]);
  assert.deepEqual(layers([50, 60], [10]), [[40, 60]], 'nothing is known of the second point');
  assert.deepEqual([valuesOf({ ...reading, programs: null }).memory!.layers, valuesOf(reading).cpu!.layers], [[], []]);
});

/** Kotlin reads the same file in WidgetDataTest.kt, so both sides agree about the form. */
test('writes the file that the widgets read', () => {
  let state = hear(EMPTY_NOTIFICATIONS, 'id-forge', nginx);
  state = hear(state, 'id-atlas', media);
  const machines = [
    source('atlas'),
    source('forge', { reading: { ...reading, cpu: 3, battery: null } }),
    source('drift', { away: true, lastSeen: NOW - 2 * HOUR, reading: { ...reading, time: NOW - 2 * HOUR } }),
    source('new', { reading: null }),
  ];
  const sample = new URL('../../modules/pocketop-phone/android/src/test/resources/widgets.json', import.meta.url);
  assert.deepEqual(widgetData('system', machines, state, NOW), JSON.parse(readFileSync(sample, 'utf8')));
});
