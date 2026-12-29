import assert from 'node:assert/strict';
import { test } from 'node:test';

import { processorHeat } from './sensors.ts';

const at = (label: string, celsius: number) => ({ label, celsius, critical: null });

test('the processor is as hot as its hottest sensor', () => {
  assert.equal(processorHeat([at('coretemp Package id 0', 50), at('coretemp Core 3', 61), at('nvme Composite', 70)]), 61);
  assert.equal(processorHeat([at('k10temp Tctl', 44)]), 44);
});

test('no sensor of the processor is no temperature, not zero', () => {
  assert.equal(processorHeat([at('nvme Composite', 40), at('r8169 temp1', 55)]), null);
});
