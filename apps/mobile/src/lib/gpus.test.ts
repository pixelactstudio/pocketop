import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Gpu } from '@pocketop/protocol';

import { gpuName, shownGpu } from './gpus.ts';

const card = (name: string, asleep = false): Gpu => ({
  name, asleep, usage: null, memoryUsed: null, memoryTotal: null, celsius: null, watts: null, programs: null,
});

test('shows the pinned graphics card, or else the first that is awake', () => {
  const cards = [card('RTX 4090', true), card('AMD GPU'), card('AMD GPU 2')];
  assert.equal(shownGpu(cards, null), 1);
  assert.equal(shownGpu(cards, 'AMD GPU 2'), 2);
  assert.equal(shownGpu(cards, 'RTX 4090'), 0, 'also while it sleeps');
  assert.equal(shownGpu(cards, 'taken out'), 1);
  assert.equal(shownGpu([card('RTX 4090', true)], undefined), 0);
  assert.equal(shownGpu([], 'RTX 4090'), 0);
});

test('says the model of a graphics card, or all of a name without one', () => {
  for (const [name, short] of [
    ['NVIDIA GeForce RTX 3050 Laptop GPU', 'RTX 3050'],
    ['NVIDIA GeForce RTX 4090 2', 'RTX 4090 2'],
    ['AMD Radeon RX 7900 XTX', 'RX 7900 XTX'],
    ['Intel(R) UHD Graphics 770', 'UHD Graphics 770'],
    ['AMD GPU 2', 'AMD GPU 2'],
    ['AMD Radeon(TM) Graphics', 'AMD Radeon(TM) Graphics'],
    ['Apple M3 Max', 'Apple M3 Max'],
  ] as const) assert.equal(gpuName(name), short);
});
