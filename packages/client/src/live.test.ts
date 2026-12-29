import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Process, Update } from '@pocketop/protocol';

import { apply, curve, fullest, NO_NEEDS, NOTHING, remember, sample, watts, type Moment } from './live.ts';

const process = (pid: number, cpu = 0): Process => ({
  pid,
  parent: null,
  name: `p${pid}`,
  command: '',
  user: '',
  service: null,
  container: null,
  cpu,
  memory: 0,
  readRate: 0,
  writeRate: 0,
  downRate: null,
  upRate: null,
  started: 1,
});

const update = (parts: Partial<Update>): Update => ({
  time: 1,
  uptimeSecs: 1,
  cpu: null,
  memory: null,
  disks: null,
  networks: null,
  temperatures: null,
  batteries: null,
  gpus: null,
  processes: null,
  services: null,
  containers: null,
  ports: null,
  fans: null,
  busiest: null,
  ...parts,
});

const memory = { total: 200, used: 50, swapTotal: 0, swapUsed: 0 };

test('missing sections did not change', () => {
  const first = apply(NOTHING, update({ memory, processes: { changed: [process(1), process(2)], gone: [] } }));
  const second = apply(first, update({ time: 2 }));
  assert.equal(second.time, 2);
  assert.equal(second.memory, first.memory);
  assert.equal(second.processes, first.processes);
});

test('processes are merged by PID, and unchanged ones stay the same object', () => {
  const first = apply(
    NOTHING,
    update({ processes: { changed: [process(1), process(2), process(3)], gone: [] } }),
  );
  const second = apply(first, update({ processes: { changed: [process(3, 9), process(4)], gone: [2] } }));
  assert.deepEqual(
    second.processes.map(({ pid, cpu }) => [pid, cpu]),
    [
      [1, 0],
      [3, 9],
      [4, 0],
    ],
  );
  assert.equal(second.processes[0], first.processes[0]);
});

test('data without the expected form is left out', () => {
  const live = apply({ ...NOTHING, memory }, {
    time: 'soon',
    cpu: { model: 'x', usage: '9' },
    memory: [],
    disks: [{ mount: '/', total: 10, used: 9, readRate: 0, writeRate: 0 }, null, { mount: {} }],
    networks: 'none',
    processes: { changed: [process(1), { pid: 2 }], gone: 7 },
  } as unknown as Update);
  assert.equal(live.time, 0);
  assert.equal(live.cpu, null);
  assert.equal(live.memory, memory);
  assert.equal(live.disks.length, 1);
  assert.deepEqual(live.networks, []);
  assert.equal(live.processes.length, 1);
});

test('graphs only get what was watched and count traffic once', () => {
  const network = { name: 'eth0', physical: true, downRate: 5, upRate: 1, downTotal: 0, upTotal: 0 };
  const live = {
    ...NOTHING,
    memory,
    networks: [network, { ...network, name: 'docker0', physical: false }],
  };
  const point = sample(live, { ...NO_NEEDS, memory: true, networks: true });
  assert.deepEqual(point, {
    time: 0,
    cpu: null,
    memory: 25,
    down: 5,
    up: 1,
    read: null,
    write: null,
    gpu: null,
  });
});

test('finds the fullest disk', () => {
  const disk = (mount: string, used: number, total: number) => ({ mount, used, total, readRate: 0, writeRate: 0 });
  const live = { ...NOTHING, disks: [disk('/', 50, 100), disk('/data', 9, 10), disk('/empty', 0, 0)] };
  assert.deepEqual(fullest(live), { mount: '/data', percent: 90 });
  assert.equal(fullest(NOTHING), null);
});

test('a graph of anything from the last minute', () => {
  const disk = { mount: '/', used: 1, total: 2, readRate: 0, writeRate: 0 };
  const at = (time: number, readRate: number) => ({ ...NOTHING, time, disks: [{ ...disk, readRate }] });
  const watched = { ...NO_NEEDS, disks: true };
  let recent: Moment[] = [];
  recent = remember(recent, at(0, 9), watched);
  recent = remember(recent, at(1000, 1), watched);
  recent = remember(recent, at(2000, 2), NO_NEEDS);
  recent = remember(recent, at(3000, 3), watched);
  const read = (all: Moment[], mount = '/') =>
    curve(all, 'disks', ({ disks }) => disks.find((one) => one.mount === mount)?.readRate);
  assert.deepEqual(read(recent), [
    { time: 1000, value: 1 },
    { time: 3000, value: 3 },
  ]);
  assert.deepEqual(read(recent, '/gone'), []);
  const values = (all: Moment[]) => read(all).map(({ value }) => value);
  // Too soon after the one before to tell a rate, but the same reading once more stays one.
  assert.deepEqual(values(remember(recent, at(3200, 4), watched)), [1, 3]);
  assert.deepEqual(values(remember(recent, at(3000, 3), watched)), [1, 3]);
  // After a pause the graph starts empty.
  const later = remember(recent, at(40_000, 5), watched);
  assert.deepEqual(values(later), []);
  assert.deepEqual(values(remember(later, at(41_000, 6), watched)), [6]);
});

test('only what is measured counts as power', () => {
  const cpu = { model: '', usage: 0, cores: [], load: null, watts: null };
  const gpu = { name: '', asleep: false, usage: null, memoryUsed: null, memoryTotal: null, celsius: null };
  assert.equal(watts({ ...NOTHING, cpu }), null);
  const gpus = [{ ...gpu, watts: 44, programs: null }];
  assert.equal(watts({ ...NOTHING, cpu, gpus }), 44);
  assert.equal(watts({ ...NOTHING, cpu: { ...cpu, watts: 70 }, gpus }), 114);
});
