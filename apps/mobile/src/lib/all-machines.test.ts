import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { State } from '@pocketop/client/connection.ts';
import { NO_NEEDS, NOTHING, type Live } from '@pocketop/client/live.ts';

import { layersOf, missingText, present, stillRunning, whole, type Part } from './all-machines.ts';

const GB = 1024 ** 3;
const NOW = new Date(2026, 11, 28, 8, 14).getTime();

const part = (name: string, threads: number, usage: number, parts: Partial<Live> = {}, state: Partial<State> = {}): Part => {
  const live = {
    ...NOTHING,
    time: NOW,
    cpu: { usage, cores: Array.from({ length: threads }, () => usage), model: '', watts: null } as unknown as Live['cpu'],
    memory: { used: 8 * GB, total: 16 * GB, swapUsed: 0, swapTotal: 0 } as Live['memory'],
    ...parts,
  };
  return { name, state: { status: 'online', live, recent: [], ahead: 0, ...state } as State };
};

test('adds all machines up into one, without those that do not answer', () => {
  const nova = part('nova', 16, 25, {
    disks: [{ mount: '/', used: GB, total: 4 * GB, readRate: 0, writeRate: 0 }],
    networks: [
      { name: 'eth0', physical: true, downRate: 5, upRate: 2 },
      { name: 'docker0', physical: false, downRate: 500, upRate: 200 },
    ] as Live['networks'],
    busiest: { processes: 300, programs: [] },
  });
  const atlas = part('atlas', 32, 50);
  atlas.state.live.cpu!.watts = 90;
  const drift = part('drift', 8, 50, {}, { status: 'offline' });
  const there = present([nova, drift, atlas]);
  assert.deepEqual(there.map(({ name }) => name), ['atlas', 'nova'], 'the largest first');
  const all = whole(there);
  assert.deepEqual([all.threads, all.busy, all.memory.total, all.down, all.up, all.processes], [48, 20, 32 * GB, 5, 2, 300]);
  assert.deepEqual([all.watts, all.measured, all.disks.count], [90, ['atlas'], 1]);

  assert.equal(missingText([nova, drift, atlas], 48), 'drift is offline. With it, the computer would have 56 threads.');
  const unknown = part('pico', 0, 0, { cpu: null }, { status: 'offline' });
  assert.equal(missingText([drift, unknown], 48), 'drift and pico are offline.');
  assert.equal(missingText([nova], 16), null);
});

test('puts the machines on one clock, and starts one that came later at nothing', () => {
  const watched = { ...NO_NEEDS, cpu: true };
  /** One moment a second, `from` seconds ago until now, by a clock that is `ahead`. */
  const running = (name: string, threads: number, from: number, ahead: number) => {
    const one = part(name, threads, 50);
    const recent = Array.from({ length: from + 1 }, (_, index) => ({
      live: { ...one.state.live, time: NOW + ahead - (from - index) * 1000 },
      watched,
    }));
    return { ...one, state: { ...one.state, recent, ahead } };
  };
  const layers = layersOf([running('atlas', 32, 60, 3_600_000), running('nova', 16, 10, 0)], NOW + 400);
  assert.deepEqual(layers.at(-1), { time: NOW - 2000, values: [16, 8, 0] });
  assert.deepEqual(layers[0]!.values, [16, 0, 0]);
  assert.ok(layers.every(({ time }, index) => index === 0 || time - layers[index - 1]!.time === 1000));
  // The sixth and all after it are the rest.
  const many = Array.from({ length: 8 }, (_, index) => running(`m${index}`, 2, 5, 0));
  assert.deepEqual(layersOf(many, NOW).at(-1)!.values, [1, 1, 1, 1, 1, 3]);
});

test('says honestly whether they are still running', () => {
  const seen = new Date(2026, 11, 28, 6, 10).getTime();
  const [atlas, nova] = ['atlas', 'nova'].map((name) => ({ name, status: 'online', lastSeen: seen })) as [never, never];
  const away = (name: string, lastSeen: number | null = seen) => ({ name, status: 'offline' as const, lastSeen });
  const refused = { name: 'forge', status: 'refused' as const, lastSeen: seen };
  assert.deepEqual(stillRunning([atlas, nova], NOW), { says: 'Yes, they are still running.' });
  assert.deepEqual(stillRunning([atlas], NOW), { says: 'Yes, it is still running.' });
  assert.deepEqual(stillRunning([atlas, nova, away('drift')], NOW), {
    says: '2 of 3 are still running.',
    second: 'drift has not said anything since 06:10.',
  });
  assert.deepEqual(stillRunning([atlas, away('drift'), away('pico')], NOW), {
    says: '1 of 3 is still running.',
    second: 'drift and pico have not said anything.',
  });
  assert.deepEqual(stillRunning([away('drift', null)], NOW), { says: 'No answer.', second: 'drift has not said anything.' });
  assert.equal(stillRunning([atlas, refused], NOW).second, 'forge refused this phone.');
  assert.equal(stillRunning([atlas, refused, away('drift')], NOW).second, 'forge and drift are not connected.');
});
