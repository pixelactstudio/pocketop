import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Recording, RecordingValues } from '@pocketop/protocol';

import { changed, choicesOf, clockOf, configFile, configLines, containerProblem, deleteQuestion, deletes, eveningFirst, isInFile, isQuiet, minutesAhead, quietHoursOf, recordedName, recordingProblem, shortened, sizeBytes, yearsOf } from './recording.ts';

const values: RecordingValues = {
  history: true, temperatures: true, gpus: true, processes: true, traffic: true, services: true, ports: true, containers: false,
  everySystem: '10s', everyProcesses: '30s',
  keepRaw: '2d', keepMinute: '14d', keepQuarterHour: '1y', keepEvents: '90d', keepAlerts: '1y',
  maxSize: '500MB', quietHours: null,
};

test('asks before history is deleted', () => {
  assert.deepEqual(shortened(values, { ...values, keepRaw: '48h', keepMinute: '30d', everySystem: '1s' }), []);
  assert.deepEqual(shortened(values, { ...values, keepRaw: '1d', keepQuarterHour: '364d', maxSize: '0.4GB' }), [
    'keepRaw',
    'keepQuarterHour',
    'maxSize',
  ]);
  assert.equal(sizeBytes('2GB'), 2 * 1024 ** 3);
  assert.equal(sizeBytes('2 gigs'), null);
});

test('knows what comes from where', () => {
  const recording = { values: { ...values, gpus: false }, before: values, inFile: ['keep_raw', 'maxSize'] };
  assert.ok(isInFile(recording, 'keepRaw') && isInFile(recording, 'maxSize') && !isInFile(recording, 'keepMinute'));
  assert.deepEqual(changed(recording), ['gpus']);
});

test('says what is wrong', () => {
  const problem = (parts: Partial<RecordingValues>) => recordingProblem({ ...values, ...parts });
  assert.equal(problem({ quietHours: '22:00-07:00' }), null);
  assert.match(problem({ keepRaw: 'soon' })!, /no time/);
  assert.match(problem({ maxSize: '5' })!, /no size/);
  assert.match(problem({ keepMinute: '1d' })!, /at least as long/);
  assert.match(problem({ quietHours: '25:00-07:00' })!, /22:00-07:00/);
  // What the agent would refuse.
  assert.match(problem({ everySystem: '100ms' })!, /from 1 s to 10 min/);
  assert.match(problem({ maxSize: '1MB' })!, /at least 10 mb/);
  assert.match(problem({ keepQuarterHour: '101y' })!, /100 years/);
});

test('names what is recorded', () => {
  assert.equal(recordedName(values), 'Everything but containers');
  assert.equal(recordedName({ ...values, containers: true }), 'Everything');
  assert.equal(recordedName({ ...values, ports: false }), 'Everything but containers and ports');
  assert.equal(recordedName({ ...values, ports: false, gpus: false }), '4 of 7 things');
  assert.match(containerProblem(['x', 'Cannot read all containers (no), so …'])!, /containers/);
  assert.equal(containerProblem(['x']), null);
});

test('asks only when something would be deleted', () => {
  const day = 86_400_000;
  const there = { oldest: 100 * day - 10 * day, databaseBytes: 300 * 1024 ** 2 };
  assert.ok(deletes('keepMinute', values, '7d', there, 100 * day));
  assert.ok(!deletes('keepMinute', values, '30d', there, 100 * day));
  assert.ok(!deletes('keepMinute', values, '7d', { ...there, oldest: null }, 100 * day), 'nothing was recorded');
  assert.ok(deletes('maxSize', values, '200MB', there, 100 * day));
  assert.ok(!deletes('maxSize', { ...values, maxSize: '1GB' }, '500MB', there, 100 * day));
});

test('asks at every shorter time or size while it does not know what is there', () => {
  const now = 100 * 86_400_000;
  const shorter = { keepRaw: '1d', keepMinute: '7d', keepQuarterHour: '90d', keepEvents: '30d', keepAlerts: '90d', maxSize: '200MB' };
  const longer = { keepRaw: '7d', keepMinute: '30d', keepQuarterHour: '2y', keepEvents: '1y', keepAlerts: '2y', maxSize: '1GB' };
  // Not loaded yet or failed, and an agent that could not look into its history.
  for (const there of [null, { oldest: null, databaseBytes: 0 }]) {
    for (const [field, next] of Object.entries(shorter) as [keyof typeof shorter, string][]) {
      assert.ok(deletes(field, values, next, there, now), field);
      assert.ok(!deletes(field, values, longer[field], there, now), field);
      assert.ok(!deletes(field, values, values[field], there, now), field);
    }
  }
  assert.ok(deletes('keepRaw', { ...values, keepRaw: 'long' }, '2d', null, now), 'what it was is not known either');
});

test('always asks before events and alerts are deleted, because nobody says how old they are', () => {
  const there = { oldest: null, databaseBytes: 1 };
  assert.ok(deletes('keepEvents', { ...values, keepEvents: '2y' }, '1y', there, 0));
  assert.ok(deletes('keepAlerts', values, '30d', there, 0));
  assert.ok(!deletes('keepAlerts', values, '2y', there, 0));
});

