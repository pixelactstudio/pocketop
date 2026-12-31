import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { test } from 'node:test';

import { EMPTY_NOTIFICATIONS, follow, ignore, type Notifications } from './notifications.ts';
import type { Curve, Reading } from './reading.ts';
import { valuesOf, widgetData, type WidgetSource } from './widgets.ts';

const TB = 1024 ** 4;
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
  disk: { mount: '/srv/media', used: 14.6 * TB, total: 16 * TB },
  otherDisks: [
    { mount: '/', used: 1.3 * TB, total: 1.8 * TB },
    { mount: '/backup', used: 2.64 * TB, total: 8 * TB },
  ],
  network: { down: 8.4 * MB, up: 1.9 * MB },
  disks: { read: 214 * MB, written: 61 * MB },
  battery: { percent: 64, state: 'discharging', watts: 9, secondsLeft: 12_000, health: null, cycles: null },
  day: {
    cpu: curve(8, 12, 92, 34),
    memory: curve(50, 61),
    disk: curve(91, 91),
    down: curve(5, 8e6),
    up: curve(1, 2e6),
    read: curve(3, 4),
    written: curve(1, 2),
    battery: curve(80, 64),
    heat: curve(55, 61),
    power: curve(80, 114),
  },
  programs: [
    { name: 'jellyfin', parts: [20, 25] },
    { name: 'postgres', parts: [12, 14] },
    { name: 'immich', parts: [6, 8] },
    { name: 'nginx', parts: [3, 3] },
    { name: 'sshd', parts: [1, 2] },
  ],
  heat: { now: 61, peak: 78 },
  power: { now: 114.4, peak: 377, tooOld: false },
  busiest: {
    cpu: [
      { name: 'ffmpeg', inside: 'jellyfin', cpu: 610, memory: 3.9 * GB },
      { name: 'postgres', inside: 'postgresql.service', cpu: 150, memory: 8.6 * GB },
      { name: 'node', inside: null, cpu: 100, memory: 300 * MB },
    ],
    memory: [
      { name: 'ollama', inside: null, cpu: 5, memory: 14.2 * GB },
      { name: 'postgres', inside: 'postgresql.service', cpu: 150, memory: 8.6 * GB },
      { name: 'node', inside: null, cpu: 100, memory: 300 * MB },
    ],
  },
  picked: [
    { pick: 'container jellyfin', state: 'running', since: null, image: 'jellyfin/jellyfin' },
    { pick: 'service postgresql.service', state: 'running', since: NOW - 30 * HOUR },
    { pick: 'service backup.service', state: 'stopped', since: NOW - 3 * HOUR },
  ],
};
/** Everything that fails, for the widget with the services. */
const failing: Reading['picked'] = [
  { pick: 'service mariadb.service', state: 'running', since: NOW - HOUR },
  { pick: 'container shop', state: 'gone', since: null },
  { pick: 'service nginx.service', state: 'failed', since: NOW - HOUR },
  { pick: 'container redis', state: 'unknown', since: null },
];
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
    'heat | 61 | °C | Peak 78 °C',
    'power | 114 | W | Peak 377 W',
    'battery | 64 | % | 3 h 20 min left',
  ]);
  const slow = valuesOf({ ...reading, network: { down: 2 * MB, up: 5 * 1024 } });
  assert.equal(slow.network!.beside, '5 kB/s up');
  const full = valuesOf({ ...reading, battery: { percent: 100, state: 'full', watts: null, secondsLeft: null, health: null, cycles: null } });
  assert.deepEqual([full.battery!.beside, full.battery!.charging], ['Full', false]);
  assert.equal(valuesOf(null).cpu, null);
  const warm = valuesOf(reading, 'F').heat!;
  assert.deepEqual([warm.number, warm.unit, warm.beside], ['142', '°F', 'Peak 172 °F']);
});

const machineOf = (parts: Partial<Reading>) =>
  widgetData({ theme: 'dark', scale: 'C' }, [source('atlas', { reading: { ...reading, ...parts } })], EMPTY_NOTIFICATIONS, NOW).machines[0]!;

