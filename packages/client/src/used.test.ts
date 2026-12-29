import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Process, UsagePoint } from '@pocketop/protocol';

import { branchesOf } from './programs.ts';
import {
  coresTop,
  eventWord,
  inHeldTree,
  portsText,
  splitPath,
  topName,
  type TreeEntry,
  treeLines,
  treeRows,
  usedAt,
  usedOver,
} from './used.ts';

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

const made = (pid: number, parent: number | null, cpu = 0): Process => ({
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

const shape = (rows: TreeEntry[]) =>
  rows.map(({ process, level, more, through }) => [process.pid, level, more, through.toString(2)]);

/**
 * Reads the drawn lines back: each elbow has to reach, without a break, the one that started the
 * row, and no line may end where nothing is joined to it.
 */
function assertJoined(rows: TreeEntry[], most: number): void {
  const drawn = rows.map((row) => treeLines(row, most));
  const joined = drawn.map(() => new Set<number>());
  rows.forEach((row, at) => {
    if (row.level > most) return assert.ok(!drawn[at]!.some((line) => line.own), 'no elbow below the last column');
    joined[at]!.add(row.level);
    for (let up = at - 1; up >= 0 && rows[up]!.level >= row.level; up--) {
      assert.ok(drawn[up]!.some((line) => line.column === row.level && line.on), `a break above ${row.process.pid}`);
      joined[up]!.add(row.level);
    }
    const parent = rows.slice(0, at).findLast((one) => one.level < row.level);
    if (row.level > 1) assert.equal(parent?.process.pid, row.process.parent, `who started ${row.process.pid}`);
  });
  drawn.forEach((lines, at) => {
    for (const { column } of lines) assert.ok(joined[at]!.has(column), `a line to nothing at ${rows[at]!.process.pid}`);
  });
}

test('a tree goes down by parent, in the order that is asked for', () => {
  const processes = [made(1, null), made(2, 1, 1), made(3, 1, 9), made(4, 3, 2), made(5, null)];
  const branches = branchesOf(processes);
  assert.deepEqual(shape(treeRows(branches, 'cpu')), [
    [1, 1, true, '0'],
    [3, 2, true, '1'],
    [4, 3, false, '11'],
    [2, 2, false, '1'],
    [5, 1, false, '0'],
  ]);
  assert.deepEqual(treeRows(branches, 'started').map((row) => row.process.pid), [1, 2, 3, 4, 5]);
  assert.deepEqual(treeRows(branches, [...processes].reverse()).map((row) => row.process.pid), [5, 1, 3, 4, 2]);
});

test('lines join each process with the one that started it, also past nested ones', () => {
  // Several roots, siblings after nested children, and more levels than there are columns.
  const processes = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map((pid) =>
    made(pid, [null, 1, 2, 3, 4, 5, 3, 2, 1, 9, null, 11, 4, 11, 2][pid - 1]!),
  );
  const rows = treeRows(branchesOf(processes), 'started');
  for (const most of [1, 2, 3, 5, 8]) assertJoined(rows, most);
  for (let seed = 1; seed < 40; seed++) {
    let random = seed;
    const next = (below: number) => (random = (random * 48_271) % 2_147_483_647) % below;
    const some = Array.from({ length: 60 }, (_, i) => made(i + 1, i && next(5) ? 1 + next(i) : null));
    const tree = treeRows(branchesOf(some), 'started');
    for (const most of [2, 3, 5]) assertJoined(tree, most);
  }
});

test('a row deeper than the columns keeps only the lines that pass', () => {
  const rows = treeRows(branchesOf([made(1, null), made(2, 1), made(3, 2), made(4, 3), made(5, 1)]), 'started');
  const passing = { column: 2, own: false, on: true };
  assert.deepEqual(treeLines(rows[3]!, 2), [passing]);
  assert.deepEqual(treeLines(rows[3]!, 8), [passing, { column: 4, own: true, on: false }]);
});

test('a very long chain is a tree as well', () => {
  const chain = Array.from({ length: 20_000 }, (_, i) => made(i + 1, i || null));
  const rows = treeRows(branchesOf([...chain, made(20_001, 1)]), 'started');
  assert.equal(rows.length, 20_001);
  assert.deepEqual([rows[19_999]!.level, rows[20_000]!.level, rows[20_000]!.more], [20_000, 2, false]);
  assert.deepEqual(treeLines(rows[19_999]!, 3), [{ column: 2, own: false, on: true }]);
});

test('a tree under a finger keeps its order, and stays a tree', () => {
  const before = treeRows(branchesOf([made(1, null), made(2, 1, 9), made(3, 1, 1), made(4, 3)]), 'cpu');
  // 3 is now the busiest, 2 has ended, and 5 is new below 1.
  const now = treeRows(branchesOf([made(1, null), made(3, 1, 9), made(4, 3), made(5, 1, 50)]), 'cpu');
  const held = inHeldTree(now, before);
  assert.deepEqual(held.map((row) => row.process.pid), [1, 2, 3, 4, 5]);
  assertJoined(held, 8);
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
