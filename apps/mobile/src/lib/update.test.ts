import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Updating } from '../../modules/pocketop-phone/index.ts';
import { checkUpdate, isDue, isNewer, isUpdated, lineOf, lookUp, offered, pageOf, RELEASES, versionFrom, versionIn } from './update.ts';

const HOUR = 3_600_000;

test('the version in the address of the latest release', () => {
  assert.equal(versionFrom(`${RELEASES}/tag/v0.1.0`), '0.1.0');
  assert.equal(versionFrom(`${RELEASES}/tag/v1.2.3-nightly.20261225`), '1.2.3-nightly.20261225');
  for (const address of [
    RELEASES,
    `${RELEASES}/tag/nightly`,
    `${RELEASES}/tag/v1.2`,
    `${RELEASES}/tag/v1.02.3`,
    `${RELEASES}/tag/v1.2.3000`,
    `${RELEASES}/tag/v1.2.3-rc.1`,
    `${RELEASES}/tag/v1.2.3?a=b`,
    `${RELEASES}/tag/v1.2.3/../../x`,
    'https://example.com/releases/tag/v1.2.3',
  ]) {
    assert.equal(versionFrom(address), null, address);
  }
});

test('which version is newer', () => {
  for (const [newer, older] of [
    ['0.2.0', '0.1.0'],
    ['0.10.0', '0.9.9'],
    ['1.0.0', '0.999.999'],
    ['0.1.1', '0.1.1-nightly.20261225'],
    ['0.1.1-nightly.20261226', '0.1.1-nightly.20261225'],
    ['0.1.1-nightly.20261225', '0.1.0'],
    ['0.1.1-nightly.20261228.11', '0.1.1-nightly.20261228.9'],
    ['0.1.1-nightly.20261228.11', '0.1.1-nightly.20261228'],
    ['0.1.1', '0.1.1-nightly.20261228.11'],
  ] as const) {
    assert.ok(isNewer(newer, older), `${newer} after ${older}`);
    assert.ok(!isNewer(older, newer), `${older} not after ${newer}`);
  }
  assert.ok(!isNewer('0.1.0', '0.1.0'));
  assert.ok(!isNewer('0.2.0', ''));
});

test('a release gets releases, and a nightly build nightly builds', () => {
  const nightly = '0.1.1-nightly.20261228.9';
  assert.equal(offered('0.1.1-nightly.20261228.11', nightly), '0.1.1-nightly.20261228.11');
  assert.equal(offered('0.2.0', '0.1.0'), '0.2.0');
  assert.equal(offered('0.2.0', nightly), null);
  assert.equal(offered('0.2.1-nightly.20261228.11', '0.2.0'), null);
  assert.equal(offered(nightly, nightly), null);
  assert.equal(offered(null, nightly), null);

  assert.equal(versionIn(`${nightly}\n`), nightly);
  for (const text of ['0.2.0', '', '<html>', `${nightly}/..`]) assert.equal(versionIn(text), null, text);

  assert.equal(pageOf('0.2.0'), `${RELEASES}/tag/v0.2.0`);
  assert.equal(pageOf(nightly), `${RELEASES}/tag/nightly`);
});

test('asks once a day, and an hour after a failure at the earliest', async () => {
  const now = 1_798_000_000_000;
  const first = checkUpdate(null);
  assert.ok(isDue(first, now));

  const { kept } = await lookUp(first, async () => '0.2.0', now);
  assert.equal(kept.found, '0.2.0');
  assert.ok(!isDue(kept, now + 23 * HOUR));
  assert.ok(isDue(kept, now + 24 * HOUR));
  assert.ok(isDue(kept, now - 48 * HOUR), 'the clock was put back');

  const offline = await lookUp(kept, () => Promise.reject(new Error('offline')), now + 24 * HOUR);
  assert.ok(offline.failed);
  assert.equal(offline.kept.found, '0.2.0', 'what was known stays');
  assert.ok(!isDue(offline.kept, now + 24.5 * HOUR));
  assert.ok(isDue(offline.kept, now + 25 * HOUR));

  const odd = await lookUp(kept, async () => null, now);
  assert.equal(odd.kept.found, null);
});

test('what was kept in another form counts for nothing', () => {
  assert.deepEqual(checkUpdate({ next: 'soon', found: '../x', dismissed: 3 }), {
    next: 0,
    found: null,
    dismissed: null,
    installed: null,
    wanted: null,
  });
});

test('knows that the app was updated', () => {
  const kept = checkUpdate(null);
  assert.ok(!isUpdated(kept, '0.2.0'), 'just installed');
  assert.ok(isUpdated({ ...kept, next: 5 }, '0.2.0'), 'from a version that did not keep its own');
  assert.ok(isUpdated({ ...kept, installed: '0.1.0' }, '0.2.0'));
  assert.ok(!isUpdated({ ...kept, next: 5, installed: '0.2.0' }, '0.2.0'));
});

test('the first screen says what becomes of an update', () => {
  const idle: Updating = { step: 'idle', version: null, done: 0, total: 0, problem: null };
  const kept = { ...checkUpdate(null), installed: '0.2.0' };
  const says = (updating: Partial<Updating>, change = {}, newer: string | null = '0.3.0') =>
    lineOf({ ...idle, version: '0.3.0', ...updating }, newer, { ...kept, ...change }, '0.2.0')?.text;

  assert.equal(says({}), 'Version 0.3.0 is out');
  assert.equal(says({}, { dismissed: '0.3.0' }), undefined);
  assert.equal(says({}, {}, null), undefined);
  assert.equal(says({ step: 'downloading' }), 'Downloading 0.3.0');
  assert.equal(says({ step: 'downloading', done: 199, total: 400 }), 'Downloading 0.3.0, 49%');
  assert.equal(says({ step: 'downloading', done: 5, total: 5 }, { dismissed: '0.3.0' }, null), 'Downloading 0.3.0, 100%');
  assert.equal(says({ step: 'installing' }), 'Preparing 0.3.0');
  assert.equal(says({ step: 'confirm' }), 'Version 0.3.0 is ready to install');
  assert.equal(says({ problem: 'cancelled' }), 'The update to 0.3.0 was cancelled');
  assert.equal(says({ problem: 'network' }), 'The update to 0.3.0 did not work');
  assert.equal(says({ problem: 'network' }, {}, '0.4.0'), 'Version 0.4.0 is out');
  assert.equal(says({}, { installed: '0.1.0' }, null), 'Updated to 0.2.0');
});
