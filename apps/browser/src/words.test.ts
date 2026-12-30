import assert from 'node:assert/strict';
import test from 'node:test';

import { linkCommand, signInHelp, TROUBLE, troubleOf, troubleSaid, type Trouble, webCommand } from './words.ts';

const tried = (reason: string) => [{ host: 'here', reason }];

test('only an online connection with an update is live', () => {
  assert.equal(troubleOf({ status: 'online', tried: [], ahead: 12 }), null);
  assert.equal(troubleOf({ status: 'online', tried: [], ahead: null }), 'connecting');
  assert.equal(troubleOf({ status: 'off', tried: [], ahead: 12 }), 'connecting');
  // Right after a loss, and while a hidden tab comes back.
  assert.equal(troubleOf({ status: 'connecting', tried: tried('network'), ahead: 12 }), 'connecting');
});

test('each reason of the server has its words', () => {
  assert.equal(troubleOf({ status: 'offline', tried: tried('network'), ahead: 12 }), 'stopped');
  assert.equal(troubleOf({ status: 'offline', tried: tried('limit'), ahead: null }), 'limit');
  assert.equal(troubleOf({ status: 'refused', tried: tried('login'), ahead: null }), 'login');
  assert.equal(troubleOf({ status: 'refused', tried: tried('unknown'), ahead: null }), 'unknown');
  assert.equal(troubleOf({ status: 'refused', tried: tried('failed'), ahead: null }), 'failed');
  // A message that no server of this version would send ends it without a reason.
  assert.equal(troubleOf({ status: 'refused', tried: [], ahead: 12 }), 'failed');
  for (const reason of ['ssh', 'sshLogin', 'sshMissing', 'moved'] as const) {
    assert.equal(troubleOf({ status: 'refused', tried: tried(reason), ahead: null }), reason);
  }
  // A question counts more than what happened before it.
  const ask = { kind: 'password', prompt: '', answer: () => {} } as const;
  assert.equal(troubleOf({ status: 'offline', tried: tried('network'), ahead: null, ask }), 'asking');
});

test('why another machine is not reached has its words, with its name', () => {
  for (const reason of ['offline', 'revoked', 'certificate', 'version'] as const) {
    assert.equal(troubleOf({ status: 'refused', tried: tried(reason), ahead: null }), reason);
    assert.ok(TROUBLE[reason].short && TROUBLE[reason].help);
  }
  assert.equal(troubleSaid('offline', 'box $& one').title, 'box $& one does not answer');
  assert.equal(troubleSaid('offline', null).title, 'This computer does not answer');
  assert.equal(troubleSaid('failed', null).title, 'Pocketop could not open this computer');
  for (const trouble of Object.keys(TROUBLE) as Trouble[]) assert.doesNotMatch(troubleSaid(trouble, 'a').title, /[{}]/);
});

test('the commands and the words fit the device', () => {
  for (const here of ['127.0.0.1', 'localhost', 'pocketop.localhost']) {
    assert.equal(webCommand(here), 'pocketop web');
    assert.equal(linkCommand(here), 'pocketop web --link');
    assert.doesNotMatch(signInHelp(here), /Tailscale/);
  }
  assert.equal(webCommand('atlas.tail1234.ts.net'), 'pocketop web --tailscale on');
  assert.equal(linkCommand('atlas.tail1234.ts.net'), 'pocketop web --tailscale on --link');
  assert.match(signInHelp('atlas.tail1234.ts.net'), /^Sign this device in to Tailscale.+`pocketop web --tailscale on --link`/);
});
