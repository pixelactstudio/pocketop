import assert from 'node:assert/strict';
import { beforeEach, mock, test } from 'node:test';

import { Connection, pair } from './connection.ts';
import { createTransport, type NativeLink } from './transport.ts';

/** Stands in for the native module, and for the machine behind it. */
class Machine implements NativeLink {
  opened: { id: number; host: string; device: string | null; code: string | null }[] = [];
  closed: number[] = [];
  handled = (_id: number) => void this.done++;
  done = 0;
  sent: { id: number; request: { type: string; needs?: object; by?: string; app?: string | null } }[] = [];
  #listeners: Record<string, (event: never) => void> = {};

  open(id: number, host: string, _port: number, _f: string, _k: string, device: string | null, code: string | null) {
    this.opened.push({ id, host, device, code });
  }
  send(_id: number, text: string) {
    this.sent.push(JSON.parse(text));
    return true;
  }
  close(id: number) {
    this.closed.push(id);
  }
  addListener(name: string, listener: (event: never) => void) {
    this.#listeners[name] = listener;
  }

  get current() {
    return this.opened.at(-1)!;
  }
  say(message: unknown, id = this.current.id) {
    const text = typeof message === 'string' ? message : JSON.stringify(message);
    this.#listeners.onMessage!({ id, text } as never);
  }
  drop(reason = 'network', id = this.current.id) {
    this.#listeners.onClosed!({ id, reason } as never);
  }
  welcome(permissions: object = { kill: false, services: false, alerts: false }) {
    this.say({ type: 'welcome', device: 'd1', permissions, hostName: 'box' });
  }
  /** Answers the last request of a type. */
  reply(type: string, reply: unknown) {
    const call = this.sent.findLast(({ request }) => request.type === type)!;
    this.say({ type: 'reply', id: call.id, reply });
  }
  requests(type: string) {
    return this.sent.filter(({ request }) => request.type === type).map(({ request }) => request);
  }
}

const settle = () => new Promise((resolve) => setImmediate(resolve));
const update = (parts: object) => ({ type: 'update', update: { time: 1, uptimeSecs: 1, ...parts } });

let machine: Machine;
const connect = (hosts = ['a:1']) =>
  new Connection(createTransport(machine), { hosts, fingerprint: 'f', key: 'k', device: 'd1' });

beforeEach(() => {
  mock.timers.reset();
  mock.timers.enable({ apis: ['setTimeout', 'Date'] });
  machine = new Machine();
});

test('connects, and asks for the alerts', async () => {
  const connection = connect();
  connection.start();
  connection.start();
  assert.equal(machine.opened.length, 1);
  assert.equal(machine.current.device, 'd1');
  assert.equal(connection.state.status, 'connecting');
  machine.welcome({ kill: true, services: false, alerts: true, later: 1 });
  assert.equal(connection.state.status, 'online');
  assert.deepEqual(connection.state.permissions, { kill: true, services: false, alerts: true });
  assert.equal(connection.state.old, false);
  const alert = { rule: 'cpu', subject: '', severity: 'warning', message: 'hot', since: 1 };
  machine.reply('alerts', { type: 'alerts', value: [alert, { rule: 7 }] });
  await settle();
  assert.deepEqual(connection.state.alerts, [alert]);
  machine.say({ type: 'alerts', alerts: [] });
  assert.deepEqual(connection.state.alerts, []);
});

test('tries all addresses, then pauses longer and longer', () => {
  const connection = connect(['a:1', 'b:2']);
  connection.start();
  machine.drop('certificate');
  machine.drop('network');
  assert.deepEqual(machine.opened.map(({ host }) => host), ['a', 'b']);
  assert.equal(connection.state.status, 'offline');
  assert.match(connection.state.problem!, /certificate/, 'the reason that says more');
  mock.timers.tick(999);
  assert.equal(machine.opened.length, 2);
  mock.timers.tick(1);
  assert.equal(machine.opened.length, 3);
  machine.drop();
  machine.drop();
  mock.timers.tick(1999);
  assert.equal(machine.opened.length, 4);
  mock.timers.tick(1);
  assert.equal(machine.opened.length, 5);
});

test('stays at the address that worked', () => {
  const connection = connect(['a:1', 'b:2']);
  connection.start();
  machine.drop();
  machine.welcome();
  machine.drop();
  assert.equal(connection.state.status, 'connecting');
  mock.timers.tick(1000);
  assert.equal(machine.current.host, 'b');
});

test('a silent machine is given up', () => {
  const connection = connect();
  connection.start();
  mock.timers.tick(15_000);
  assert.deepEqual(machine.closed, [1]);
  assert.equal(connection.state.status, 'offline');
});

