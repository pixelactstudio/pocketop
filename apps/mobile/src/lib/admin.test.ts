import assert from 'node:assert/strict';
import { test } from 'node:test';

import { allowAllCommand, allowCommand } from './admin.ts';

test('a command for one permission repeats the others', () => {
  const has = { kill: true, services: false, alerts: false, logs: false, settings: false };
  assert.equal(allowCommand('d1', has, 'alerts'), 'pocketop devices allow d1 --kill --alerts');
  assert.equal(
    allowCommand('d1', { ...has, alerts: true }, 'services'),
    'pocketop devices allow d1 --kill --services --alerts',
  );
  assert.equal(allowCommand('d1', has, 'logs'), 'pocketop devices allow d1 --kill --logs');
  assert.equal(allowAllCommand('d1', 1), 'pocketop devices allow d1 --kill --services --alerts');
  assert.match(allowAllCommand('d1', 2), /--alerts --logs --settings$/);
});
