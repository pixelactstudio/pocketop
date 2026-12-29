import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Process, Service } from '@pocketop/protocol';

import { endsWith, endThem, notEnded, notRestarted, startedBy } from './end.ts';

const process = (pid: number, more: Partial<Process> = {}): Process => ({
  pid,
  parent: null,
  name: `p${pid}`,
  command: '',
  user: 'me',
  service: null,
  container: null,
  cpu: 0,
  memory: 0,
  readRate: 0,
  writeRate: 0,
  downRate: null,
  upRate: null,
  started: pid,
  ...more,
});

const service = (name: string, pid: number): Service => ({
  name,
  description: '',
  state: 'running',
  pid,
  enabled: true,
  memory: null,
  restarts: null,
  since: null,
});

test('children and theirs, but not one that is older than its parent', () => {
  const root = process(10);
  const all = [root, process(11, { parent: 10 }), process(12, { parent: 11 }), process(5, { parent: 10 })];
  assert.deepEqual(startedBy([root], all).map(({ pid }) => pid).sort(), [11, 12]);
});

test('says what else stops', () => {
  const main = process(10, { container: 'shop' });
  const all = [main, process(11, { parent: 10, container: 'shop' })];
  assert.deepEqual(endsWith([main], all, [service('web.service', 10)]), [
    'It started 1 other process, which may end with it.',
    'It is the main process of the service web, which stops with it.',
  ]);
  assert.deepEqual(endsWith(all, all, []), ['The container shop has no other process, so it stops.']);
  assert.deepEqual(endsWith([all[1]!], all, []), []);
});

test('asks the older first, takes a gone one as ended, and waits', async () => {
  const running = new Set([1, 2, 3, 4]);
  const asked: number[] = [];
  const found = await endThem(
    [process(4), process(1), process(3), process(2)],
    async ({ pid }) => {
      asked.push(pid);
      if (pid === 2) throw new Error('This process has already ended.');
      if (pid === 3) throw new Error('Operation not permitted.');
      // The first takes the last with it, and the third stays.
      if (pid === 1) running.delete(1), running.delete(4);
    },
    ({ pid }) => running.has(pid),
    async () => {},
  );
  assert.deepEqual(asked, [1, 2, 3]);
  assert.deepEqual(found.failed.map(({ one }) => one.pid), [3]);
  assert.deepEqual(found.left, []);
  assert.match(notEnded(found, 4, 'atlas')!, /^1 of 4 were not ended\. p3 \(3\): Operation not permitted\. .*sudo pocketop/);
});

test('one that does not close is told, with how to force it', async () => {
  const found = await endThem([process(7)], async () => {}, () => true, async () => {}, 500);
  assert.match(notEnded(found, 1, 'atlas')!, /^p7 \(7\) still runs\..*press x and then f\.$/);
  assert.equal(notEnded({ failed: [], left: [], unseen: [] }, 1, 'atlas'), null);
});

test('without a list of processes, all are asked and none counts as ended', async () => {
  const asked: number[] = [];
  const found = await endThem([process(7)], async ({ pid }) => void asked.push(pid), () => null, async () => {}, 500);
  assert.deepEqual(asked, [7]);
  assert.deepEqual([found.left, found.unseen.map(({ pid }) => pid)], [[], [7]]);
  assert.match(notEnded(found, 1, 'atlas')!, /^p7 \(7\) was asked to close\. .*cannot be seen/);
});

test('a refused restart says how to do it here', () => {
  assert.match(notRestarted('Interactive authentication required.', 'a.service', 'Arch Linux', true, 'atlas'), /sudo systemctl restart a\.service/);
  assert.match(notRestarted('nginx.service is not running.', 'nginx.service', 'Arch Linux', false, 'atlas'), /log of the service/);
});