test('quiet hours', () => {
  assert.deepEqual(quietHoursOf('22:00 - 7:00'), { from: '22:00', until: '07:00' });
  assert.equal(quietHoursOf(null), null);
  assert.equal(quietHoursOf('at night'), null);
  assert.deepEqual(eveningFirst(['23:00', '00:00', '20:00', '22:30', '00:00']), ['20:00', '22:30', '23:00', '00:00']);
  assert.equal(clockOf(' 7:30 '), '07:30');
  assert.equal(clockOf('24:00'), null);
  const at = (hour: number) => new Date(2026, 11, 23, hour, 0).getTime();
  assert.deepEqual([21, 22, 3, 7].map((hour) => isQuiet('22:00-07:00', at(hour), 0)), [false, true, true, false]);
  assert.equal(isQuiet('12:00-13:00', at(12), 0), true);
  assert.equal(isQuiet(null, at(12), 0), false);
  // At noon here, it is 23:30 there.
  assert.equal(isQuiet('22:00-07:00', at(12), 11 * 60 + 30), true);
  assert.equal(isQuiet('22:00-07:00', at(23), -5 * 60), false);
});

test('the clock on the wall of a machine', () => {
  const now = new Date(2026, 11, 23, 12).getTime();
  const here = -new Date(now).getTimezoneOffset();
  assert.equal(minutesAhead(here, now), 0);
  assert.equal(minutesAhead(here - 330, now), -330);
  for (const unknown of [null, undefined, 1e9]) assert.equal(minutesAhead(unknown, now), null);
});

test('a year is recorded when the oldest value is as old as an agent keeps it', () => {
  const now = new Date(2026, 11, 28, 12).getTime();
  const days = (count: number) => yearsOf(now - count * 86_400_000, now);
  assert.deepEqual([yearsOf(null, now), days(363), days(364.5), days(730)], [0, 0, 1, 2]);
});

test('the choices have each amount once, the smallest first', () => {
  const values = { keepRaw: '48h' } as RecordingValues;
  assert.deepEqual(choicesOf('keepRaw', { values, before: { keepRaw: '3d' } as RecordingValues }), ['1d', '2d', '3d', '7d', '14d']);
});

test('the question before deleting says what is lost', () => {
  const now = new Date(2026, 4, 20).getTime();
  const question = deleteQuestion('keepMinute', '7d', { everySystem: '10s' } as RecordingValues, null, 'atlas', now);
  assert.match(question.title, /7 days/);
  assert.match(question.text, /atlas.*deleted for good/);
});

test('writes the lines of the config file that make exactly these changes', () => {
  const recording: Recording = { values, before: values, inFile: [] };
  const lines = (wanted: Partial<RecordingValues>, from = recording) => configLines(from, { ...from.values, ...wanted });
  assert.deepEqual(lines({}), { text: '', held: [] });
  // Other words for the same are no change.
  assert.deepEqual(lines({ keepRaw: '48h', maxSize: '0.48828125GB' }), { text: '', held: [] });
  assert.equal(
    lines({ containers: true, history: false, everySystem: '5s', keepEvents: '1y', maxSize: '2GB' }).text,
    '[sampling]\nsystem = "5s"\n\n[collectors]\ncontainers = true\n\n[history]\nenabled = false\nevents = "1y"\nmax_size = "2GB"',
  );
  // What the file sets already can be set back there: the default then counts as not set.
  const inFile = { values: { ...values, gpus: false, keepRaw: '5d' }, before: { ...values, gpus: false, keepRaw: '5d' }, inFile: ['gpus', 'keepRaw'] };
  assert.deepEqual(lines({ gpus: true, keepRaw: '2d' }, inFile), { text: '[collectors]\ngpus = true\n\n[history]\nraw = "2d"', held: [] });
});

test('says what the config file cannot set back', () => {
  // A paired device switched these, and the file has the defaults.
  const client = { values: { ...values, ports: false, keepMinute: '30d' }, before: values, inFile: [] };
  assert.deepEqual(configLines(client, { ...client.values, ports: true, keepMinute: '14d' }), { text: '', held: ['ports', 'keepMinute'] });
  // Any other value wins over what the device chose.
  assert.deepEqual(configLines(client, { ...client.values, keepMinute: '90d' }), { text: '[history]\nminute = "90d"', held: [] });
});

test('keeps the levels of the history in order in the file too', () => {
  // A device keeps the minutes for 30 days. The file alone says 14, so 20 days of raw would break it.
  const client = { values: { ...values, keepMinute: '30d' }, before: values, inFile: [] };
  assert.equal(configLines(client, { ...client.values, keepRaw: '20d' }).text, '[history]\nraw = "20d"\nminute = "30d"');
});

test('knows the config file of each system', () => {
  assert.equal(configFile('CachyOS Linux').path, '/etc/pocketop/config.toml');
  assert.equal(configFile('macOS 15').path, '/usr/local/etc/pocketop/config.toml');
  assert.equal(configFile('Windows 11').path, 'C:\\ProgramData\\pocketop\\config.toml');
  assert.equal(configFile('').path, '/etc/pocketop/config.toml');
});
