import assert from 'node:assert/strict';
import { beforeEach, mock, test } from 'node:test';
import { Connection } from '@pocketop/client/connection.ts';
import type { Listener } from '@pocketop/client/transport.ts';

import { EMPTY_NOTIFICATIONS, follow, type Report } from './notifications.ts';
import { feed, isReading, missed, needsFor, NOTHING_MORE, pickOf, readAll, rests, rowReading, seenReading, type Keeper, type Miss, type Reading } from './reading.ts';
import { DEFAULTS } from './settings.ts';

type Asked = { type: string; needs?: Record<string, boolean>; services?: string[]; query?: { metrics?: string[]; names?: string[]; range: object; points: number } };

/** Machines that answer as `answers` says, by address. What is missing there gets no answer. */
let answers: Record<string, { level?: number; replies: Record<string, unknown>; update?: object }>;
let asked: Record<string, string[]>;
let queries: Record<string, Asked['query']>;
let watched: string[][];
let named: (string[] | undefined)[];
let closed: string[];
let heard: Report[];
let told: { machine: string; count: number }[];
let kept: Map<string, Reading>;

const transport = ({ host }: { host: string }, listener: Listener) => {
  const machine = answers[host];
  asked[host] = [];
  const say = (message: object) => queueMicrotask(() => listener.message(JSON.stringify(message)));
  const permissions = { kill: false, services: false, alerts: false };
  if (machine) say({ type: 'welcome', device: 'd', permissions, hostName: host, level: machine.level });
  return {
    send(text: string) {
      const { id, request } = JSON.parse(text) as { id: number; request: Asked };
      asked[host]!.push(request.type);
      if (request.query) queries[request.type] = request.query;
      if (request.needs) {
        watched.push(Object.keys(request.needs).filter((need) => request.needs![need]));
        named.push(request.services);
      }
      const value = machine!.replies[request.type];
      if (value !== undefined) say({ type: 'reply', id, reply: { type: request.type, value } });
      if (request.type === 'watch' && machine!.update) {
        say({ type: 'reply', id, reply: { type: 'done' } });
        if (!Object.values(request.needs ?? {}).includes(true)) return;
        // As an agent does: one right away, which counted the CPU over 200 ms, then one each second.
        const { cpu } = machine!.update as { cpu?: object };
        const early = cpu && { cpu: { ...cpu, usage: 99 } };
        say({ type: 'update', update: { time: 5, uptimeSecs: 1, ...machine!.update, ...early } });
        say({ type: 'update', update: { time: 1005, uptimeSecs: 2, ...machine!.update } });
      }
    },
    close: () => void closed.push(host),
  };
};

const keeper: Keeper = {
  knows: () => true,
  eventsFrom: () => 0,
  tell: (messages) => void told.push({ machine: messages[0]!.note.machine, count: messages.length }),
  hear(report) {
    heard.push(report);
    return [];
  },
  last: (machine) => kept.get(machine) ?? null,
  keep: (machine, reading) => void kept.set(machine, reading),
};
const reader = (host: string) => ({
  machine: host,
  connection: new Connection(transport, { hosts: [host], fingerprint: 'f', key: 'k', device: 'd' }),
  isOwn: true,
  wantsValues: true,
  wantsDay: true,
  wants: NOTHING_MORE,
});
/** Lets all answers arrive that do not wait for a timer. */
const settle = async () => {
  for (let turn = 0; turn < 5; turn++) await new Promise((resolve) => setImmediate(resolve));
};

