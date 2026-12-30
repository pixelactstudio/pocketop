import assert from 'node:assert/strict';
import { test } from 'node:test';

import { shortly, signOf } from './why.ts';

test('says a finding in a few words', () => {
  const cases = [
    ['The processor was 75% busy', 'processor 75% busy'],
    ['Memory was 97% full', 'memory 97% full'],
    ['Swap was 50% full', 'swap 50% full'],
    ['The disk /home was busy 99% of the time', 'disk /home busy 99% of the time'],
    ['The disk / is 97% full', 'disk / 97% full'],
    ['eth0 received 8.6 MB/s', 'eth0 received 8.6 MB/s'],
    ['NVIDIA RTX 4070 was 80% busy', 'NVIDIA RTX 4070 80% busy'],
    ['The sensor core 1 was at 61 °C', 'sensor core 1 at 61 °C'],
  ] as const;
  for (const [says, short] of cases) assert.equal(shortly(says), short);
});

test('has a sign for each thing, and one for what it does not know', () => {
  assert.equal(signOf({ metric: 'swap.used_percent' }), 'memory');
  assert.equal(signOf({ metric: 'gpu.used_percent' }), 'graphics');
  assert.equal(signOf({ metric: 'fan.rpm' }), 'info');
});
