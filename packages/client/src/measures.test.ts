import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AlertRule, DiskHealth, Program } from '@pocketop/protocol';

import { testsOf } from './condition.ts';
import {
  addressLine,
  appName,
  batteryWords,
  diskLimit,
  diskWords,
  healthFacts,
  healthRow,
  holes,
  inUnit,
  kernelName,
  loadText,
  memoryParts,
  momentText,
  processorFacts,
  processorName,
  ticksOf,
  together,
  topApps,
  trafficPer,
  watchedWords,
} from './measures.ts';

const HOUR = 3_600_000;
/** Wednesday 23 December 2026, 08:14. */
const NOW = new Date(2026, 11, 23, 8, 14).getTime();
const used = (name: string, cpuMs: number, memory: number) => ({
  name,
  cpuMs,
  memory,
  readBytes: 0,
  writtenBytes: 0,
  downBytes: 0,
  upBytes: 0,
});

test('words for load, kernel and moments', () => {
  assert.equal(loadText(11.23), '11.2');
  assert.equal(loadText(0.1), '0.10');
  assert.equal(kernelName('6.12.63-amd64', 'Debian 13'), 'Linux 6.12');
  assert.equal(kernelName('25H2', 'Windows 11 Pro'), '25H2');
  assert.equal(momentText('Day', NOW), '08:14');
  assert.equal(momentText('Week', NOW), 'Wed 08:14');
  assert.equal(momentText('Year', NOW), '23 Dec');
});

test('ticks stand at round times and not at the edges', () => {
  const day = ticksOf('Day', { from: NOW - 24 * HOUR, to: NOW });
  assert.deepEqual(day.ticks.map((tick) => tick.label), ['12:00', '18:00', '00:00', '06:00']);
  const week = ticksOf('Week', { from: NOW - 7 * 24 * HOUR, to: NOW });
  assert.equal(week.ticks[0]!.label, 'Thu');
  assert.equal(week.upright!.length, 7);
  const year = ticksOf('Year', { from: NOW - 365 * 24 * HOUR, to: NOW });
  assert.deepEqual(year.ticks.map((tick) => tick.label), ['Feb', 'Apr', 'Jun', 'Aug', 'Oct', 'Dec']);
  assert.ok(ticksOf('Month', { from: NOW - 30 * 24 * HOUR, to: NOW }).ticks.length >= 3);
});

test('apps of a moment and parts of the memory', () => {
  assert.equal(appName('kworker/3:1'), 'kworker');
  const processes = [used('a', 5, 1), used('b', 7, 9), used('a', 5, 1), used('c', 0, 0)];
  assert.deepEqual(topApps(processes, 'cpu'), ['a', 'b']);
  assert.deepEqual(topApps(processes, 'memory', 1), ['b']);
  const programs = [{ name: 'x', memory: 3 }, { name: 'x', memory: 1 }, { name: 'y', memory: 2 }] as Program[];
  assert.deepEqual(memoryParts(programs, ['y', 'x', 'z'], 10), [2, 4, 0, 4]);
});

test('holes of a curve', () => {
  assert.deepEqual(holes([10, 11, 12, 30, 31], { from: 0, to: 32 }, 1), [
    { from: 0, to: 10 },
    { from: 12, to: 30 },
  ]);
  assert.deepEqual(holes([], { from: 0, to: 9 }, 1), [{ from: 0, to: 9 }]);
});

test('curves become samples', () => {
  const point = (time: number, average: number) => ({ time, average, peak: average });
  assert.deepEqual(together([[point(1, 2), point(2, 3)], [point(2, 5)]]), [
    { time: 1, values: [2, null] },
    { time: 2, values: [3, 5] },
  ]);
});

test('battery and sizes beside another size', () => {
  const battery = { percent: 64, state: 'discharging' as const, watts: null, secondsLeft: 12_000, health: null, cycles: null };
  assert.equal(batteryWords(battery), '3 h 20 min left');
  assert.equal(batteryWords({ ...battery, state: 'full' }), 'Full');
  assert.equal(inUnit(1.5 * 1024 ** 3, 'GB'), '1.5');
});

test('the limit of a disk', () => {
  const rule = (name: string, when: string, except: string[] = [], on = true) => ({
    settings: { name, when, severity: 'warning' as const, lasting: null, cooldown: null, except, notify: null, message: null },
    source: 'preset' as const,
    on,
    goesTo: [],
  });
  const rules = [
    rule('off', 'disk.used_percent > 50', [], false),
    rule('media', 'disk["/srv/media"].used_percent > 80'),
    rule('all', 'disk.used_percent > 90 and disk.free_bytes < 10GB', ['/boot']),
  ];
  assert.deepEqual(diskLimit(rules, '/srv/media'), { name: 'media', percent: 80 });
  assert.deepEqual(diskLimit(rules, '/'), { name: 'all', percent: 90 });
  assert.equal(diskLimit(rules, '/boot'), null);
});

