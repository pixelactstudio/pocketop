import assert from 'node:assert/strict';
import test from 'node:test';
import { Connection } from '@pocketop/client/connection.ts';

import { HIDDEN_MS, LOST_MS, pauseWhenHidden, QUIET_MS, socketTransport } from './connections.ts';
import { troubleOf } from './words.ts';

class FakeSocket {
  readyState = 0;
  sent: string[] = [];
  isClosed = false;
  onopen = () => {};
  onmessage = (_: { data: string }) => {};
  onclose = () => {};
  send(text: string) {
    this.sent.push(text);
  }
  close() {
    this.isClosed = true;
  }
  open() {
    this.readyState = 1;
    this.onopen();
  }
}

test('a hidden tab closes the connection after a moment, and a visible one opens it again', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const sockets: FakeSocket[] = [];
  const transport = socketTransport('/live', () => 'token', () => {
    const socket = new FakeSocket();
    sockets.push(socket);
    return socket as unknown as WebSocket;
  });
  const connection = new Connection(transport, { hosts: ['this'], fingerprint: '', key: '', device: '' });
  let shown: DocumentVisibilityState = 'visible';
  let changed = () => {};
  const page = {
    get visibilityState() {
      return shown;
    },
    addEventListener: (_: string, listener: () => void) => void (changed = listener),
  } as Pick<Document, 'visibilityState' | 'addEventListener'>;
  pauseWhenHidden(page, () => connection.stop(), () => connection.start());

  connection.start();
  sockets[0]!.open();
  assert.deepEqual(sockets[0]!.sent, ['{"type":"hello","token":"token"}']);
  const level = { type: 'welcome', device: 'this', permissions: { kill: false, services: false }, hostName: 'box', level: 5 };
  sockets[0]!.onmessage({ data: JSON.stringify(level) });
  assert.equal(connection.state.status, 'online');

  // A short switch changes nothing.
  shown = 'hidden';
  changed();
  t.mock.timers.tick(HIDDEN_MS - 1);
  shown = 'visible';
  changed();
  t.mock.timers.tick(HIDDEN_MS);
  assert.equal(sockets[0]!.isClosed, false);
  assert.equal(sockets.length, 1);

  shown = 'hidden';
  changed();
  t.mock.timers.tick(HIDDEN_MS);
  assert.equal(sockets[0]!.isClosed, true);
  assert.equal(connection.state.status, 'off');
  shown = 'visible';
  changed();
  assert.equal(sockets.length, 2);
  connection.stop();
});

test('a refusal of a machine speaks of the browser, not of a phone', async () => {
  const socket = new FakeSocket();
  const transport = socketTransport('/live', () => 'token', () => socket as unknown as WebSocket);
  const connection = new Connection(transport, { hosts: ['this'], fingerprint: '', key: '', device: '' }, undefined, 'browser');
  connection.start();
  socket.open();
  socket.onmessage({ data: JSON.stringify({ type: 'welcome', device: 'd', permissions: { kill: true, services: true }, hostName: 'box', level: 5 }) });
  const done = connection.act({ type: 'kill', pid: 1, started: 1 });
  const { id } = JSON.parse(socket.sent.at(-1)!) as { id: number };
  socket.onmessage({ data: JSON.stringify({ type: 'reply', id, reply: { type: 'denied' } }) });
  await assert.rejects(done, /does not permit this browser/);
  connection.stop();
});

test('a server that stops answering is lost, and one that answers is not', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const socket = new FakeSocket();
  const transport = socketTransport('/live', () => 'token', () => socket as unknown as WebSocket);
  const connection = new Connection(transport, { hosts: ['this'], fingerprint: '', key: '', device: '' });
  connection.start();
  socket.open();
  const answer = (message: object) => socket.onmessage({ data: JSON.stringify(message) });
  answer({ type: 'welcome', device: 'd', permissions: { kill: false, services: false }, hostName: 'box', level: 5 });

  t.mock.timers.tick(QUIET_MS);
  assert.equal(socket.sent.at(-1), '{"id":0,"request":{"type":"alerts"}}');
  answer({ type: 'reply', id: 0, reply: { type: 'alerts', value: [] } });
  t.mock.timers.tick(LOST_MS);
  assert.equal(connection.state.status, 'online');

  t.mock.timers.tick(QUIET_MS);
  t.mock.timers.tick(LOST_MS);
  assert.equal(socket.isClosed, true);
  assert.equal(connection.state.status, 'connecting');
  connection.stop();
});

test('when the time to change things is up, the page connects again without a word about the server', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const sockets: FakeSocket[] = [];
  const transport = socketTransport('/live', () => 'token', () => {
    const socket = new FakeSocket();
    sockets.push(socket);
    return socket as unknown as WebSocket;
  });
  const connection = new Connection(transport, { hosts: ['this'], fingerprint: '', key: '', device: '' });
  const welcome = (may: boolean) => {
    sockets.at(-1)!.open();
    sockets.at(-1)!.onmessage({ data: JSON.stringify({ type: 'welcome', device: 'd', permissions: { kill: may, services: may }, hostName: 'box', level: 5 }) });
  };
  connection.start();
  welcome(true);
  assert.equal(connection.state.permissions.kill, true);

  // The server closes the socket, as `live.rs` does when the time is up.
  sockets[0]!.onclose();
  assert.equal(troubleOf(connection.state), 'connecting');
  t.mock.timers.tick(1000);
  assert.equal(sockets.length, 2);
  welcome(false);
  assert.equal(connection.state.status, 'online');
  assert.equal(connection.state.permissions.kill, false);
  connection.stop();
});