const alert = { rule: 'a', subject: '/', severity: 'critical', message: 'x', since: 1 };
const network = { name: 'eth0', physical: true, downRate: 5, upRate: 1, downTotal: 0, upTotal: 0 };
const disk = { mount: '/', total: 10, used: 5, readRate: 3, writeRate: 1 };
const good = () => ({
  update: {
    cpu: { model: 'x', usage: 34, cores: [], load: null },
    memory: { total: 100, used: 61, swapTotal: 0, swapUsed: 0 },
    disks: [disk, { ...disk, mount: '/srv', used: 9 }],
    networks: [network, { ...network, name: 'docker0', physical: false }],
  },
  replies: {
    alerts: [alert],
    events: [],
    status: { version: '1', hostName: 'a', system: 'Debian 13', started: 1, cpu: 0, memory: 0, databaseBytes: 0, clients: 1, problems: [] },
    history: [
      { metric: 'disk.used_percent', label: '/', points: [{ time: 1, average: 50, peak: 50 }] },
      { metric: 'disk.used_percent', label: '/srv', points: [{ time: 1, average: 90.04, peak: 91 }] },
      { metric: 'cpu.used_percent', label: '', points: [{ time: 1, average: 20, peak: 92 }] },
      { metric: 'disk.read_rate', label: '/', points: [{ time: 1, average: 4, peak: 4 }] },
      { metric: 'disk.read_rate', label: '/srv', points: [{ time: 1, average: 5, peak: 5 }] },
      { metric: 'network.down_rate', label: 'docker0', points: [{ time: 1, average: 7, peak: 7 }] },
    ],
  } as Record<string, unknown>,
});

beforeEach(() => {
  mock.timers.reset();
  mock.timers.enable({ apis: ['setTimeout', 'Date'] });
  [answers, asked, queries, watched, named, closed, heard, told, kept] = [{}, {}, {}, [], [], [], [], [], new Map()];
});

test('reads the values, the day and the alerts of a machine', async () => {
  answers = { 'a:1': good() };
  const { machines } = await readAll([reader('a:1')], keeper);
  const { isReached, reading } = machines[0]!;
  assert.ok(isReached);
  assert.deepEqual(
    [reading!.cpu, reading!.memory, reading!.disk?.mount, reading!.network, reading!.system],
    [34, { used: 61, total: 100 }, '/srv', { down: 5, up: 1 }, 'Debian 13'],
  );
  assert.deepEqual([reading!.day.disk, reading!.day.down], [[[1, 90]], []]);
  assert.deepEqual([reading!.peak, reading!.disks, reading!.day.read], [92, { read: 6, written: 2 }, [[1, 9]]]);
  assert.deepEqual(heard.map(({ alerts }) => alerts.length), [1]);
  assert.deepEqual(closed, ['a:1']);
  assert.ok(isReading(JSON.parse(JSON.stringify(reading))), 'it can be saved');
  assert.ok(asked['a:1']!.lastIndexOf('alerts') > asked['a:1']!.indexOf('events'));
});

test('a machine that cannot be reached stays silent and keeps its old values', async () => {
  answers = { 'a:1': good() };
  await readAll([reader('a:1')], keeper);
  const before = kept.get('a:1');
  answers = { 'b:1': good() };
  heard = [];
  const result = readAll([reader('a:1'), reader('b:1')], keeper);
  await settle();
  mock.timers.tick(15_000);
  const { machines } = await result;
  assert.deepEqual(machines.map(({ isReached }) => isReached), [false, true]);
  assert.equal(machines[0]!.reading, before);
  assert.deepEqual(heard.map(({ machine }) => machine), ['b:1']);
});

test('ends after 25 seconds with what has arrived', async () => {
  const silent = good();
  silent.replies = { alerts: [alert] };
  answers = { 'a:1': silent, 'b:1': { replies: {} } };
  let result;
  readAll([reader('a:1'), reader('b:1')], keeper).then((value) => (result = value));
  await settle();
  mock.timers.tick(19_000);
  await settle();
  assert.equal(result, undefined);
  mock.timers.tick(6_000);
  await settle();
  const { machines } = result as unknown as Awaited<ReturnType<typeof readAll>>;
  assert.equal(machines[0]!.reading!.cpu, 34);
  assert.equal(machines[1]!.reading, null);
  assert.equal(machines[1]!.isReached, false);
  assert.deepEqual(closed.sort(), ['a:1', 'b:1']);
  const count = heard.length;
  mock.timers.tick(100_000);
  await settle();
  assert.equal(heard.length, count, 'and nothing happens afterwards');
});