test('a revoked device does not try again by itself', () => {
  const connection = connect(['a:1', 'b:2']);
  connection.start();
  machine.say({ type: 'denied', reason: 'unknown' });
  assert.equal(connection.state.status, 'refused');
  assert.match(connection.state.problem!, /pair again/);
  mock.timers.tick(600_000);
  assert.equal(machine.opened.length, 1);
});

test('a machine that breaks the rules is left alone', () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  assert.equal(machine.done, 1, 'the module waits for this before it passes on more');
  machine.drop('protocol');
  assert.equal(connection.state.status, 'refused');
  mock.timers.tick(600_000);
  assert.equal(machine.opened.length, 1);
});

test('waits when there were too many attempts', () => {
  const connection = connect();
  connection.start();
  machine.say({ type: 'denied', reason: 'limit' });
  mock.timers.tick(60_000);
  assert.equal(machine.opened.length, 1);
  mock.timers.tick(5_000);
  assert.equal(machine.opened.length, 2);
});

test('nothing is taken as a welcome except a proper one', () => {
  for (const message of ['', '[]', 'null', { type: 'update' }, { type: 'welcome', device: '' }]) {
    const connection = connect();
    connection.start();
    machine.say(message);
    assert.equal(connection.state.status, 'offline');
    connection.stop();
  }
  const connection = connect();
  connection.start();
  machine.say({ type: 'denied', reason: 'constructor' });
  assert.equal(typeof connection.state.problem, 'string');
  connection.start();
  const permissions = { kill: false, services: false };
  machine.say({ type: 'welcome', device: 'x; reboot', permissions, hostName: 'box' });
  assert.equal(connection.state.status, 'offline', 'the ID ends up in a command to copy');
});

test('stop closes everything and is final', async () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  const usage = connection.usage({ from: 0, to: 1 });
  connection.stop();
  await assert.rejects(usage, /lost/);
  assert.deepEqual(machine.closed, [1]);
  machine.drop('network', 1);
  mock.timers.tick(600_000);
  assert.equal(machine.opened.length, 1);
  assert.equal(connection.state.status, 'off');
  await assert.rejects(connection.usage({ from: 0, to: 1 }), /Not connected/);
});

test('watches what the visible screens need together', async () => {
  const connection = connect();
  const home = connection.watch({ cpu: true, memory: true });
  connection.start();
  machine.welcome();
  const watched = () => machine.requests('watch').map(({ needs }) =>
    Object.entries(needs!).filter(([, on]) => on).map(([name]) => name).join(),
  );
  assert.deepEqual(watched(), ['cpu,memory']);

  // One screen replaces another.
  const list = connection.watch({ cpu: true, processes: true });
  home();
  await settle();
  assert.deepEqual(watched(), ['cpu,memory', 'cpu,processes']);
  list();
  await settle();
  assert.deepEqual(watched().at(-1), '');

  // Again after the connection was lost.
  connection.watch({ disks: true });
  await settle();
  machine.drop();
  mock.timers.tick(1000);
  machine.welcome();
  assert.deepEqual(watched().slice(-2), ['disks', 'disks']);
});

test('a list of processes starts empty', async () => {
  const process = {
    pid: 1,
    name: 'a',
    command: '',
    user: '',
    cpu: 0,
    memory: 0,
    readRate: 0,
    writeRate: 0,
    started: 1,
  };
  const connection = connect();
  connection.start();
  machine.welcome();
  const stop = connection.watch({ processes: true });
  await settle();
  machine.say(update({ processes: { changed: [process], gone: [] } }));
  assert.equal(connection.state.live.processes.length, 1);
  stop();
  await settle();
  assert.equal(connection.state.live.processes.length, 1);
  connection.watch({ processes: true });
  await settle();
  assert.equal(connection.state.live.processes.length, 0);
});

test('the small graphs cover two minutes', () => {
  const connection = connect();
  connection.watch({ memory: true });
  connection.start();
  machine.welcome();
  const memory = { total: 4, used: 1, swapTotal: 0, swapUsed: 0 };
  for (const time of [1000, 2000, 2000, 122_000]) machine.say(update({ time, memory }));
  assert.deepEqual(
    connection.state.trend.map((point) => [point.time, point.memory, point.cpu]),
    [[122_000, 25, null]],
  );
});

