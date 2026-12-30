import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { EMPTY, parse, problemOf, same, suggest, testsOf, unitsOf, watch, watchable, WATCHED, write } from './condition.ts';

const agent = new URL('../../../apps/agent/crates/', import.meta.url);

test('knows everything that the agent can watch', () => {
  const metrics = readFileSync(new URL('core/src/metric.rs', agent), 'utf8').split('metrics! {\n')[1]!;
  const names = [...metrics.split('\n}')[0]!.matchAll(/ = "([\w.]+)"/g)].map(([, name]) => name!);
  assert.equal(names.length, 28);
  const processes = ['process.cpu_percent', 'process.memory_bytes', 'process.memory_percent'];
  const states = ['process stopped', 'service failed', 'service stopped', 'container stopped'];
  assert.deepEqual(WATCHED.map(({ name }) => name).sort(), [...names, ...processes, ...states].sort());
});

test('reads simple conditions, and writes the same ones', () => {
  for (const [when, parts, same] of [
    ['cpu.load < 1.5', { what: 'cpu.load', compare: '<', number: '1.5' }],
    ['disk.used_percent > 90%', { number: '90' }, 'disk.used_percent > 90'],
    ['disk["/home"].used_percent>=90', { which: '/home', compare: '>=', number: '90' }, 'disk.used_percent["/home"] >= 90'],
    [`disk.used_percent['/a "b"'] > 90`, { which: '/a "b"', number: '90' }],
    ['disk.free_bytes < 5GB', { what: 'disk.free_bytes', compare: '<', number: '5', unit: 'GB' }],
    ['disk.free_bytes < 5', { what: 'disk.free_bytes', compare: '<', number: '5', unit: 'B' }, 'disk.free_bytes < 5B'],
    ['network.down_rate > 0.5 GB/s', { what: 'network.down_rate', number: '0.5', unit: 'GB' }, 'network.down_rate > 0.5GB'],
    ['temperature.celsius <= -3 °C', { what: 'temperature.celsius', compare: '<=', number: '-3' }, 'temperature.celsius <= -3'],
    ['gpu.watts > 200W', { what: 'gpu.watts', number: '200' }, 'gpu.watts > 200'],
    ['service failed', { what: 'service failed' }],
    ['service["nginx"] failed', { what: 'service failed', which: 'nginx' }],
    ['container["shop"] stopped', { what: 'container stopped', which: 'shop' }],
    ['fan.rpm["Case"] < 300 rpm', { what: 'fan.rpm', which: 'Case', compare: '<', number: '300' }, 'fan.rpm["Case"] < 300'],
    ['cpu.watts > 150W', { what: 'cpu.watts', number: '150' }, 'cpu.watts > 150'],
    ['process["a$&b"] stopped', { what: 'process stopped', which: 'a$&b' }],
  ] as const) {
    const simple = parse(when);
    assert.deepEqual(simple, { ...EMPTY, ...parts }, when);
    assert.equal(problemOf(simple!), null, when);
    assert.equal(write(simple!), (same as string | undefined) ?? when);
    assert.deepEqual(parse(write(simple!)), simple);
  }
});

test('leaves alone what it cannot show', () => {
  for (const when of [
    'disk.used_percent > 90 and disk.free_bytes < 10GB',
    'cpu.load > 5 or cpu.load < 1',
    'cpu.used_percent["1"] > 90',
    'disk["/"].used_percent["/"] > 90',
    'disk.used_percent > 90GB',
    'disk.free_bytes < 5GiB',
    'disk.usd > 1',
    'process failed',
    'container failed',
    'disk.used_percent[/home] > 90',
    'disk.used_percent > 1.2.3',
    'disk.used_percent == 90',
    '',
  ]) {
    assert.equal(parse(when), null, when);
  }
});