test('ends on time without timers, as long as anything arrives', async () => {
  const never = good();
  never.replies = {};
  answers = { 'a:1': never };
  const one = reader('a:1');
  let isDone = false;
  readAll([one], keeper).then(() => (isDone = true));
  await settle();
  // The clock goes on, but Android holds the timers back.
  mock.timers.setTime(Date.now() + 25_000);
  const stop = one.connection.watch({ cpu: true });
  await settle();
  stop();
  assert.ok(isDone);
});

test('asks only for the alerts when no values are wanted', async () => {
  answers = { 'a:1': good() };
  const { machines } = await readAll([{ ...reader('a:1'), wantsValues: false }], keeper);
  assert.deepEqual(machines, [{ machine: 'a:1', isReached: true, reading: null }]);
  assert.equal(heard[0]!.alerts.length, 1);
  assert.deepEqual(asked['a:1']!.filter((type) => ['history', 'status', 'usageOver'].includes(type)), []);
  assert.deepEqual([kept.size, closed], [0, ['a:1']]);
});

test('leaves the connection of the open app alone', async () => {
  answers = { 'a:1': good() };
  const own = reader('a:1');
  own.connection.start();
  await settle();
  const { machines } = await readAll([{ ...own, isOwn: false }], keeper);
  assert.ok(machines[0]!.isReached);
  assert.deepEqual(closed, []);
  assert.equal(own.connection.state.status, 'online');
});

test('when saving fails, the other machines are read all the same', async () => {
  answers = { 'a:1': good(), 'b:1': good() };
  const full: Keeper = {
    ...keeper,
    keep(machine, reading) {
      if (machine === 'a:1') throw new Error('no space left');
      keeper.keep(machine, reading);
    },
  };
  const { machines } = await readAll([reader('a:1'), reader('b:1')], full);
  assert.deepEqual(machines.map(({ reading }) => reading?.cpu ?? null), [null, 34]);
});

test('tells what a machine said while another one does not answer', async () => {
  answers = { 'a:1': good() };
  const telling: Keeper = {
    ...keeper,
    hear: (report) => follow(EMPTY_NOTIFICATIONS, report, DEFAULTS.tell, Date.now()).tell,
  };
  let isDone = false;
  const all = readAll([reader('gone:1'), reader('a:1')], telling).then(() => (isDone = true));
  await settle();
  assert.deepEqual(told, [{ machine: 'a:1', count: 1 }]);
  assert.equal(isDone, false);
  mock.timers.tick(25_000);
  await all;
  assert.equal(told.length, 1);
});

test('keeps nothing of a machine that was removed meanwhile', async () => {
  answers = { 'a:1': good(), 'b:1': good() };
  await readAll([reader('a:1'), reader('b:1')], { ...keeper, knows: (machine) => machine !== 'a:1' });
  assert.deepEqual([heard.map(({ machine }) => machine), [...kept.keys()]], [['b:1'], ['b:1']]);
});

test('asks and hears in the time of the machine', async () => {
  mock.timers.setTime(10_000_000);
  // Its updates are from the first moments after 1970.
  answers = { 'a:1': good() };
  const from: number[] = [];
  await readAll([reader('a:1')], { ...keeper, eventsFrom: (_, now) => (from.push(now), now) });
  assert.ok(from[0]! <= 1005 && heard[0]!.time <= 1005, `${from[0]} ${heard[0]!.time}`);
});

