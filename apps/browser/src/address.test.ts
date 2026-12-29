import assert from 'node:assert/strict';
import test from 'node:test';

import { fromAddress, toAddress } from './address.ts';

test('every name comes back from the address, and none of them is a step in the path', () => {
  for (const name of ['nginx.service', '/', '/home/a b', '.', '..', '...', 'new', 'newer', '~', '~..', 'a%2F..', '?#&;=+', 'ü 🙂', 'a\\b']) {
    const part = encodeURIComponent(toAddress(name));
    assert.equal(fromAddress(decodeURIComponent(part)), name);
    // What a browser does with the path.
    assert.equal(new URL(`/x/${part}`, 'http://localhost').pathname, `/x/${part}`, name);
    assert.notEqual(part, 'new');
  }
});
