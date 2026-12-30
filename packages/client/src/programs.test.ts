import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Container, Process, Service } from '@pocketop/protocol';

import { NOTHING } from './live.ts';
import {
  branchesOf,
  busiestPrograms,
  containerOrName,
  containersWithUse,
  families,
  familyOf,
  finds,
  programsFrom,
  rowsOf,
  servicesWithUse,
  slices,
  threads,
  type Branch,
} from './programs.ts';

const process = (pid: number, name: string, parent: number | null, parts: Partial<Process> = {}): Process => ({
  pid,
  parent,
  name,
  command: name,
  user: 'root',
  service: null,
  container: null,
  cpu: 1,
  memory: 10,
  readRate: 0,
  writeRate: 0,
  downRate: null,
  upRate: null,
  started: pid,
  ...parts,
});
const text = (branches: Branch[]) => rowsOf(branches).map(({ process, depth }) => `${'-'.repeat(depth)}${process.pid}`).join(' ');

const jelly = { container: 'jellyfin', service: 'docker.service' };
const all = [
  process(1, 'systemd', null),
  process(20, 'dockerd', 1, { service: 'docker.service' }),
  process(30, 'tini', 20, jelly),
  process(31, 'jellyfin', 30, jelly),
  process(32, 'ffmpeg', 31, { ...jelly, cpu: 600, downRate: 5 }),
  process(50, 'explorer', 1),
  process(51, 'chrome', 50),
  process(52, 'chrome', 51),
  process(53, 'chrome', 52),
];

test('a family is a container, a service or what one program started', () => {
  const family = familyOf(all[4]!, all);
  assert.deepEqual([family.kind, family.name, family.use.processes, family.use.cpu], ['container', 'jellyfin', 3, 602]);
  assert.equal(text(family.branches), '30 -31 --32');
  const docker = familyOf(all[1]!, all);
  assert.deepEqual([docker.kind, docker.name, docker.use.processes], ['service', 'docker', 1]);
  const chrome = familyOf(all[8]!, all);
  assert.deepEqual([chrome.kind, chrome.starter?.name, chrome.use.processes], ['process', 'explorer', 3]);
  assert.equal(text(chrome.branches), '51 -52 --53');
});

test('the whole tree has every process once', () => {
  const found = families(all, 'cpu');
  assert.deepEqual(found.map(({ name }) => name), ['jellyfin', 'systemd', 'docker']);
  assert.equal(found.flatMap(({ branches }) => rowsOf(branches)).length, all.length);
});

test('a number that was given to another process is no parent', () => {
  assert.equal(text(branchesOf([process(5, 'new', null, { started: 100 }), process(6, 'old', 5, { started: 50 })])), '6 5');
  // They name each other, which must not hide them or go on forever.
  for (const some of [
    [process(1, 'a', 2, { started: 1 }), process(2, 'b', 1, { started: 1 })],
    [process(1, 'a', 3, { started: 1 }), process(2, 'b', 1, { started: 1 }), process(3, 'c', 2, { started: 1 })],
    [process(1, 'a', 1), process(2, 'b', 3, { started: 1 }), process(3, 'c', 3, { started: 1 })],
    [process(1, 'a', 2, { started: 1 }), process(2, 'b', 3, { started: 1 }), process(3, 'c', 2, { started: 1 })],
  ]) {
    assert.equal(rowsOf(branchesOf(some)).length, some.length);
    assert.ok(familyOf(some[0]!, some).use.processes > 0);
  }
});

test('a very long chain of processes', () => {
  const chain = Array.from({ length: 20_000 }, (_, index) => process(index + 1, 'sh', index || null, { started: 1 }));
  assert.equal(rowsOf(branchesOf(chain)).length, 20_000);
});

test('memory by program, and the rest', () => {
  const programs = programsFrom([
    process(1, 'ollama', null, { memory: 50 }),
    process(2, 'postgres', null, { memory: 10, service: 'a' }),
    process(3, 'postgres', null, { memory: 20, service: 'b' }),
    process(4, 'sh', null, { memory: 5 }),
  ]);
  const { slices: first, others } = slices(programs, 'memory', 2, 90);
  assert.deepEqual(first.map(({ name, memory, processes }) => [name, memory, processes]), [
    ['ollama', 50, 1],
    ['postgres', 30, 2],
  ]);
  assert.equal(others, 10, 'of what the machine uses, not of the sum');
  assert.equal(slices(programs, 'memory', 9, 50).others, 0);
  const network = slices(programsFrom(all), 'network', 3, 9, containerOrName);
  assert.deepEqual([network.slices.map(({ name }) => name), network.others], [['jellyfin'], 4]);
});

test('an older agent sends all processes instead of the busiest', () => {
  assert.equal(busiestPrograms({ ...NOTHING, processes: all }).processes, all.length);
  assert.equal(busiestPrograms({ ...NOTHING, processes: all, busiest: { processes: 412, programs: [] } }).processes, 412);
});

test('containers and services get what their processes use', () => {
  const container = { id: '3f9c', name: 'jellyfin', cpu: 610, memory: null } as Container;
  const [one, other] = containersWithUse([container, { ...container, name: 'off', id: 'x', cpu: null }], all);
  assert.deepEqual([one!.use.cpu, one!.use.memory, one!.use.downRate], [610, 30, 5]);
  assert.equal(other!.use.cpu, 0);
  const [docker] = servicesWithUse([{ name: 'docker.service', memory: 7 } as Service], all);
  assert.deepEqual([docker!.use.cpu, docker!.use.memory, docker!.use.processes], [1, 7, 1], 'without the containers');
});

test('threads in four groups', () => {
  assert.deepEqual(threads([100, 90, 89.9, 50, 49, 10, 9.9, 0]), { atLimit: 2, busy: 2, some: 2, idle: 2 });
});

test('finds processes by name, user, service, container or number', () => {
  assert.deepEqual(all.filter((one) => finds(one, 'JELLY')).map(({ pid }) => pid), [30, 31, 32]);
  assert.deepEqual(all.filter((one) => finds(one, '5')).map(({ pid }) => pid), []);
  assert.deepEqual(all.filter((one) => finds(one, '51')).map(({ pid }) => pid), [51]);
});