const program = (name: string, memory: number, service: string | null = null) => ({
  ...{ name, user: 'root', service, container: null, processes: 1, cpu: 0, memory },
  ...{ readRate: 0, writeRate: 0, downRate: null, upRate: null },
});
const withPrograms = () => {
  const machine = good();
  const programs = [...[1, 2, 3, 4, 6].map((memory) => program(`p${memory}`, memory)), program('p5', 3), program('p5', 2, 'x')];
  const used = { lasting: 1, cpuMs: 0, readBytes: 0, writtenBytes: 0, downBytes: 0, upBytes: 0 };
  machine.replies.history = [
    { metric: 'memory.used_percent', label: '', points: [1, 2, 3].map((time) => ({ time, average: 60, peak: 60 })) },
  ];
  machine.replies.usageOver = [
    { name: 'p5', points: [{ ...used, time: 1, memory: 5 }, { ...used, time: 3, memory: 5.55 }] },
    { name: 'p6', points: [{ ...used, time: 2, memory: 6 }] },
  ];
  return { ...machine, level: 2, update: { ...machine.update, busiest: { processes: 7, programs } } };
};

test('reads the five programs with the most memory for a widget, at the times of the whole', async () => {
  answers = { 'a:1': withPrograms() };
  const { machines } = await readAll([{ ...reader('a:1'), wants: { ...NOTHING_MORE, layers: true } }], keeper);
  const { reading } = machines[0]!;
  assert.deepEqual(queries.usageOver!.names, ['p6', 'p5', 'p4', 'p3', 'p2']);
  const steps = ({ range, points }: NonNullable<Asked['query']>) => ({ range, points });
  assert.deepEqual(steps(queries.usageOver!), steps(queries.history!));
  assert.deepEqual(reading!.day.memory.map(([time]) => time), [1, 2, 3]);
  assert.deepEqual(reading!.programs, [{ name: 'p6', parts: [0, 6, 0] }, { name: 'p5', parts: [5, 0, 5.6] }]);
  assert.ok(isReading(JSON.parse(JSON.stringify(reading))));
});

const heat = (label: string, celsius: number) => ({ label, celsius, critical: null });
const card = { name: 'x', asleep: false, usage: 1, memoryUsed: 1, memoryTotal: 2, celsius: 50, watts: 60, programs: null };
const withMore = () => {
  const machine = withPrograms();
  const series = (metric: string, label: string, average: number, peak: number) => ({ metric, label, points: [{ time: 1, average, peak }] });
  machine.replies.history = [
    ...[series('temperature.celsius', 'cpu', 55, 78), series('temperature.celsius', 'nvme', 40, 45)],
    ...[series('cpu.watts', '', 30, 100), series('gpu.watts', 'x', 50, 277)],
  ];
  const service = { description: '', pid: null, enabled: null, memory: null, restarts: null };
  const container = { id: 'x', image: 'i', status: '', cpu: null, memory: null };
  return {
    ...machine,
    update: {
      ...machine.update,
      cpu: { ...machine.update.cpu, watts: 54 },
      temperatures: [heat('nvme', 41), heat('cpu', 61)],
      gpus: [card, { ...card, asleep: true, watts: null }],
      services: [
        { ...service, name: 'nginx.service', state: 'failed', since: 7 },
        { ...service, name: 'cron.service', state: 'changing', since: 8 },
      ],
      containers: [{ ...container, name: 'shop', running: false }],
    },
  };
};

