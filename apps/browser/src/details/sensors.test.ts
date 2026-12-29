import assert from 'node:assert/strict';
import { test } from 'node:test';

import { around, processorHeat } from './sensors.ts';

const at = (label: string, celsius: number) => ({ label, celsius, critical: null });

test('the processor is as hot as its hottest sensor', () => {
  assert.equal(processorHeat([at('coretemp Package id 0', 50), at('coretemp Core 3', 61), at('nvme Composite', 70)]), 61);
  assert.equal(processorHeat([at('k10temp Tctl', 44)]), 44);
});

test('no sensor of the processor is no temperature, not zero', () => {
  assert.equal(processorHeat([at('nvme Composite', 40), at('r8169 temp1', 55)]), null);
});

test('a scale of temperatures reaches past the limit, and starts at 30 °C or below', () => {
  assert.deepEqual(around(100, [50, 60]), { top: 110, bottom: 30 });
  assert.deepEqual(around(null, [95, 12]), { top: 100, bottom: 10 });
  assert.deepEqual(around(null, []), { top: 90, bottom: 30 });
});
