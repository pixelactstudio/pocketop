import assert from 'node:assert/strict';
import { beforeEach, mock, test } from 'node:test';
import type { ReceiverSettings, RecordingValues, RuleSettings } from '@pocketop/protocol';
import { Connection, Outdated, pair } from '@pocketop/client/connection.ts';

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
  welcome(permissions: object = { kill: false, services: false, alerts: false }, level?: number) {
    this.say({ type: 'welcome', device: 'd1', permissions, hostName: 'box', level });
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
  assert.deepEqual(connection.state.permissions, {
    kill: true,
    services: false,
    alerts: true,
    logs: false,
    settings: false,
    invite: false,
  });
  assert.equal(connection.state.host, 'a:1');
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
  assert.deepEqual(connection.state.tried, [
    { host: 'a:1', reason: 'certificate' },
    { host: 'b:2', reason: 'network' },
  ]);
  assert.equal(connection.state.next, Date.now() + 1000);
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
  assert.deepEqual(connection.state.tried, [{ host: 'a:1', reason: 'unknown' }]);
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

  // Two pages with the same needs: the first one that goes leaves them to the other.
  const same = { networks: true };
  const first = connection.watch(same);
  const second = connection.watch(same);
  first();
  await settle();
  assert.deepEqual(watched().at(-1), 'networks');
  second();

  // Again after the connection was lost.
  connection.watch({ disks: true });
  await settle();
  machine.drop();
  mock.timers.tick(1000);
  machine.welcome();
  assert.deepEqual(watched().slice(-2), ['disks', 'disks']);
});

test('names the services only when every watcher of them does', async () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  const asked = async () => {
    await settle();
    return (machine.requests('watch').at(-1) as { services?: string[] }).services;
  };
  connection.watch({ cpu: true });
  connection.watch({ services: true, only: ['nginx.service', 'cron.service'] });
  assert.deepEqual(await asked(), ['cron.service', 'nginx.service']);
  // Only the names change.
  connection.watch({ services: true, only: ['ssh.service', 'cron.service'] });
  assert.deepEqual(await asked(), ['cron.service', 'nginx.service', 'ssh.service']);
  // Such as the page with the services.
  const page = connection.watch({ services: true });
  assert.equal(await asked(), undefined);
  page();
  assert.equal((await asked())!.length, 3);
  connection.watch({ services: true, only: Array.from({ length: 50 }, (_, index) => `${index}.service`) });
  assert.equal(await asked(), undefined, 'more than the agent takes');
});

