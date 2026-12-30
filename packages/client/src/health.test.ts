import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Alert, AlertRule, Process, Service } from '@pocketop/protocol';

import { byArea, fine, health, relevant } from './health.ts';
import { testsOf } from './condition.ts';
import { NOTHING } from './live.ts';
import { needsOf } from './readings.ts';

const GB = 1024 ** 3;
const rule = (name: string, when: string, except: string[] = [], on = true): AlertRule => ({
  settings: { name, when, severity: 'warning', lasting: null, cooldown: null, except, notify: null, message: null },
  source: 'preset',
  on,
  goesTo: [],
});
const disk = (mount: string, used: number, total: number) => ({ mount, used: used * GB, total: total * GB, readRate: 0, writeRate: 0 });
const process = (name: string, cpu: number, memory: number) => ({ pid: cpu, name, command: name, cpu, memory }) as Process;
const live = {
  ...NOTHING,
  memory: { total: 100, used: 61, swapTotal: 0, swapUsed: 0 },
  disks: [disk('/', 1300, 1800), disk('/srv/media', 14_900, 16_300), disk('/boot', 99, 100)],
  temperatures: [{ label: 'Processor', celsius: 61, critical: null }, { label: 'Nothing', celsius: 127, critical: null }],
  batteries: [{ percent: 5, state: 'charging' as const, watts: null, secondsLeft: null, health: null, cycles: null }],
  processes: [process('ffmpeg', 610, 6), process('ollama', 90, 22)],
  services: [
    { name: 'ssh.service', state: 'running' } as Service,
    // Only passes on the crash of another program, so it counts for no rule about failed services.
    { name: 'systemd-coredump@1-2-0.service', state: 'failed' } as Service,
  ],
};
const alert: Alert = { rule: 'media disk', subject: '/srv/media', severity: 'warning', message: '', since: 5 };

test('what fires comes first, then what is nearest', () => {
  const rules = [
    rule('service failed', 'service failed'),
    rule('disk almost full', 'disk.used_percent > 90 and disk.free_bytes < 10GB', ['/boot']),
    rule('fills the memory', 'process.memory_percent > 50 and memory.used_percent > 90'),
    rule('memory', 'memory.used_percent > 95'),
    rule('cores', 'process.cpu_percent > 300'),
    rule('media disk', 'disk.used_percent > 90'),
    rule('battery', 'battery.percent < 10 and battery.discharging > 0'),
    rule('off', 'memory.used_percent > 1', [], false),
    rule('swap', 'swap.used_percent > 1'),
    rule('later', 'something new'),
  ];
  const all = health(rules, live, [alert]);
  const seen = all.map(({ rule, name, value }) => [rule.settings.name, name, value && Math.round(value)]);
  assert.deepEqual(seen.slice(0, 5), [
    ['media disk', '/srv/media', 91],
    ['cores', 'ffmpeg', 610],
    ['memory', '', 61],
    ['fills the memory', 'ollama', 22],
    ['disk almost full', '/', 500 * GB],
  ]);
  assert.equal(fine(all), 8);
  const of = (name: string) => all.find(({ rule }) => rule.settings.name === name)!;
  assert.equal(of('service failed').value, 0);
  assert.equal(of('battery').near, 0, 'it is being charged');
  assert.equal(of('swap').value, null);
  assert.equal(of('later').value, null);
});

test('sensors that are not connected are not the nearest', () => {
  const [one] = health([rule('hot', 'temperature.celsius > 97 and temperature.celsius < 120')], live, []);
  assert.equal(one!.name, 'Processor');
});

test('what is stopped is at its limit', () => {
  const near = (when: string) => health([rule('a', when)], live, [])[0]!.near;
  assert.equal(near('service["ssh"] stopped'), 0);
  assert.equal(near('service["nginx"] stopped'), 1);
  assert.equal(near('process["ffmpeg"] stopped'), 0);
  assert.equal(near('container["shop"] stopped'), 0, 'nothing is known about containers');
});

test('rules of Pocketop about the same disk are one, and those that somebody wrote stand alone', () => {
  const full = rule('disk full', 'disk.used_percent > 95');
  const room = rule('disk almost full', 'disk.free_bytes < 10GB');
  const count = (source: AlertRule['source']) => byArea(health([full, room].map((one) => ({ ...one, source })), live, [])).length;
  assert.deepEqual((['preset', 'changed', 'own', 'file'] as const).map(count), [1, 1, 2, 2]);
});

test('watches only what the rules are about', () => {
  assert.deepEqual(needsOf(['process.memory_percent > 5', 'service failed', '?'].map(testsOf)), {
    processes: true,
    memory: true,
    services: true,
  });
});

test('rules about what the machine does not have are left out', () => {
  const rules = [
    rule('empty', 'battery.percent < 10 and battery.discharging > 0'),
    rule('card', 'gpu.celsius > 95'),
    rule('full', 'memory.used_percent > 95'),
    rule('failed', 'service failed'),
  ];
  const names = relevant(rules, { battery: false, gpu: true, temperature: false }).map(({ settings }) => settings.name);
  assert.deepEqual(names, ['card', 'full', 'failed']);
});