test('says why a machine has no value, but not for what nobody has asked', () => {
  const none = { now: null, peak: null };
  const { missing, values } = machineOf({ disk: null, battery: null, heat: none, power: { ...none, tooOld: false } });
  assert.deepEqual(missing, { disk: 'No disks', battery: 'No battery', heat: 'No temperature sensor', power: 'Not measured' });
  assert.deepEqual([values.heat, values.power], [null, null]);
  assert.equal(machineOf({ power: { ...none, tooOld: true } }).missing.power, 'Needs a newer Pocketop');
  const old = machineOf({ heat: undefined, power: undefined, otherDisks: undefined, busiest: undefined, picked: undefined });
  assert.deepEqual([old.missing, old.disks.length, old.programs, old.services], [{}, 1, null, []]);
});

test('writes disks, programs and services as in the design', () => {
  const { disks, programs, services } = machineOf({});
  assert.deepEqual(disks.map(({ name, used, free }) => [name, used, free].join(' | ')), [
    '/srv/media | 91% | 1.4 TB free',
    '/ | 72% | 512 GB free',
    '/backup | 33% | 5.4 TB free',
  ]);
  assert.equal(disks[0]!.link, 'pocketop:///machine/id-atlas/disk?mount=%2Fsrv%2Fmedia');
  assert.deepEqual(programs!.cpu.rows.map(({ name, value, short }) => [name, value, short]), [
    ['ffmpeg', '6.1 cores', '6.1'],
    ['postgres', '1.5 cores', '1.5'],
    ['node', '1.0 cores', '1.0'],
  ]);
  assert.deepEqual([programs!.memory.unit, programs!.memory.rows.map(({ value, short }) => [value, short])], [
    'GB',
    [['14.2 GB', '14.2'], ['8.6 GB', '8.6'], ['300 MB', '0.3']],
  ]);
  const small = machineOf({ busiest: { cpu: [], memory: [{ name: 'sshd', inside: null, cpu: 0, memory: 80 * MB }] } });
  assert.deepEqual([small.programs!.memory.unit, small.programs!.memory.rows[0]!.short], ['MB', '80.0']);
  assert.deepEqual(services.map(({ name, state }) => [name, state]), [
    ['jellyfin', 'running'],
    ['postgresql', 'running'],
    ['backup', 'stopped'],
  ]);
  assert.equal(services[1]!.link, 'pocketop:///machine/id-atlas/service?name=postgresql.service');
  assert.deepEqual(services.map(({ mark }) => mark!.filled), [true, true, false]);
});

test('names from a machine can break neither the file nor a link', () => {
  const name = 'a\u202e&b=c\ud800\u0000';
  const { disks, programs, services } = machineOf({
    disk: { mount: name, used: 1, total: 2 },
    busiest: { cpu: [{ name, inside: name, cpu: 1, memory: 1 }], memory: [] },
    picked: [{ pick: `service ${name}`, state: 'running', since: null }, { pick: 'user root', state: 'running', since: null }],
  });
  assert.equal(services.length, 1);
  for (const { name: shown, link } of [disks[0]!, programs!.cpu.rows[0]!, services[0]!]) {
    assert.doesNotMatch(shown, /[\u0000-\u001f\u202e]/);
    assert.match(link, /=a%E2%80%AE%26b%3Dc%EF%BF%BD%00$/);
  }
});

test('what fired comes first, and what was not reached comes last', () => {
  const machines = [source('pico'), source('drift', { away: true }), source('atlas'), source('forge'), source('nova')];
  let state = hear(EMPTY_NOTIFICATIONS, 'id-forge', nginx, info);
  state = hear(state, 'id-atlas', media);
  const names = (list: WidgetSource[], at = state) => widgetData({ theme: 'dark', scale: 'C' }, list, at, NOW).machines.map(({ name }) => name);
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
    source('forge', { reading: { ...reading, cpu: 3, battery: null, picked: failing } }),
    source('drift', { away: true, lastSeen: NOW - 2 * HOUR, reading: { ...reading, time: NOW - 2 * HOUR } }),
    source('new', { reading: null }),
  ];
  // To write it again after a change of the form: SAMPLE=1 node --test src/lib/widgets.test.ts
  const sample = new URL('../../modules/pocketop-phone/android/src/test/resources/widgets.json', import.meta.url);
  const data = widgetData({ theme: 'system', scale: 'C' }, machines, state, NOW);
  if (process.env.SAMPLE) writeFileSync(sample, `${JSON.stringify(data, null, 1)}\n`);
  assert.deepEqual(data, JSON.parse(readFileSync(sample, 'utf8')));
});
