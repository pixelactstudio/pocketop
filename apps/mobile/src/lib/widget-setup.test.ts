import assert from 'node:assert/strict';
import { test } from 'node:test';

import { needsFor, NOTHING_MORE, watchedFor, type Reading } from './reading.ts';
import { offered, pickable, together, wantsOf, wantsToChoose, type WidgetThere } from './widget-setup.ts';

const widget = (kind: WidgetThere['kind'], shows = 'cpu', parts: Partial<WidgetThere> = {}): WidgetThere => ({
  ...{ kind, machine: 'a', shows, picked: [], isLarge: false },
  ...parts,
});

test('asks a machine only for what its own widgets show', () => {
  const usual = ['cpu', 'memory', 'disks', 'networks', 'batteries'];
  const needs = (...widgets: WidgetThere[]) => Object.keys(needsFor(wantsOf(widgets, 'a'))).filter((need) => !usual.includes(need));
  assert.deepEqual(needs(), []);
  for (const shows of ['cpu', 'memory', 'disk', 'battery']) assert.deepEqual(needs(widget('number', shows)), [], shows);
  assert.deepEqual(needs(widget('machine'), widget('space'), widget('battery', 'battery'), widget('graph', 'disks')), []);
  assert.deepEqual(needs(widget('programs', 'memory')), ['busiest']);
  assert.deepEqual(needs(widget('graph', 'memory')), ['busiest']);
  assert.deepEqual(needs(widget('number', 'heat')), ['temperatures']);
  assert.deepEqual(needs(widget('machine', 'cpu', { isLarge: true })), ['temperatures']);
  assert.deepEqual(needs(widget('graph', 'power')), ['gpus']);
  assert.deepEqual(needs(widget('services', '', { picked: ['service nginx.service'] })), ['services']);
  assert.deepEqual(needs(widget('services', '', { picked: ['container jellyfin'] })), ['containers']);
  assert.deepEqual(needs(widget('services')), [], 'nothing is picked');
  assert.deepEqual(needs(widget('programs', 'cpu', { machine: 'b' })), [], 'on another machine');
  // The setting of a value stays when a widget has none to choose.
  assert.deepEqual(needs(widget('services', 'heat'), widget('battery', 'power')), []);
});

test('the open app does not watch what costs a machine the most', () => {
  const all = wantsOf(
    [widget('programs'), widget('graph', 'heat'), widget('graph', 'power'), widget('services', '', { picked: ['container x'] })],
    'a',
  );
  const watched = watchedFor(all);
  assert.ok(watched.temperatures && watched.gpus && watched.cpu);
  assert.ok(!watched.busiest && !watched.services && !watched.containers);
});

test('two widgets of services ask for each of them once', () => {
  const [a, b] = [['service a', 'container b'], ['container b', 'container c']].map((picked) => widget('services', '', { picked }));
  assert.deepEqual(wantsOf([a!, b!], 'a').picks, ['service a', 'container b', 'container c']);
  const more = together(wantsOf([a!], 'a'), wantsToChoose('graph'));
  assert.deepEqual([more.heat, more.heatDay, more.power, more.busiest, more.picks.length], [true, true, true, false, 2]);
  assert.deepEqual(wantsToChoose('services'), NOTHING_MORE);
});

test('offers only what the machine has', () => {
  const reading = { cpu: 1, disk: { mount: '/' }, battery: null, heat: { now: 61, peak: 78 }, power: { now: null, peak: null, tooOld: true } };
  const known = reading as unknown as Reading;
  assert.deepEqual(offered('number', known, 'cpu'), ['cpu', 'memory', 'disk', 'heat']);
  assert.deepEqual(offered('graph', known, 'power'), ['cpu', 'memory', 'network', 'disks', 'heat']);
  assert.deepEqual(offered('programs', null, null), ['cpu', 'memory']);
  assert.deepEqual(offered('machine', known, 'cpu'), []);
  const before = { ...known, heat: undefined, power: undefined };
  assert.deepEqual(offered('graph', before, 'cpu').at(-1), 'disks', 'nobody has asked yet');
  assert.deepEqual(offered('graph', before, 'power').at(-1), 'power', 'it was chosen, so it stays until that is known');
  assert.deepEqual(offered('number', null, 'heat'), ['cpu', 'memory', 'heat']);
});

test('lists what can be picked, with the names of the machine cleaned', () => {
  const service = { description: 'Web\u202e server', state: 'failed' as const, pid: null, enabled: true, memory: null, restarts: null, since: 1 };
  const container = { id: 'x', image: 'jellyfin/jellyfin', status: 'Up 2 weeks (healthy)', cpu: null, memory: null };
  const list = pickable({
    services: [{ ...service, name: 'nginx.service' }, { ...service, name: 'backup.service' }],
    containers: [{ ...container, name: 'jelly\u0007fin', running: true }, { ...container, name: 'Adguard', running: false }],
  });
  assert.deepEqual(list.map(({ title }) => title), ['Adguard', 'jellyfin', 'backup', 'nginx']);
  assert.deepEqual(list.map(({ state }) => state), ['stopped', 'running', 'failed', 'failed']);
  assert.deepEqual([list[1]!.pick, list[3]!.pick], ['container jelly\u0007fin', 'service nginx.service']);
  assert.equal(list[3]!.second, 'Web server');
});