test('without its agent a machine has no alerts, and says so', () => {
  const socket = new FakeSocket();
  const transport = socketTransport('/live', () => 'token', () => socket as unknown as WebSocket);
  const connection = new Connection(transport, { hosts: ['this'], fingerprint: '', key: '', device: '' });
  connection.start();
  socket.open();
  const say = (message: object) => socket.onmessage({ data: JSON.stringify(message) });
  say({ type: 'welcome', device: 'd', permissions: { kill: false, services: false }, hostName: 'box', level: 5 });
  say({ type: 'alerts', alerts: [{ rule: 'r', subject: '', severity: 'warning', message: 'm', since: 1 }] });
  assert.equal(connection.state.alerts.length, 1);
  say({ type: 'source', agent: false, problem: null });
  assert.deepEqual([connection.state.agent, connection.state.alerts], [false, []]);
  say({ type: 'source', agent: true, problem: null });
  assert.equal(connection.state.agent, true);
  connection.stop();
});

test('a question of ssh waits for the user, and the quiet check starts only after welcome', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const socket = new FakeSocket();
  const transport = socketTransport('/live', () => 'token', () => socket as unknown as WebSocket);
  const connection = new Connection(transport, { hosts: ['carbon'], fingerprint: '', key: '', device: '' }, undefined, 'browser');
  const say = (message: object) => socket.onmessage({ data: JSON.stringify(message) });
  connection.start();
  socket.open();
  say({ type: 'ask', id: 1, kind: 'password', prompt: "me@box's password:\u202e" });
  assert.equal(connection.state.ask?.kind, 'password');
  assert.equal(connection.state.ask?.prompt, "me@box's password:");
  assert.equal(troubleOf(connection.state), 'asking');

  // Longer than the handshake and the quiet check: nothing is sent, and nothing gives up.
  t.mock.timers.tick(120_000);
  assert.deepEqual(socket.sent.slice(1), []);
  assert.equal(socket.isClosed, false);

  const { answer } = connection.state.ask!;
  answer('secret');
  answer('again');
  assert.equal(connection.state.ask, null);
  assert.deepEqual(socket.sent.slice(1), ['{"type":"answer","id":1,"text":"secret"}']);
  assert.doesNotMatch(JSON.stringify(connection.state), /secret/);

  // The next question, such as a second factor, and then nothing: the timeout runs again.
  say({ type: 'ask', id: 2, kind: 'confirm', prompt: 'Trust the host key?' });
  connection.getState().ask!.answer(null);
  assert.equal(socket.sent.at(-1), '{"type":"answer","id":2,"text":null}');
  say({ type: 'denied', reason: 'sshLogin', detail: 'Permission denied.\u0007' });
  assert.deepEqual(
    [connection.state.status, connection.state.ask, connection.state.detail, troubleOf(connection.state)],
    ['refused', null, 'Permission denied.', 'sshLogin'],
  );
  connection.stop();
  assert.equal(connection.state.detail, null);
});

test('a question is gone with its connection, and an answer to it goes nowhere', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const sockets: FakeSocket[] = [];
  const transport = socketTransport('/live', () => 'token', () => {
    const socket = new FakeSocket();
    sockets.push(socket);
    return socket as unknown as WebSocket;
  });
  const connection = new Connection(transport, { hosts: ['carbon'], fingerprint: '', key: '', device: '' });
  const say = (message: object) => sockets.at(-1)!.onmessage({ data: JSON.stringify(message) });
  connection.start();
  sockets[0]!.open();
  say({ type: 'ask', id: 1, kind: 'text', prompt: 'Code' });
  const { answer } = connection.state.ask!;
  connection.stop();
  assert.equal(connection.state.ask, null);
  answer('123456');
  assert.equal(sockets[0]!.sent.length, 1);

  connection.start();
  sockets[1]!.open();
  say({ type: 'ask', id: 1, kind: 'text', prompt: 'Code' });
  sockets[1]!.onclose();
  assert.deepEqual([connection.state.ask, connection.state.status], [null, 'offline']);
  connection.stop();
});

test('a machine that is another one of the list says which, and is not asked again', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const socket = new FakeSocket();
  const transport = socketTransport('/live', () => 'token', () => socket as unknown as WebSocket);
  const connection = new Connection(transport, { hosts: ['carbon'], fingerprint: '', key: '', device: '' });
  connection.start();
  socket.open();
  socket.onmessage({ data: JSON.stringify({ type: 'denied', reason: 'moved', machine: 'atlas' }) });
  assert.deepEqual([connection.state.status, connection.state.moved, connection.state.next], ['refused', 'atlas', null]);
  connection.stop();
});
