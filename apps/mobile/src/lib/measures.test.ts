import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AlertRule, Program } from '@pocketop/protocol';

import {
  appName,
  batteryWords,
  diskLimit,
  holes,
  inUnit,
  kernelName,
  loadText,
  memoryParts,
  momentText,
  processorName,
  thingWords,
  ticksOf,
  trafficPer,
  together,
  topApps,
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
  const battery = { percent: 64, state: 'discharging' as const, watts: null, secondsLeft: 12_000 };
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
  const rule = (when: string) => ({ settings: { when } }) as AlertRule;
  const near = (when: string, what: string, name = '') =>
    thingWords({ rule: rule(when), name, test: { what, compare: '>', limit: 1 }, value: 1, near: 1, alert: null });
  assert.equal(near('', 'cpu.used_percent'), 'all threads');
  assert.equal(near('', 'disk.used_percent', '/'), '/');
  assert.equal(
    thingWords({ rule: rule('service failed'), name: '', test: null, value: 0, near: 0, alert: null }),
    'failed services',
  );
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
