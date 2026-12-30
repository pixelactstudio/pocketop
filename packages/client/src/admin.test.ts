import assert from 'node:assert/strict';
import { test } from 'node:test';

import { allowAllCommand, allowCommand, deviceWord, shellWord } from './admin.ts';

test('a command for one permission repeats the others', () => {
  const has = { kill: true, services: false, alerts: false, logs: false, settings: false, invite: false };
  assert.equal(allowCommand('d1', has, 'alerts'), 'pocketop devices allow d1 --kill --alerts');
  assert.equal(
    allowCommand('d1', { ...has, alerts: true }, 'services'),
    'pocketop devices allow d1 --kill --services --alerts',
  );
  assert.equal(allowCommand('d1', has, 'logs'), 'pocketop devices allow d1 --kill --logs');
  assert.equal(allowAllCommand('d1', 1), 'pocketop devices allow d1 --kill --services --alerts');
  assert.match(allowAllCommand('d1', 2), /--alerts --logs --settings$/);
  assert.match(allowAllCommand('d1', 9), /--settings --invite$/);
  assert.equal(allowCommand('d1', { ...has, invite: true }, 'logs'), 'pocketop devices allow d1 --kill --logs --invite');
});

test('a name of a machine stays one word of a command', () => {
  assert.equal(shellWord('nginx.service'), 'nginx.service');
  assert.equal(shellWord('a$(reboot).service'), "'a$(reboot).service'");
  assert.equal(shellWord("x'; reboot; \u2019"), "'x; reboot; '");
  assert.equal(deviceWord('4f2a', 'anything'), '4f2a');
  assert.equal(deviceWord('', 'm\u00fcller"; $(reboot) `x` %y%, browser'), '"m\u00fcller reboot x y, browser"');
});
