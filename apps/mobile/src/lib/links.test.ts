import assert from 'node:assert/strict';
import { test } from 'node:test';

import { alertLink, LAST_PROCESS, LIST_LINK, machineLink, numberOf, pageOf } from './links.ts';

test('a strange name stays one value', () => {
  const subject = 'C:\\ & 100% #1?/../../pair';
  const page = pageOf(alertLink({ machine: 'ab_-', rule: 'disk full', subject, since: 5 }))!;
  assert.ok(page.startsWith('/machine/ab_-/alert?'));
  const query = new URLSearchParams(page.split('?')[1]);
  assert.deepEqual([...query], [['rule', 'disk full'], ['subject', subject], ['since', '5']]);
});

test('takes only whole numbers from a link', () => {
  assert.equal(numberOf('1798020000198'), 1_798_020_000_198);
  assert.equal(numberOf('4294967295', LAST_PROCESS), LAST_PROCESS);
  assert.equal(numberOf('4294967296', LAST_PROCESS), null);
  for (const wrong of [undefined, '', '0', '-5', '1.5', '1e3', ' 7', '0x10', 'NaN', 'Infinity', '9007199254740993', '9'.repeat(400)]) {
    assert.equal(numberOf(wrong), null, wrong);
  }
});

test('knows its own links only', () => {
  assert.equal(pageOf(LIST_LINK), '/');
  assert.equal(pageOf(machineLink('a/b')), '/machine/a%2Fb');
  assert.equal(pageOf('pocketop:///widget?id=7'), '/widget?id=7');
  assert.equal(pageOf('pocketop:///settings/update'), '/settings/update');
  assert.equal(pageOf('pocketop:///settings/usage'), null);
  assert.equal(pageOf('pocketop://pair?v=1'), null);
  assert.equal(pageOf('https://example.com/machine/a'), null);
});