test('never takes the named services for all of them', async () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  const service = (name: string) => ({
    name,
    description: '',
    state: 'running',
    pid: null,
    enabled: null,
    memory: null,
    restarts: null,
    since: null,
  });
  const names = (services: { name: string }[]) => services.map(({ name }) => name);
  const moment = () => connection.state.recent.at(-1)!;
  const say = async (time: number, ...services: string[]) => {
    machine.say(update({ time, services: services.map(service) }));
    await settle();
  };
  const named = connection.watch({ services: true, only: ['nginx.service'] });
  await settle();
  // Sent before the agent had the names.
  await say(1, 'cron.service');
  assert.deepEqual([moment().watched.services, names(moment().live.services)], [false, []]);
  machine.reply('watch', { type: 'done' });
  await say(2, 'nginx.service');
  assert.deepEqual([moment().watched.services, names(moment().live.services)], [true, ['nginx.service']]);
  assert.deepEqual(connection.state.live.services, [], 'no screen sees them');

  // A page opens: all of them, and nothing of before counts.
  named();
  connection.watch({ services: true });
  await settle();
  assert.deepEqual(connection.state.recent.map(({ watched }) => watched.services), [false, false]);
  machine.reply('watch', { type: 'done' });
  await say(3, 'cron.service', 'nginx.service');
  assert.deepEqual(names(connection.state.live.services), ['cron.service', 'nginx.service']);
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
  // What is missing is null, and no screen has to ask for `undefined`.
  const full = { ...settings, lasting: null, cooldown: null, notify: null, message: null };
  assert.deepEqual(await rules, [{ ...rule, settings: full }]);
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
  assert.equal(connection.state.permissions.alerts, false);
  assert.equal(connection.state.old, true);
  assert.ok(connection.state.tooOldFor.includes('rules'));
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

test('an agent of level 1 gets nothing from level 2', async () => {
  const connection = connect();
  connection.watch({ cpu: true, fans: true, busiest: true });
  connection.start();
  machine.welcome();
  assert.equal(connection.state.level, 1);
  assert.ok(connection.state.tooOldFor.includes('logs'));
  assert.ok(!connection.state.tooOldFor.includes('rules'));
  const [watched] = machine.requests('watch');
  assert.ok(!('fans' in watched!.needs!) && !('busiest' in watched!.needs!), 'not even as false');
  assert.equal((watched!.needs as { processes: boolean }).processes, true, 'the busiest are among them');
  machine.say(update({}));
  assert.equal(connection.state.recent[0]!.watched.busiest, true, 'a graph of them works all the same');

  const count = machine.sent.length;
  const range = { from: 0, to: 1 };
  for (const answer of [
    connection.logs({ limit: 5 }),
    connection.logActivity(range),
    connection.details(1, 2),
    connection.usageOver({ range, by: 'app', names: ['a'], points: 5 }),
    connection.runs(range, 'a', 5),
    connection.names(['1.1.1.1']),
    connection.recording(),
  ]) {
    await assert.rejects(answer, /too old/);
  }
  assert.deepEqual(await connection.history({ range, points: 5, metrics: ['cpu.watts'] }), []);
  assert.equal(machine.sent.length, count);
  connection.history({ range, points: 5, metrics: ['cpu.watts', 'gpu.watts'] }).catch(() => {});
  assert.deepEqual((machine.requests('history')[0] as unknown as { query: { metrics: string[] } }).query.metrics, ['gpu.watts']);
  const status = connection.status();
  const known = { version: '1', hostName: '', system: 'Debian', started: 1, cpu: 0, memory: 0, databaseBytes: 0, clients: 1, problems: [] };
  machine.reply('status', { type: 'status', value: known });
  const { addresses, kernel } = await status;
  assert.deepEqual([addresses, kernel], [[], null]);
});

test('only an agent of level 3 is asked about usage data, and what it says is named as its words', async () => {
  const connection = connect();
  const done: string[] = [];
  connection.acted = (type) => done.push(type);
  connection.start();
  machine.welcome({ kill: false, services: false, alerts: false }, 2);
  const count = machine.sent.length;
  await assert.rejects(connection.telemetry(), /too old/);
  await assert.rejects(connection.act({ type: 'setTelemetry', usage: false }), /too old/);
  assert.equal(machine.sent.length, count);

  connection.stop();
  connection.start();
  machine.welcome({ kill: false, services: false, alerts: false }, 3);
  assert.deepEqual(connection.state.tooOldFor, []);
  const asked = connection.telemetry();
  const value = { usage: true, crashes: false, chosen: false, inFile: [] };
  machine.reply('telemetry', { type: 'telemetry', value });
  assert.deepEqual(await asked, { ...value, asks: null, lastSent: null });

  const refused = connection.act({ type: 'setTelemetry', crashes: true });
  machine.reply('setTelemetry', { type: 'failed', value: 'nginx says no' });
  await assert.rejects(refused, { name: 'MachineSaid', message: 'nginx says no' });
  assert.deepEqual(done, []);
  const accepted = connection.act({ type: 'setTelemetry', usage: false });
  machine.reply('setTelemetry', { type: 'done' });
  await accepted;
  assert.deepEqual(done, ['setTelemetry']);
});

test('an agent of level 2 gets everything from level 2', async () => {
  const connection = connect();
  connection.watch({ fans: true, busiest: true });
  connection.start();
  machine.welcome({ kill: false, services: false, alerts: false, logs: true, settings: false, invite: false }, 2);
  assert.deepEqual(connection.state.tooOldFor, ['telemetry']);
  assert.equal(connection.state.permissions.logs, true);
  const needs = machine.requests('watch')[0]!.needs as { fans: boolean; busiest: boolean; processes: boolean };
  assert.deepEqual([needs.fans, needs.busiest, needs.processes], [true, true, false]);
  const program = { name: 'a', user: '', processes: 1, cpu: 1, memory: 1, readRate: 0, writeRate: 0 };
  machine.say(update({ fans: [{ label: 'Case', rpm: 640 }], busiest: { processes: 9, programs: [program] } }));
  assert.equal(connection.state.live.fans[0]!.rpm, 640);
  assert.equal(connection.state.live.busiest!.programs[0]!.downRate, null);

  const lines = connection.logs({ service: 'nginx', limit: 5 });
  const line = { time: 1, severity: 'info', source: 'nginx', message: 'hi' };
  machine.reply('logs', { type: 'logs', value: [line, { time: 'now' }] });
  assert.deepEqual(await lines, [line]);
  const names = connection.names(['1.1.1.1', '2.2.2.2', '1.1.1.1']);
  machine.reply('names', {
    type: 'names',
    value: [{ address: '1.1.1.1', name: 'one.example\u202e' }, { address: '2.2.2.2', name: null }],
  });
  assert.deepEqual([...(await names)], [['1.1.1.1', 'one.example']]);
  const details = connection.details(1, 2);
  machine.reply('processDetails', { type: 'processDetails', value: { command: 'x' } });
  await assert.rejects(details);

  const some = connection.names(['other', '', 'dead', '::1', '10.0.0.1']);
  const asked = machine.requests('names').at(-1) as unknown as { addresses: string[] };
  assert.deepEqual(asked.addresses, ['::1', '10.0.0.1'], 'only addresses');
  machine.reply('names', { type: 'names', value: [] });
  assert.equal((await some).size, 0);
  const count = machine.sent.length;
  assert.equal((await connection.names(['other'])).size, 0);
  assert.equal(machine.sent.length, count);
});

test('an old screen is told to load the recording again', async () => {
  const connection = connect();
  connection.start();
  machine.welcome({ kill: false, services: false, alerts: false, logs: false, settings: true, invite: false }, 2);
  const from = { keepRaw: '2d', gpus: true } as RecordingValues;
  const first = connection.setRecording(from, { ...from, gpus: false });
  const [sent] = machine.requests('setRecording') as unknown as { from: unknown; values: unknown }[];
  assert.deepEqual([sent!.from, sent!.values], [from, { ...from, gpus: false }]);
  const failed = (value: string) => machine.reply('setRecording', { type: 'failed', value });
  failed('the settings were changed meanwhile. Load them again');
  await assert.rejects(first, Outdated);
  const second = connection.setRecording(from, from);
  failed('history.raw is too short');
  await assert.rejects(second, (error) => !(error instanceof Outdated));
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

/** Every number in a request, however deep. */
const numbersIn = (value: unknown): number[] =>
  typeof value === 'number' ? [value] : typeof value === 'object' && value ? Object.values(value).flatMap(numbersIn) : [];

test('sends whole numbers only, in every kind of request', async () => {
  const connection = connect();
  connection.start();
  machine.welcome({ kill: true, services: true, alerts: true, logs: true, settings: true, invite: false }, 2);
  const range = { from: 1_798_020_000_198.25, to: 1_798_020_900_000.5 };
  const rule = { name: 'r', when: 'cpu.load > 1.5', severity: 'info', lasting: null, cooldown: null, except: [], notify: null, message: null } satisfies RuleSettings;
  const receiver = { type: 'email', host: 'h', port: 25.4, user: null, password: null, from: 'a', to: ['b'] } satisfies ReceiverSettings;
  const recorded = {} as RecordingValues;
  const requests: Record<string, () => Promise<unknown>> = {
    history: () => connection.history({ range, points: 96.5, metrics: ['cpu.load'] }),
    processesAt: () => connection.processesAt(range.from),
    usage: () => connection.usage(range),
    usageBy: () => connection.usageBy(range, 'service'),
    usageOver: () => connection.usageOver({ range, by: 'app', names: ['a'], points: 20.2 }),
    events: () => connection.events(range, 9.9),
    runs: () => connection.runs(range, 'a', 9.9),
    details: () => connection.details(12.5, 1_798_020_000.5),
    logs: () => connection.logs({ after: range.from, before: range.to, limit: 9.9 }),
    logActivity: () => connection.logActivity(range),
    names: () => connection.names(['10.0.0.1']),
    firing: () => connection.firing(),
    status: () => connection.status(),
    rules: () => connection.rules(),
    receivers: () => connection.receivers(),
    recording: () => connection.recording(),
    setRecording: () => connection.setRecording(recorded, recorded),
    kill: () => connection.act({ type: 'kill', pid: 12.5, started: 1_798_020_000.5 }),
    restartService: () => connection.act({ type: 'restartService', name: 'a' }),
    setRule: () => connection.act({ type: 'setRule', before: null, rule }),
    removeRule: () => connection.act({ type: 'removeRule', name: 'a' }),
    switchRule: () => connection.act({ type: 'switchRule', name: 'a', on: true }),
    setReceiver: () => connection.act({ type: 'setReceiver', name: 'a', replace: false, receiver }),
    removeReceiver: () => connection.act({ type: 'removeReceiver', name: 'a' }),
    testReceiver: () => connection.act({ type: 'testReceiver', name: 'a' }),
  };
  for (const [name, send] of Object.entries(requests)) {
    const before = machine.sent.length;
    send().catch(() => {});
    await settle();
    assert.equal(machine.sent.length, before + 1, name);
    assert.ok(numbersIn(machine.sent.at(-1)).every(Number.isSafeInteger), `${name}: ${JSON.stringify(machine.sent.at(-1))}`);
  }
  assert.deepEqual((machine.requests('history')[0] as unknown as { query: object }).query, {
    range: { from: 1_798_020_000_198, to: 1_798_020_900_001 },
    points: 97,
    metrics: ['cpu.load'],
  });
});

test('does not send a number that the machine cannot read', async () => {
  const connection = connect();
  connection.start();
  machine.welcome(undefined, 2);
  const before = machine.sent.length;
  for (const time of [NaN, Infinity, 1e300]) await assert.rejects(connection.processesAt(time), /does not know/);
  assert.equal(machine.sent.length, before);
  assert.equal(connection.state.status, 'online');
});

test('reads the clock of the machine from its updates', async () => {
  const connection = connect();
  connection.start();
  machine.welcome();
  mock.timers.setTime(1_000_000);
  const time = connection.time();
  await settle();
  assert.deepEqual(machine.requests('watch').length, 1, 'nobody else watches');
  machine.say(update({ time: 400_000 }));
  assert.equal(await time, 400_000);
  mock.timers.setTime(1_005_000);
  assert.equal(await connection.time(), 405_000);
  // Another connection can lead to a clock that was set meanwhile.
  machine.drop();
  mock.timers.tick(1000);
  machine.welcome();
  const silent = connection.time();
  await settle();
  mock.timers.tick(5000);
  assert.equal(await silent, Date.now(), 'without an update, that of this phone');
});

test('takes out of a log line what hides or turns text', async () => {
  const connection = connect();
  connection.start();
  machine.welcome({ kill: false, services: false, logs: true }, 2);
  const lines = connection.logs({ limit: 5 });
  machine.reply('logs', { type: 'logs', value: [{ time: 1, severity: 'info', source: 's', message: 'a\u202eb\n\u0000c' }] });
  assert.equal((await lines)[0]!.message, 'ab\nc');
});

test('counts what goes over the network, and how often it connected again', async () => {
  const connection = connect();
  connection.start();
  assert.deepEqual(connection.used, { received: 0, sent: 0, again: 0, since: 0 });
  machine.welcome();
  await settle();
  const { received, sent } = connection.used;
  assert.equal(sent, machine.sent.reduce((total, call) => total + JSON.stringify(call).length, 0));
  machine.say('x'.repeat(100));
  assert.equal(connection.used.received, received + 100);
  machine.drop();
  mock.timers.tick(1000);
  machine.welcome();
  assert.deepEqual([connection.used.again, connection.used.since], [1, Date.now()]);
  // Leaving the app and coming back is nothing that broke.
  connection.stop();
  connection.start();
  machine.welcome();
  assert.equal(connection.used.again, 1);
});
