import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Telemetry } from '@pocketop/protocol';
import type { Action } from '@pocketop/client/connection.ts';

import {
  anyOn,
  checkWishes,
  follow,
  isOn,
  type Known,
  machineLine,
  offInFile,
  toSend,
  type Wish,
  wishForAll,
  withWish,
} from './machine-telemetry.ts';

const telemetry = (parts: Partial<Telemetry> = {}): Telemetry => ({
  usage: true,
  crashes: true,
  chosen: true,
  asks: false,
  inFile: [],
  lastSent: null,
  ...parts,
});
const known = (parts: Partial<Known> = {}): Known => ({
  online: true,
  old: false,
  may: true,
  telemetry: telemetry(),
  wish: undefined,
  ...parts,
});
const off = telemetry({ usage: false, crashes: false });

test('what a row says', () => {
  const says = (parts: Partial<Known>) => machineLine(known(parts));
  assert.equal(says({}), 'Sends usage data and crash reports');
  assert.equal(says({ telemetry: telemetry({ crashes: false }) }), 'Sends usage data');
  assert.equal(says({ telemetry: telemetry({ usage: false }) }), 'Sends crash reports');
  assert.equal(says({ telemetry: off }), 'Sends nothing');
  assert.equal(says({ telemetry: { ...off, chosen: false, asks: true } }), 'Not decided yet: sends nothing');
  assert.equal(says({ telemetry: { ...off, chosen: false, asks: null } }), 'Sends nothing yet');
  assert.equal(says({ telemetry: { ...off, usage: true, chosen: false, asks: true } }), 'Sends usage data');
  assert.equal(says({ old: true, wish: { usage: false } }), 'Sends nothing: this version is older');
  assert.equal(says({ online: false, wish: { usage: false } }), 'Pending');
  assert.equal(says({ online: false, telemetry: null }), 'Cannot be reached');
  assert.equal(says({ telemetry: null }), 'Reading');
});

test('what is not known counts as on, so that it can be turned off', () => {
  assert.equal(isOn('usage', known({ telemetry: null })), true);
  assert.equal(isOn('usage', known({ old: true, telemetry: null })), false);
  assert.equal(isOn('usage', known({ telemetry: null, wish: { usage: false } })), false);
  assert.equal(anyOn(known({ telemetry: off })), false);
  assert.equal(anyOn(known({ telemetry: off, wish: { crashes: true } })), true);
});

test('the switch for all turns off everywhere, and on only where the phone may', () => {
  const none = { usage: false, crashes: false };
  for (const one of [known(), known({ old: true }), known({ may: false }), known({ online: false, may: null })]) {
    assert.deepEqual(wishForAll(false, one), none);
  }
  assert.deepEqual(wishForAll(true, known({ telemetry: off })), { usage: true, crashes: true });
  assert.deepEqual(wishForAll(true, known({ old: true })), {});
  assert.deepEqual(wishForAll(true, known({ may: false })), {});
  assert.deepEqual(wishForAll(true, known({ telemetry: null, may: null })), { usage: true, crashes: true });
  const file = known({ telemetry: telemetry({ usage: false, inFile: ['usage'] }) });
  assert.equal(offInFile('usage', file), true);
  assert.equal(offInFile('crashes', file), false);
  assert.deepEqual(wishForAll(true, file), { crashes: true });
});

test('turning off is always sent, turning on only with the right', () => {
  assert.deepEqual(toSend({ usage: false, crashes: true }, false), { usage: false });
  assert.deepEqual(toSend({ usage: false, crashes: true }, true), { usage: false, crashes: true });
  assert.equal(toSend({ crashes: true }, false), null);
});

test('wishes are kept per machine, and go when they are empty', () => {
  const wishes = withWish({ a: { usage: false } }, 'b', { crashes: true });
  assert.deepEqual(wishes, { a: { usage: false }, b: { crashes: true } });
  assert.deepEqual(withWish(wishes, 'a', null), { b: { crashes: true } });
  assert.deepEqual(withWish(wishes, 'b', {}), { a: { usage: false } });
  assert.deepEqual(checkWishes({ a: { usage: false, other: 1 }, b: { usage: 'yes' }, c: null }), { a: { usage: false } });
  assert.deepEqual(checkWishes(null), {});
});

test('what is chosen while the machine answers still reaches it, also when it refuses', async () => {
  for (const refuses of [false, true]) {
    let wish: Wish | undefined = { usage: true };
    const listeners = new Set<() => void>();
    const wishes = {
      get: () => wish,
      set(next: Wish | null) {
        wish = next ?? undefined;
        for (const listener of listeners) listener();
      },
      subscribe(listener: () => void) {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    };
    const sent: Action[] = [];
    let reads = 0;
    let answer: () => void = () => {};
    const connection = {
      state: { status: 'online', tooOldFor: [], permissions: { settings: true } },
      subscribe: () => () => {},
      act(action: Action) {
        sent.push(action);
        return new Promise<void>((done, fail) => {
          answer = refuses && sent.length === 1 ? () => fail(new Error('Denied')) : done;
        });
      },
      async telemetry() {
        reads++;
        return off;
      },
    };
    const { again, stop } = follow(connection as unknown as Parameters<typeof follow>[0], wishes, () => {});
    wishes.set({ usage: false });
    again();
    answer();
    await new Promise(setImmediate);
    assert.deepEqual(sent, [
      { type: 'setTelemetry', usage: true },
      { type: 'setTelemetry', usage: false },
    ]);
    assert.deepEqual(wish, { usage: false }, 'it waits for the answer');
    answer();
    await new Promise(setImmediate);
    assert.equal(wish, undefined);
    assert.equal(sent.length, 2);
    assert.ok(reads > 0);
    stop();
  }
});
