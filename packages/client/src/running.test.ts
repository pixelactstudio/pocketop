import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Process } from '@pocketop/protocol';

import { inHeldRows, rowsOfFamilies, rowsOfProcesses, shownValues } from './running.ts';

const process = (pid: number, name: string, cpu: number, parts: Partial<Process> = {}): Process => ({
  pid,
  parent: null,
  name,
  command: name,
  user: 'root',
  service: null,
  container: null,
  cpu,
  memory: pid * 1024 ** 2,
  readRate: 0,
  writeRate: 0,
  downRate: null,
  upRate: null,
  started: pid,
  ...parts,
});

test('processes of one name in one place are one row with the sum', () => {
  const rows = rowsOfProcesses(
    [
      process(1, 'postgres', 40, { service: 'postgresql.service' }),
      process(2, 'postgres', 70, { service: 'postgresql.service' }),
      process(3, 'postgres', 5, { container: 'shop' }),
      process(4, 'node', 100),
    ],
    'CPU',
  );
  assert.deepEqual(
    rows.map(({ name, use, processes }) => [name, use.cpu, processes.map(({ pid }) => pid)]),
    [
      ['postgres', 110, [2, 1]],
      ['node', 100, [4]],
      ['postgres', 5, [3]],
    ],
  );
  assert.deepEqual(rowsOfProcesses([process(5, 'b', 1), process(6, 'A', 0)], 'Name').map(({ name }) => name), ['A', 'b']);
});

test('what looks the same does not swap places', () => {
  const rows = rowsOfProcesses([process(1, 'b', 1.001), process(2, 'a', 1.002)], 'CPU');
  assert.deepEqual(rows.map(({ name }) => name), ['a', 'b']);
  // Both read as 0, and then as 0.02 cores.
  assert.deepEqual(rowsOfProcesses([process(1, 'b', 0.04), process(2, 'a', 0.01)], 'CPU').map(({ name }) => name), ['a', 'b']);
  assert.deepEqual(rowsOfProcesses([process(1, 'b', 2.4), process(2, 'a', 1.6)], 'CPU').map(({ name }) => name), ['a', 'b']);
  assert.deepEqual(rowsOfProcesses([process(1, 'b', 2.6), process(2, 'a', 1.6)], 'CPU').map(({ name }) => name), ['b', 'a']);
});

test('a family has all its processes, the one that uses the most first', () => {
  const service = { service: 'postgresql.service' };
  const [first, second] = rowsOfFamilies(
    [process(1, 'postgres', 2, service), process(2, 'postgres', 70, { ...service, parent: 1 }), process(3, 'bash', 9)],
    'CPU',
  );
  assert.deepEqual(
    [first!.kind, first!.name, first!.processes.map(({ pid }) => pid), second!.kind],
    ['service', 'postgresql', [2, 1], 'process'],
  );
});

test('two units that are shown alike are two families', () => {
  const rows = rowsOfFamilies(
    [process(1, 'dbus', 1, { service: 'dbus.service' }), process(2, 'dbus', 1, { service: 'dbus' })],
    'CPU',
  );
  assert.equal(new Set(rows.map((row) => row.key)).size, 2);
});

test('the value of the sorting stands first', () => {
  const [row] = rowsOfProcesses([process(1024, 'a', 610)], 'CPU');
  assert.deepEqual(shownValues(row!.use, 'CPU'), { value: '6.1 cores', other: '1.0 GB' });
  assert.deepEqual(shownValues(row!.use, 'Memory'), { value: '1.0 GB', other: '6.1 cores' });
  assert.equal(shownValues(row!.use, 'Network').value, '–', 'not measured is not nothing');
});

test('under a finger the order stays, and the values do not', () => {
  const held = rowsOfProcesses([process(1, 'a', 30), process(2, 'b', 20), process(3, 'c', 10)], 'CPU');
  const now = rowsOfProcesses([process(1, 'a', 1), process(3, 'c', 90), process(4, 'd', 99)], 'CPU');
  assert.deepEqual(
    inHeldRows(now, held).map(({ name, use }) => [name, use.cpu]),
    [['a', 1], ['b', 20], ['c', 90], ['d', 99]],
  );
});