test('answers find their question', async () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  const [first, second] = [connection.status(), connection.usage({ from: 0, to: 1 })];
  machine.reply('usage', { type: 'usage', value: 'none' });
  assert.deepEqual(await second, []);
  machine.reply('status', { type: 'status', value: {} });
  await assert.rejects(first);

  connection.usage({ from: 0, to: 1 }, 'firefox').catch(() => {});
  assert.deepEqual(
    machine.requests('usage').map(({ by, app }) => [by, app]),
    [
      ['app', null],
      ['remote', 'firefox'],
    ],
  );

  const kill = connection.act({ type: 'kill', pid: 1, started: 2 });
  machine.reply('kill', { type: 'denied' });
  await assert.rejects(kill, /not permit/);
  const restart = connection.act({ type: 'restartService', name: 'nginx' });
  machine.reply('restartService', { type: 'failed', value: 'no such service' });
  await assert.rejects(restart, /no such service/);
  const late = connection.act({ type: 'restartService', name: 'nginx' });
  mock.timers.tick(20_000);
  await assert.rejects(late, /too long/);
});

test('rules and receivers', async () => {
  const connection = connect();
  connection.start();
  machine.welcome({ kill: false, services: false, alerts: true });
  const settings = { name: 'a', when: 'cpu.load > 1', severity: 'warning', except: [] };
  const rule = { settings, source: 'own', on: true, goesTo: [] };
  const rules = connection.rules();
  // The second one has the form of an older agent.
  const old = { name: 'a', when: 'cpu.load > 1', severity: 'info', preset: true, notify: [] };
  machine.reply('alertRules', { type: 'alertRules', value: [rule, old] });
  assert.deepEqual(await rules, [rule]);
  const receivers = connection.receivers();
  machine.reply('receivers', { type: 'receivers', value: [{ name: 'phone', kind: 'later', inFile: false }, {}] });
  assert.deepEqual((await receivers).map(({ kind }) => kind), ['later']);

  const off = connection.act({ type: 'switchRule', name: 'a', on: false });
  machine.reply('switchRule', { type: 'failed', value: 'there is no rule `a`' });
  await assert.rejects(off, /no rule/);
  const remove = connection.act({ type: 'removeRule', name: 'a' });
  machine.reply('removeRule', { type: 'done' });
  await remove;
  assert.equal(connection.state.edits, 2, 'the lists are asked for again');

  // A receiver has 30 seconds to answer.
  const sent = connection.act({ type: 'testReceiver', name: 'phone' });
  mock.timers.tick(31_000);
  machine.reply('testReceiver', { type: 'done' });
  await sent;

  const count = machine.sent.length;
  const url = 'ä'.repeat(33_000);
  const large = connection.act({ type: 'setReceiver', name: 'a', replace: false, receiver: { type: 'slack', url } });
  await assert.rejects(large, /too much/);
  assert.equal(machine.sent.length, count, 'the agent would hang up');
});

test('an older agent never gets a request that it does not know', async () => {
  const connection = connect();
  connection.start();
  machine.welcome({ kill: true, services: false });
  assert.equal(connection.state.status, 'online');
  assert.deepEqual(connection.state.permissions, { kill: true, services: false, alerts: false });
  assert.equal(connection.state.old, true);
  const count = machine.sent.length;
  await assert.rejects(connection.rules(), /too old/);
  await assert.rejects(connection.receivers(), /too old/);
  await assert.rejects(connection.act({ type: 'removeRule', name: 'a' }), /too old/);
  assert.equal(machine.sent.length, count);
  const kill = connection.act({ type: 'kill', pid: 1, started: 2 });
  machine.reply('kill', { type: 'done' });
  await kill;

  machine.drop();
  mock.timers.tick(1000);
  machine.welcome();
  assert.equal(connection.state.old, false, 'it was updated');
});

test('pairing uses the code once', async () => {
  const link = { hosts: ['a:1', 'b:2'], fingerprint: 'f', code: 'secret', name: 'box' };
  const paired = pair(createTransport(machine), link, 'k');
  machine.drop();
  assert.deepEqual(machine.current, { id: 2, host: 'b', device: null, code: 'secret' });
  machine.welcome();
  assert.equal((await paired).device, 'd1');
  assert.deepEqual(machine.closed, [2]);

  const refused = pair(createTransport(machine), link, 'k');
  machine.say({ type: 'denied', reason: 'code' });
  await assert.rejects(refused, /five minutes/);
  assert.equal(machine.opened.length, 3, 'the same machine would say no again');

  const nowhere = pair(createTransport(machine), link, 'k');
  machine.drop('certificate');
  machine.drop('network');
  await assert.rejects(nowhere, /certificate/);
});

test('an address that the native module rejects counts as unreachable', () => {
  machine.open = () => {
    throw new Error('unexpected host');
  };
  const connection = connect();
  connection.start();
  mock.timers.tick(0);
  assert.equal(connection.state.status, 'offline');
});