test('reads the hottest sensor, the watts, and what was picked', async () => {
  answers = { 'a:1': withMore() };
  const picks = [pickOf('service', 'nginx.service'), pickOf('service', 'cron.service'), pickOf('service', 'old'), pickOf('container', 'shop'), pickOf('container', 'old')];
  const wants = { ...NOTHING_MORE, busiest: true, heat: true, heatDay: true, power: true, picks };
  const { machines } = await readAll([{ ...reader('a:1'), wants }], keeper);
  const reading = machines[0]!.reading!;
  assert.deepEqual([reading.heat, reading.day.heat], [{ now: 61, peak: 78 }, [[1, 55]]]);
  assert.deepEqual([reading.power, reading.day.power], [{ now: 114, peak: 377, tooOld: false }, [[1, 80]]]);
  assert.deepEqual(reading.picked!.map(({ state, since }) => [state, since]), [
    ['failed', 7],
    ['running', 8],
    ['gone', null],
    ['stopped', null],
    ['gone', null],
  ]);
  // Two rows of p5 are one, with the service of the larger one.
  assert.deepEqual(reading.busiest!.memory.slice(0, 3), [
    { name: 'p6', inside: null, cpu: 0, memory: 6 },
    { name: 'p5', inside: null, cpu: 0, memory: 5 },
    { name: 'p4', inside: null, cpu: 0, memory: 4 },
  ]);
  assert.deepEqual(reading.otherDisks, [{ mount: '/', used: 5, total: 10 }]);
  assert.ok(isReading(JSON.parse(JSON.stringify(reading))), 'it can be saved');
  assert.ok(['temperature.celsius', 'cpu.watts', 'gpu.watts'].every((metric) => queries.history!.metrics!.includes(metric)));
});

// The machine here sends all services, whatever is named, as an older agent does.
test('lets the long list of services come only once', async () => {
  answers = { 'a:1': withMore() };
  const wants = { ...NOTHING_MORE, picks: [pickOf('service', 'nginx.service'), pickOf('container', 'shop')] };
  const { machines } = await readAll([{ ...reader('a:1'), wants }], keeper);
  assert.deepEqual(machines[0]!.reading!.picked!.map(({ state }) => state), ['failed', 'stopped']);
  assert.equal(machines[0]!.reading!.cpu, 34, 'not from the first update');
  await settle();
  assert.deepEqual(watched.map((needs) => [needs.includes('services'), needs.includes('containers')]), [
    [true, true],
    [false, true],
    [false, false],
  ]);
  assert.deepEqual(named, [['nginx.service'], undefined, undefined]);
});

test('says that a named service is gone when the answer has none of them', async () => {
  const machine = withMore();
  answers = { 'a:1': { ...machine, update: { ...machine.update, services: [] } } };
  const picks = [pickOf('service', 'nginx.service')];
  const { machines } = await readAll([{ ...reader('a:1'), wants: { ...NOTHING_MORE, picks } }], keeper);
  assert.equal(machines[0]!.reading!.picked![0]!.state, 'gone');
});

test('asks for nothing of that without such a widget', async () => {
  answers = { 'a:1': withMore() };
  const { machines } = await readAll([reader('a:1')], keeper);
  const { heat, power, busiest, picked } = machines[0]!.reading!;
  assert.deepEqual([heat, power, busiest, picked], [undefined, undefined, undefined, undefined]);
  assert.ok(!queries.history!.metrics!.some((metric) => /celsius|watts/.test(metric)));
});

test('says when a machine has no such value, is too old for it, or shows no containers', async () => {
  answers = { 'a:1': good() };
  const picks = [pickOf('container', 'shop'), pickOf('service', 'nginx.service')];
  const { machines } = await readAll([{ ...reader('a:1'), wants: { ...NOTHING_MORE, heat: true, power: true, picks } }], keeper);
  const { heat, power, picked } = machines[0]!.reading!;
  assert.deepEqual([heat, power], [{ now: null, peak: null }, { now: null, peak: null, tooOld: true }]);
  assert.deepEqual(picked!.map(({ state }) => state), ['unknown', 'unknown']);
  answers['a:1'] = withMore();
  const problems = ['Cannot read all containers (/run/docker.sock: denied), so'];
  answers['a:1'].replies.status = { ...(answers['a:1'].replies.status as object), problems };
  const again = await readAll([{ ...reader('a:1'), wants: { ...NOTHING_MORE, picks: [pickOf('container', 'old')] } }], keeper);
  assert.equal(again.machines[0]!.reading!.picked![0]!.state, 'unknown', 'another engine cannot be asked');
});