test('what a rule is about', () => {
  const near = (when: string, name = '', value = 1, source: AlertRule['source'] = 'preset') =>
    watchedWords({
      rule: { settings: { when, name: 'my rule' }, source } as AlertRule,
      name,
      test: testsOf(when)!.tests[0] ?? null,
      value,
      near: 1,
      alert: null,
    });
  assert.deepEqual(near('cpu.used_percent > 95'), { title: 'CPU', which: '' });
  assert.deepEqual(near('disk.used_percent > 90', '/'), { title: 'Disk /', which: '' });
  assert.deepEqual(near('temperature.celsius > 97', 'Tctl'), { title: 'Temperature', which: 'Tctl' });
  assert.deepEqual(near('battery.percent < 10', '0'), { title: 'Battery', which: '' });
  assert.deepEqual(near('battery.percent < 10', '1'), { title: 'Battery', which: 'Battery 2' });
  assert.deepEqual(near('service failed', '', 0), { title: 'Failed services', which: '' });
  assert.deepEqual(near('service failed', 'nginx.service', 3), { title: 'Failed services', which: 'nginx and 2 more' });
  // A rule of one's own has a name that says more, and so has one about something else.
  assert.deepEqual(near('cpu.used_percent > 95', '', 1, 'own'), { title: 'My rule', which: '' });
  assert.deepEqual(near('cpu.load > 95', '', 1, 'changed'), { title: 'My rule', which: '' });
});

test('the name of a processor', () => {
  assert.equal(processorName('AMD Ryzen 5 3500 6-Core Processor'), 'Ryzen 5 3500');
  assert.equal(processorName('Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz'), 'Core i7-8700K');
  assert.equal(processorName('AMD Ryzen 7 7840U with Radeon 780M Graphics'), 'Ryzen 7 7840U');
  assert.equal(processorName('Apple M2'), 'Apple M2');
});

test('traffic by the hours of the phone', () => {
  const point = (time: number, downBytes: number) => ({ time, downBytes, upBytes: 1 });
  assert.deepEqual(
    trafficPer([point(30, 5), point(0, 2), point(100, 7)], (time) => time - (time % 100)),
    [
      { time: 0, downBytes: 7, upBytes: 2 },
      { time: 100, downBytes: 7, upBytes: 1 },
    ],
  );
});

test('clock speed always, waits only from 1%', () => {
  const cpu = { model: '', usage: 0, cores: [], load: null, watts: null };
  assert.deepEqual(processorFacts({ ...cpu, clockMhz: 4812, ioWait: 3.4, steal: 0.6 }), [
    { name: 'Clock speed', value: '4.8 GHz' },
    { name: 'Waiting for disks', value: '3%' },
  ]);
  assert.deepEqual(processorFacts({ ...cpu, steal: 2 }), [{ name: 'Taken by the host', value: '2%' }]);
  // An older agent, or a system that is not Linux.
  assert.deepEqual(processorFacts(cpu), []);
});

test('the short texts of a disk', () => {
  const GB = 1024 ** 3;
  const MB = 1024 ** 2;
  const disk = { mount: '/', total: 100 * GB, used: 40 * GB, readRate: 3 * MB, writeRate: 0 };
  assert.deepEqual(diskWords({ ...disk, busy: 84.6, inodesUsedPercent: 3 }), {
    fill: '60.0 of 100 GB free',
    activity: '3.0 MB/s read, 84% busy',
    brief: '60.0 of 100 GB free, 84% busy',
  });
  assert.deepEqual(diskWords({ ...disk, readRate: 0, busy: 5, inodesUsedPercent: 86 }), {
    fill: 'Inodes 86% used',
    activity: '5% busy',
    brief: 'Inodes 86% used, 5% busy',
  });
  // Where busy is not known, the speeds stay.
  assert.equal(diskWords(disk).brief, '60.0 of 100 GB free, 3.0 MB/s read');
  assert.equal(diskWords({ ...disk, readRate: 0, busy: 0.2 }).activity, 'Idle');
  assert.equal(diskWords({ ...disk, readRate: 0, health: { drives: ['sda'], failing: true } }).brief, 'Failing');
});

test('the health of a disk, which is never good when it is not known', () => {
  const facts = (health: DiskHealth | null, level = 8) => healthFacts(health, level).map(({ name, value }) => `${name}: ${value}`);
  assert.deepEqual(facts({ drives: ['nvme0n1'], failing: false, wearPercent: 8, hours: 17793, mediaErrors: 0 }), [
    'State: No failure reported',
    'Data errors: 0',
    'Worn: 8%',
    'In use: 17,793 hours',
  ]);
  assert.deepEqual(facts({ drives: ['sda'], failing: true, hours: 1, badSectors: 24 }), [
    'State: Failing',
    'Bad sectors: 24',
    'In use: 1 hour',
  ]);
  assert.deepEqual(facts(null), ['State: Not known']);
  assert.match(healthFacts(undefined, 7)[0]!.second!, /Update Pocketop/);
  assert.doesNotMatch(healthFacts(undefined, 8)[0]!.second!, /Update/);
});

test('the first address, and how many more there are', () => {
  assert.equal(addressLine(undefined), undefined);
  assert.equal(addressLine([]), undefined);
  assert.equal(addressLine(['192.168.1.20']), '192.168.1.20');
  assert.equal(addressLine(['192.168.1.20', 'fd00::1', 'fd00::2']), '192.168.1.20 and\u00a02\u00a0more');
});

test('the health of a disk in one row', () => {
  const disk = { mount: '/', total: 1, used: 0, readRate: 0, writeRate: 0 };
  const row = (health: DiskHealth | null) => Object.values(healthRow({ ...disk, health }));
  assert.deepEqual(row(null), ['Not known', '']);
  assert.deepEqual(row({ drives: ['nvme0n1'], failing: false, wearPercent: 4 }), ['No failure reported', 'nvme0n1, 4% worn']);
  assert.deepEqual(row({ drives: ['sdc'], failing: true, wearPercent: 71 }), ['Failing', 'sdc, copy what you need from it']);
});
