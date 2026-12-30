import assert from 'node:assert/strict';
import test from 'node:test';

import { explain, isFinal } from './reasons.ts';

test('a machine that is away is asked again, one that says no is not', () => {
  for (const reason of ['network', 'offline', 'certificate', 'limit', 'ssh']) assert.equal(isFinal(reason), false, reason);
  for (const reason of ['unknown', 'revoked', 'version', 'signature', 'key', 'sshLogin', 'sshMissing', 'moved', 'other', 'constructor']) {
    assert.equal(isFinal(reason), true, reason);
  }
  assert.match(explain('offline'), /does not answer/);
  assert.match(explain('revoked'), /Add it again/);
  assert.match(explain('sshMissing'), /not installed/);
});