test('a new widget gets its curve at once, and not after an hour', async () => {
  mock.timers.setTime(6_000_000);
  answers = { 'a:1': withMore() };
  await readAll([reader('a:1')], keeper);
  const wants = { ...NOTHING_MORE, heat: true, heatDay: true };
  const read = async () => {
    const { machines } = await readAll([{ ...reader('a:1'), wants }], keeper);
    return [asked['a:1']!.includes('history'), machines[0]!.reading!.day.heat!.length];
  };
  assert.deepEqual(await read(), [true, 1]);
  assert.deepEqual(await read(), [false, 2], 'then the value of now stands at its end');
  answers = { 'a:1': good() };
  kept.clear();
  await read();
  assert.deepEqual(await read(), [false, 0], 'without a sensor it does not ask again each time');
});

test('the open app keeps nothing when it does not know all that the widgets show', async () => {
  answers = { 'a:1': withMore() };
  const { connection } = reader('a:1');
  connection.start();
  await settle();
  const stop = connection.watch(needsFor({ ...NOTHING_MORE, heat: true }));
  await settle();
  assert.equal(seenReading(connection.state, null, 1000, { ...NOTHING_MORE, heat: true })?.heat?.now, 61);
  assert.equal(seenReading(connection.state, null, 1000, { ...NOTHING_MORE, busiest: true }), null);
  stop();
  connection.stop();
});

test('the open app reads for the widgets from time to time, and not on a page with processes', async () => {
  answers = { 'a:1': good() };
  const { connection } = reader('a:1');
  const end = feed(connection, needsFor(NOTHING_MORE));
  connection.start();
  await settle();
  const last = () => watched.at(-1)!.length;
  assert.deepEqual([watched.length, last()], [2, 0], 'on, and off again');
  assert.equal(seenReading(connection.state, null, 1000)?.cpu, 34);
  mock.timers.tick(39_000);
  await settle();
  assert.equal(watched.length, 2);
  // The clock of the machine goes on.
  Object.assign(answers['a:1']!.update!, { time: 41_005 });
  mock.timers.tick(1_000);
  await settle();
  assert.ok(watched.length > 2, 'the next turn');
  end();
  await settle();
  assert.equal(last(), 0);

  const stop = connection.watch({ processes: true });
  await settle();
  const count = watched.length;
  const endOther = feed(connection, needsFor(NOTHING_MORE));
  mock.timers.tick(80_000);
  await settle();
  assert.equal(watched.length, count);
  endOther();
  stop();
  connection.stop();
});

test('asks for the programs only for such a widget, and only an agent that knows them', async () => {
  answers = { 'a:1': withPrograms(), 'b:1': { ...withPrograms(), level: 1 } };
  const { machines } = await readAll([reader('a:1'), { ...reader('b:1'), wants: { ...NOTHING_MORE, layers: true } }], keeper);
  assert.deepEqual(machines.map(({ reading }) => [reading!.programs, reading!.day.memory.length]), [[null, 3], [null, 3]]);
  assert.ok(!Object.values(asked).flat().includes('usageOver'));
});

test('without the programs in time, there is the whole alone', async () => {
  const slow = withPrograms();
  delete slow.replies.usageOver;
  answers = { 'a:1': slow };
  const result = readAll([{ ...reader('a:1'), wants: { ...NOTHING_MORE, layers: true } }], keeper);
  await settle();
  mock.timers.tick(25_000);
  const { machines } = await result;
  assert.deepEqual([machines[0]!.reading!.programs, machines[0]!.reading!.day.memory.length], [null, 3]);
});