test('says what is missing', () => {
  const problem = (parts: object) => problemOf({ ...EMPTY, number: '5', ...parts });
  assert.match(problem({ what: 'memory.used_bytes', number: '1,500' }) ?? '', /without a comma/);
  assert.equal(problem({ what: 'cpu.load', number: '1,5' }), null);
  assert.equal(problem({}), null);
  assert.equal(problem({ number: '2,5' }), null, 'a comma is a point');
  assert.equal(write({ ...EMPTY, number: '2,5' }), 'disk.used_percent > 2.5');
  for (const number of ['', 'lots', '1e3', '1.2.3', '-']) assert.match(problem({ number })!, /Enter a number/);
  assert.match(problem({ number: '101' })!, /0 to 100/);
  assert.equal(problem({ what: 'process.cpu_percent', number: '300' }), null, 'three cores');
  assert.match(problem({ what: 'process.cpu_percent', compare: '<' })!, /which one/);
  assert.equal(problem({ what: 'process.cpu_percent', compare: '<', which: 'node' }), null);
  assert.match(problem({ what: 'service stopped', which: ' ' })!, /which service/);
  assert.equal(problem({ what: 'service failed' }), null);
  assert.match(problem({ which: `a"b'c` })!, /quotes/);
});

test('keeps what still makes sense when something else is watched', () => {
  const disk = { ...EMPTY, which: '/home', number: '90' };
  const free = watch(disk, 'disk.free_bytes');
  assert.deepEqual([free.which, free.number, free.unit], ['/home', '', 'GB']);
  const read = watch({ ...free, number: '5' }, 'disk.read_rate');
  assert.deepEqual([read.number, read.unit], ['', 'MB']);
  assert.equal(watch({ ...read, number: '5', unit: 'KB' }, 'disk.write_rate').unit, 'KB');
  const memory = watch(disk, 'memory.used_percent');
  assert.deepEqual([memory.which, memory.number, memory.unit], ['', '90', '']);
  assert.deepEqual(unitsOf('cpu.load'), []);
});

test('suggests a few names', () => {
  const names = Array.from({ length: 20 }, (_, index) => `Program ${index}`);
  assert.deepEqual(suggest(['b', 'a', 'b', ''], 'x'), ['a', 'b']);
  assert.equal(suggest(names, '').length, 8);
  assert.deepEqual(suggest(names, 'program 7'), ['Program 7']);
});

test('takes conditions with several parts apart', () => {
  assert.deepEqual(testsOf('disk.used_percent["/a and b"] > 90 and disk.free_bytes < 10GB'), {
    which: '/a and b',
    tests: [
      { what: 'disk.used_percent', compare: '>', limit: 90 },
      { what: 'disk.free_bytes', compare: '<', limit: 10 * 1024 ** 3 },
    ],
    state: null,
  });
  assert.deepEqual(testsOf('service failed'), { which: '', tests: [], state: 'service failed' });
  for (const when of [
    'service failed and cpu.load > 1',
    'disk.used_percent["/"] > 1 and disk.free_bytes["/b"] < 1',
    'cpu.load > 1 or cpu.load < 0',
    'cpu.load > 1 and',
    '',
  ]) {
    assert.equal(testsOf(when), null, when);
  }
});

test('names are compared as the agent does it', () => {
  assert.ok(same('nginx', 'nginx.service') && same('C:', 'C:\\') && same('/mnt/a/', '/mnt/a'));
  assert.ok(!same('nginx', 'nginx2'));
});

test('an older agent cannot watch everything', () => {
  const names = watchable(1).map(({ name }) => name);
  assert.ok(!names.includes('fan.rpm') && names.includes('cpu.load'));
  assert.ok(!watchable(3).some(({ name }) => name === 'disk.busy_percent'));
  assert.ok(!watchable(6).some(({ name }) => name === 'battery.cycles'));
  assert.ok(!watchable(7).some(({ name }) => name === 'disk.failing' || name === 'disk.wear_percent'));
  assert.equal(watchable(8).length, WATCHED.length);
});
