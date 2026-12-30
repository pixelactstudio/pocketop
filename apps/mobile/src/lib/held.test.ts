import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Connection, State } from '@pocketop/client/connection.ts';

import { followShown, hold, shownOf } from '../held.ts';

/** Only what a held graph needs of a connection. */
const connect = () => {
  const listeners = new Set<() => void>();
  return {
    state: { edits: 0 } as State,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    next() {
      this.state = { edits: this.state.edits + 1 } as State;
      for (const listener of listeners) listener();
    },
  };
};

test('a page shows the moment that is held, and the present again after it', () => {
  const [one, other] = [connect(), connect()];
  const [held, free] = [one, other].map((each) => each as unknown as Connection) as [Connection, Connection];
  let heard = 0;
  const stop = followShown(held)(() => heard++);
  assert.equal(followShown(held), followShown(held));

  const letGo = hold(held);
  assert.equal(heard, 1);
  one.next();
  other.next();
  assert.deepEqual([shownOf(held).edits, shownOf(free).edits], [0, 1]);

  // A second finger takes over, and the first one that lets go changes nothing.
  const letGoAgain = hold(held);
  letGo();
  one.next();
  assert.equal(shownOf(held).edits, 1);
  letGoAgain();
  assert.equal(shownOf(held).edits, 2);

  stop();
  const before = heard;
  one.next();
  assert.equal(heard, before);
});