test('asks for the whole day only once an hour, and adds its own values until then', async () => {
  const minute = 60_000;
  mock.timers.setTime(100 * minute);
  answers = { 'a:1': good() };
  const read = async (parts = {}) => {
    const { machines } = await readAll([{ ...reader('a:1'), ...parts }], keeper);
    return { asks: asked['a:1']!.includes('history'), reading: machines[0]!.reading! };
  };
  assert.ok((await read()).asks, 'the first time');
  kept.set('a:1', { ...kept.get('a:1')!, day: { ...kept.get('a:1')!.day, cpu: [[1, 20]] } });
  mock.timers.setTime(130 * minute);
  const { asks, reading } = await read();
  assert.deepEqual([asks, reading.cpu, reading.dayRead], [false, 34, 100 * minute]);
  assert.deepEqual(reading.day.cpu, [[1, 20], [1005, 34]]);
  mock.timers.setTime(160 * minute);
  assert.ok((await read()).asks, 'an hour later');
  mock.timers.setTime(10 * minute);
  assert.ok((await read()).asks, 'the clock was set back');
  kept.clear();
  assert.equal((await read({ wantsDay: false })).asks, false, 'without a widget');
});

test('a machine that is away rests longer and longer, but not in another network', () => {
  const minute = 60_000;
  let miss: Miss | undefined;
  const attempts: number[] = [];
  for (let time = 0; time <= 240 * minute; time += 15 * minute) {
    if (rests(miss, null, 'home', time)) continue;
    miss = missed(miss, 'home', time);
    attempts.push(time / minute);
  }
  assert.deepEqual(attempts, [0, 15, 30, 60, 120, 180, 240]);
  const now = 245 * minute;
  assert.ok(rests(miss, null, 'home', now));
  assert.ok(!rests(miss, null, 'mobile', now), 'another network');
  assert.ok(!rests(miss, 242 * minute, 'home', now), 'the open app has seen it');
  assert.ok(!rests(miss, null, 'home', 10 * minute), 'the clock was set back');
  assert.equal(missed(miss, 'mobile', now).count, 1);
});

test('the open app leaves its newest values to the widgets', async () => {
  mock.timers.setTime(1000);
  answers = { 'a:1': good() };
  const { connection } = reader('a:1');
  connection.start();
  await settle();
  // A page that only shows the CPU does not have all that the widgets need.
  const stop = connection.watch({ cpu: true });
  await settle();
  assert.equal(seenReading(connection.state, null, 1000), null);
  stop();
  await readAll([{ ...reader('a:1'), connection, isOwn: false }], keeper);
  const before = { ...kept.get('a:1')!, time: 0, cpu: 1, peak: 20, programs: null };
  before.day = { ...before.day, cpu: [[-9e7, 3], [500, 4]], memory: [[500, 60]] };
  const seen = seenReading(connection.state, before, 1000)!;
  assert.deepEqual([seen.cpu, seen.peak, seen.time, seen.system], [34, 34, 1000, 'Debian 13']);
  assert.deepEqual([seen.day.cpu, seen.day.memory, seen.day.up], [[[500, 4], [1005, 34]], [[500, 60], [1005, 61]], []]);
  assert.equal(seenReading(connection.state, seen, 1000), null, 'nothing is newer');
  assert.equal(seenReading(connection.state, { ...before, time: 9000 }, 1000)!.time, 1000, 'the clock was set back');
  const programs = [{ name: 'x', parts: [60] }];
  assert.deepEqual(seenReading(connection.state, { ...before, programs }, 1000)!.day.memory, [[500, 60]], 'as many points as parts');
  connection.stop();
  assert.equal(seenReading(connection.state, before, 1000)!.time, 1000, 'also when it was closed first');
});

test('keeps the day of a row without the live values', () => {
  const status = { system: 'Debian 13', kernel: '6.12' } as Parameters<typeof rowReading>[1];
  const series = [{ metric: 'cpu.used_percent' as const, label: '', points: [{ time: 1, average: 2.54, peak: 9 }] }];
  const first = rowReading(null, status, series, 10);
  assert.deepEqual(first.day.cpu, [[1, 2.5]]);
  assert.ok(isReading(first));
  const later = rowReading({ ...first, cpu: 7 }, status, [], 20);
  assert.deepEqual([later.time, later.cpu, later.system, later.day.cpu], [10, 7, 'Debian 13', []]);
});
