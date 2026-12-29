import assert from 'node:assert/strict';
import { test } from 'node:test';

import { asked, bySource, minutesOf, numbered } from './log.ts';

const line = (source: string, time = 1) => ({ time, severity: 'info' as const, source, message: 'x' });

test('minutes without lines are there as zeros', () => {
  const found = { time: 120_000, lines: 3, warnings: 1, errors: 0 };
  assert.deepEqual(
    minutesOf([found], 60_500, 3).map(({ time, lines }) => [time, lines]),
    [
      [60_000, 0],
      [120_000, 3],
      [180_000, 0],
    ],
  );
});

test('lines by source, and a number of their own', () => {
  assert.deepEqual(bySource([line('b'), line('a'), line('a')]), [
    { source: 'a', lines: 2 },
    { source: 'b', lines: 1 },
  ]);
  const [first, second] = numbered([line('a'), line('a')]);
  assert.notEqual(first!.id, second!.id);
});

test('a unit is asked for, a program is searched and picked', () => {
  const unit = asked({ source: 'ssh.service', severity: null, search: null });
  assert.deepEqual(unit.query, { service: 'ssh.service', severity: null, search: null });
  assert.equal(unit.keeps(line('ssh.service')), true);
  const program = asked({ source: 'node', severity: 'critical', search: null });
  assert.deepEqual(program.query, { service: null, severity: 'critical', search: 'node' });
  assert.equal(program.keeps(line('nginx.service')), false);
  assert.equal(program.keeps(line('node')), true);
});
