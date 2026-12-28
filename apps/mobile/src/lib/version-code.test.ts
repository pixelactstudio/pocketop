import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { test } from 'node:test';

const plugin = createRequire(import.meta.url)('../../plugins/with-version-code.js') as (config: {
  version: string;
  android: { versionCode?: number };
}) => { android: { versionCode?: number } };

const code = (version: string) => plugin({ version, android: {} }).android.versionCode!;

test('the versionCode grows with each build, over the builds that are installed already', () => {
  // 1001 is what every nightly build had before the run number.
  const order = [
    '0.1.1-nightly.20261228.11',
    '0.1.1-nightly.20261228.12',
    '0.1.1',
    '0.1.2-nightly.20261229.13',
    '0.2.0',
    '0.2.1-nightly.20261230.14',
    '1.0.0',
  ].map(code);
  assert.ok(order[0]! > 1001);
  assert.deepEqual(order, [...new Set(order)].sort((a, b) => a - b));
  assert.equal(code('0.1.1-nightly.20261228.11'), 10_100_011);
  for (const wrong of ['0.1.1-nightly.20261228', '0.1.1-nightly.20261228.99999', '0.100.0', '3.0.0']) {
    assert.throws(() => code(wrong), wrong);
  }
});
