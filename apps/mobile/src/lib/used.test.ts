import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Process, UsagePoint } from '@pocketop/protocol';

import { branchesOf } from './programs.ts';
import { coresTop, eventWord, portsText, splitPath, topName, treeRows, usedAt, usedOver } from './used.ts';

const point = (lasting: number, cpuMs: number, parts: Partial<UsagePoint> = {}): UsagePoint => ({
  time: 0,
  lasting,
  cpuMs,
  memory: 100,
  readBytes: 0,
  writtenBytes: 0,
  downBytes: 0,
  upBytes: 0,
  ...parts,
});

test('a step says how much was used in the time that was recorded', () => {
  assert.equal(usedAt(point(10_000, 25_000), 'cpu'), 250, '2.5 cores');
  assert.equal(usedAt(point(2000, 0, { readBytes: 300, writtenBytes: 100 }), 'disk'), 200);
  assert.equal(usedAt(point(0, 5), 'cpu'), null);
  assert.deepEqual(usedOver([point(1000, 1000), point(3000, 0), point(0, 9)], 'cpu'), { average: 25, peak: 100 });
  assert.equal(usedOver([], 'cpu'), null);
});

test('the upper line of a graph of cores', () => {
  assert.deepEqual([0, 9, 60, 100, 150, 610, 2240].map(coresTop), [0.1, 0.1, 1, 1, 2, 8, 32]);
  assert.deepEqual([0.1, 1, 8].map(topName), ['0.1 cores', '1 core', '8 cores']);
});

test('a tree goes down by parent, the busiest first', () => {
  const process = (pid: number, parent: number | null, cpu: number): Process => ({
    pid,
    parent,
    name: 'a',
    command: 'a',
    user: 'root',
    service: null,
    container: null,
    cpu,
    memory: 0,
    readRate: 0,
    writeRate: 0,
    downRate: null,
    upRate: null,
    started: pid,
  });
  const branches = branchesOf([process(1, null, 0), process(2, 1, 1), process(3, 1, 9), process(4, 3, 2)]);
  assert.deepEqual(
    treeRows(branches, 'cpu').map(({ process, level, more }) => [process.pid, level, more]),
    [[1, 1, false], [3, 2, true], [4, 3, false], [2, 2, false]],
  );
});

test('who can reach the ports of a process', () => {
  const on = (port: number, address: string) => ({ port, address });
  assert.equal(portsText([], 'atlas'), 'None');
  assert.equal(portsText([on(5432, '127.0.0.1'), on(5432, '::1')], 'atlas'), '5432, only atlas');
  assert.equal(portsText([on(8096, '100.84.12.3')], 'atlas'), '8096, Tailscale');
  assert.equal(portsText([on(443, '0.0.0.0'), on(80, '::')], 'atlas'), '80, 443');
});

test('a path apart from its name', () => {
  assert.deepEqual(splitPath('/srv/media/tv/News.ts'), { name: 'News.ts', folder: '/srv/media/tv' });
  assert.deepEqual(splitPath('C:\\Users\\a.txt'), { name: 'a.txt', folder: 'C:\\Users' });
  assert.deepEqual(splitPath('/null'), { name: 'null', folder: '/' });
});

test('an event says what happened without the name', () => {
  assert.deepEqual(eventWord('nginx.service was restarted', 'nginx.service'), { title: 'Restarted', severity: 'info' });
  assert.deepEqual(eventWord('nginx.service failed', 'nginx.service'), { title: 'Failed', severity: 'critical' });
  assert.equal(eventWord('web ended and was restarted', 'web').severity, 'warning');
});
