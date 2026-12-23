import assert from 'node:assert/strict';
import { test } from 'node:test';

import { kindLabel, KINDS, nameProblem, receiverOf, RECEIVERS } from './receivers.ts';

test('every type becomes what the agent expects', () => {
  const url = ' https://a.b/c ';
  const token = 't\n';
  assert.deepEqual(KINDS.map((kind) => receiverOf(kind, {
    url, token, chat: '1', host: 'h', port: '465', user: 'u', password: ' p ', from: 'a@b', to: 'a@b, c@d;', body: ' {} ',
  })), [
    { type: 'ntfy', url: 'https://a.b/c', token: 't' },
    { type: 'telegram', token: 't', chat: '1' },
    { type: 'discord', url: 'https://a.b/c' },
    { type: 'slack', url: 'https://a.b/c' },
    { type: 'gotify', url: 'https://a.b/c', token: 't' },
    { type: 'email', host: 'h', port: 465, user: 'u', password: ' p ', from: 'a@b', to: ['a@b', 'c@d'] },
    { type: 'webhook', url: 'https://a.b/c', body: ' {} ' },
  ]);
  assert.deepEqual(receiverOf('ntfy', { url, token: ' ' }), { type: 'ntfy', url: 'https://a.b/c', token: null });
  assert.deepEqual(receiverOf('email', { host: 'h', from: 'a', to: 'b' }), {
    type: 'email', host: 'h', port: null, user: null, password: null, from: 'a', to: ['b'],
  });
});

test('says what is missing, without what was typed', () => {
  for (const kind of KINDS) assert.match(receiverOf(kind, {}) as string, /^Still empty/);
  for (const port of ['0', '65536', '5.5', 'hunter2']) {
    const problem = receiverOf('email', { host: 'h', from: 'a', to: 'b', port }) as string;
    assert.match(problem, /1 to 65535/);
    assert.ok(!problem.includes('hunter2'));
  }
});

test('tokens and passwords are hidden', () => {
  const fields = KINDS.flatMap((kind) => RECEIVERS[kind].fields);
  const secrets = fields.filter(({ key }) => ['token', 'password'].includes(key));
  assert.equal(secrets.length, 4);
  assert.ok(secrets.every(({ secret }) => secret));
});

test('a new receiver does not replace another one', () => {
  assert.match(nameProblem(' ', [])!, /name/);
  assert.match(nameProblem('phone ', ['phone'])!, /already/);
  assert.equal(nameProblem('mail', ['phone']), null);
  assert.equal(kindLabel('constructor'), 'constructor');
});
