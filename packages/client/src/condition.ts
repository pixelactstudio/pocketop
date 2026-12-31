// The simple part of the language of `when`: one value of one kind of thing, compared with one
// number. It has to agree with apps/agent/crates/alerts/src/condition.rs. Everything else that is
// possible there is typed as text.
import type { Needs } from '@pocketop/protocol';

import type { Live } from './live.ts';

/** What a name in a condition can stand for. */
export type Thing =
  | 'core'
  | 'disk'
  | 'network'
  | 'sensor'
  | 'graphics card'
  | 'fan'
  | 'battery'
  | 'process'
  | 'service'
  | 'container';

type Watched = {
  area: string;
  label: string;
  /** As in the condition. The three states have a word instead of a number to compare. */
  name: string;
  /** Null when there is only one. */
  thing: Thing | null;
  /** The level of the agent that knows it. The first one when missing. */
  level?: number;
};

export const WATCHED: readonly Watched[] = [
  { area: 'CPU', label: 'CPU use', name: 'cpu.used_percent', thing: null },
  { area: 'CPU', label: 'Busiest core', name: 'cpu.core_used_percent', thing: 'core' },
  { area: 'CPU', label: 'Load', name: 'cpu.load', thing: null },
  { area: 'CPU', label: 'Power', name: 'cpu.watts', thing: null, level: 2 },
  { area: 'Memory', label: 'Used memory', name: 'memory.used_percent', thing: null },
  { area: 'Memory', label: 'Used memory, as a size', name: 'memory.used_bytes', thing: null },
  { area: 'Swap', label: 'Used swap', name: 'swap.used_percent', thing: null },
  { area: 'Disk', label: 'Used space', name: 'disk.used_percent', thing: 'disk' },
  { area: 'Disk', label: 'Free space', name: 'disk.free_bytes', thing: 'disk' },
  { area: 'Disk', label: 'Reading', name: 'disk.read_rate', thing: 'disk' },
  { area: 'Disk', label: 'Writing', name: 'disk.write_rate', thing: 'disk' },
  { area: 'Disk', label: 'Busy', name: 'disk.busy_percent', thing: 'disk', level: 4 },
  { area: 'Disk', label: 'Used inodes', name: 'disk.inodes_used_percent', thing: 'disk', level: 4 },
  { area: 'Disk', label: 'Failing', name: 'disk.failing', thing: 'disk', level: 8 },
  { area: 'Disk', label: 'Wear', name: 'disk.wear_percent', thing: 'disk', level: 8 },
  { area: 'Network', label: 'Download', name: 'network.down_rate', thing: 'network' },
  { area: 'Network', label: 'Upload', name: 'network.up_rate', thing: 'network' },
  { area: 'Temperature', label: 'Temperature', name: 'temperature.celsius', thing: 'sensor' },
  { area: 'Temperature', label: 'Fan', name: 'fan.rpm', thing: 'fan', level: 2 },
  { area: 'Graphics', label: 'Use', name: 'gpu.used_percent', thing: 'graphics card' },
  { area: 'Graphics', label: 'Used memory', name: 'gpu.memory_used_percent', thing: 'graphics card' },
  { area: 'Graphics', label: 'Temperature', name: 'gpu.celsius', thing: 'graphics card' },
  { area: 'Graphics', label: 'Power', name: 'gpu.watts', thing: 'graphics card' },
  { area: 'Battery', label: 'Charge', name: 'battery.percent', thing: 'battery' },
  { area: 'Battery', label: 'Power', name: 'battery.watts', thing: 'battery' },
  { area: 'Battery', label: 'Runs down, 1 or 0', name: 'battery.discharging', thing: 'battery' },
  { area: 'Battery', label: 'Original capacity it holds', name: 'battery.health_percent', thing: 'battery', level: 7 },
  { area: 'Battery', label: 'Charge cycles', name: 'battery.cycles', thing: 'battery', level: 7 },
  { area: 'Process', label: 'Stopped', name: 'process stopped', thing: 'process' },
  { area: 'Process', label: 'CPU use', name: 'process.cpu_percent', thing: 'process' },
  { area: 'Process', label: 'Memory, as a size', name: 'process.memory_bytes', thing: 'process' },
  { area: 'Process', label: 'Memory, percent', name: 'process.memory_percent', thing: 'process' },
  { area: 'Service', label: 'Failed', name: 'service failed', thing: 'service' },
  { area: 'Service', label: 'Stopped', name: 'service stopped', thing: 'service' },
  { area: 'Container', label: 'Stopped', name: 'container stopped', thing: 'container', level: 2 },
];

/** What an agent of this level can watch. It refuses a rule about anything else. */
export function watchable(level: number): Watched[] {
  return WATCHED.filter((watched) => (watched.level ?? 1) <= level);
}

export const COMPARE = { above: '>', 'at least': '>=', below: '<', 'at most': '<=' } as const;
export type Compare = (typeof COMPARE)[keyof typeof COMPARE];

const SIZES = ['B', 'KB', 'MB', 'GB', 'TB'];

export type Simple = {
  /** A `name` of `WATCHED`. */
  what: string;
  /** Which disk, process and so on. Each one on its own when empty. */
  which: string;
  compare: Compare;
  /** As typed. */
  number: string;
  /** Only for sizes and rates, otherwise empty. */
  unit: string;
};

export const EMPTY: Simple = { what: 'disk.used_percent', which: '', compare: '>', number: '', unit: '' };

export function watchedBy({ what }: Simple): Watched {
  return WATCHED.find(({ name }) => name === what)!;
}

export function isState(what: string): boolean {
  return what.includes(' ');
}

/** The units to choose from. */
export function unitsOf(what: string): string[] {
  return /_(bytes|rate)$/.test(what) ? SIZES : [];
}

/** What the number means, when there is nothing to choose. */
export function meaning(what: string): string {
  if (what === 'process.cpu_percent') return '% of one core';
  if (what.endsWith('percent')) return '%';
  if (what.endsWith('celsius')) return '°C';
  if (what.endsWith('rpm')) return 'turns a minute';
  return what.endsWith('watts') ? 'watts' : '';
}

/** Watches something else, and keeps only what still makes sense. */
export function watch(simple: Simple, what: string): Simple {
  const next = { ...simple, what };
  if (watchedBy(next).thing !== watchedBy(simple).thing) next.which = '';
  const measure = (name: string) => /_(bytes|rate)$/.exec(name)?.[0] ?? (meaning(name) || name);
  if (measure(what) !== measure(simple.what)) {
    next.number = '';
    next.unit = { _bytes: 'GB', _rate: 'MB' }[measure(what)] ?? '';
  }
  // There is only one thing to ask, so there is nothing to choose.
  if (what === 'disk.failing') return { ...next, compare: '>', number: '0' };
  return next;
}

export function write({ what, which, compare, number, unit }: Simple): string {
  const name = which.trim();
  const quote = name.includes('"') ? "'" : '"';
  const label = name && `[${quote}${name}${quote}]`;
  if (isState(what)) return what.split(' ').join(`${label} `);
  return `${what}${label} ${compare} ${plain(number)}${unit}`;
}

/** Many keyboards have a comma where others have a point. */
function plain(number: string): string {
  return number.trim().replace(',', '.');
}

/** What is still missing or wrong, or null. The agent has the last word. */
export function problemOf(simple: Simple): string | null {
  const { what, which, compare, number } = simple;
  const { thing } = watchedBy(simple);
  if (which.includes('"') && which.includes("'")) return 'A name with both kinds of quotes does not work.';
  if (!which.trim() && what.endsWith('stopped')) return `Say which ${thing}.`;
  if (isState(what)) return null;
  if (!which.trim() && thing === 'process' && compare.startsWith('<')) {
    return 'This is true for almost every process, so say which one.';
  }
  // It could be 1500 or 1.5.
  if (/,\d{3}$/.test(number.trim())) return 'Enter the number without a comma.';
  if (!/^-?\d+(\.\d+)?$/.test(plain(number))) return 'Enter a number to compare with.';
  const value = Number(plain(number));
  if (meaning(what) === '%' && (value < 0 || value > 100)) return 'The number has to be from 0 to 100.';
  return null;
}

const NAME = String.raw`(?:\[(?:"([^"]+)"|'([^']+)')\])?`;
const STATE = new RegExp(String.raw`^(process|service|container)${NAME}\s+(stopped|failed)$`);
const VALUE = new RegExp(
  String.raw`^(\w+)${NAME}(\.\w+)${NAME}\s*([<>]=?)\s*(-?\d+(?:\.\d+)?)\s*([A-Za-z%°/]*)$`,
);

/** Null when it says more than the simple form can. Then it must stay the text that it is. */
export function parse(when: string): Simple | null {
  const state = STATE.exec(when.trim());
  if (state) {
    const what = `${state[1]} ${state[4]}`;
    if (!WATCHED.some(({ name }) => name === what)) return null;
    return { ...EMPTY, what, which: state[2] ?? state[3] ?? '' };
  }
  const value = VALUE.exec(when.trim());
  if (!value) return null;
  const [, area, inFront, inFront2, rest, behind, behind2, compare, number, written] = value;
  const what = `${area}${rest}`;
  const watched = WATCHED.find(({ name }) => name === what);
  const names = [inFront ?? inFront2, behind ?? behind2].filter((name) => name !== undefined);
  if (!watched || names.length > 1 || (names.length === 1 && !watched.thing)) return null;
  const unit = unitOf(what, written!);
  if (unit === null) return null;
  return { what, which: names[0] ?? '', compare: compare as Compare, number: number!, unit };
}

/** One comparison, with the number in the unit in which the machine measures. */
export type Test = { what: string; compare: Compare; limit: number };

export type Tests = {
  /** Which disk, process and so on. Each one on its own when empty. */
  which: string;
  /** All of them must hold for the same thing. Empty for a state such as `service failed`. */
  tests: Test[];
  state: string | null;
};

const LONGEST = 2000;
const AND = /\s+and\s+(?=(?:[^"']|"[^"]*"|'[^']*')*$)/;

/** Also reads conditions with several parts. Null when this app does not understand all of it. */
export function testsOf(when: string): Tests | null {
  if (when.length > LONGEST) return null;
  const parts = when.trim().split(AND).map(parse);
  let which = '';
  const tests: Test[] = [];
  for (const part of parts) {
    if (!part || (part.which && which && part.which !== which)) return null;
    which ||= part.which;
    if (isState(part.what)) return parts.length > 1 ? null : { which, tests, state: part.what };
    tests.push({ what: part.what, compare: part.compare, limit: limitOf(part) });
  }
  return { which, tests, state: null };
}

/** The number in the unit in which the machine measures, such as bytes. */
export function limitOf({ number, unit }: Simple): number {
  return Number(plain(number)) * 1024 ** Math.max(0, SIZES.indexOf(unit));
}

export function holds({ compare, limit }: Test, value: number): boolean {
  switch (compare) {
    case '>':
      return value > limit;
    case '>=':
      return value >= limit;
    case '<':
      return value < limit;
    case '<=':
      return value <= limit;
  }
}

/** For what is either true or not, 1 or 0: whether the test asks for it to be true. */
export const asks = (test: Test, what: string): boolean => test.what === what && holds(test, 1) && !holds(test, 0);
export const asksFailing = (test: Test): boolean => asks(test, 'disk.failing');

/** The same as in the agent: `nginx` is `nginx.service`, `code` is `code.exe`, and `C:` is `C:\`. */
export function same(one: string, other: string): boolean {
  const short = (name: string) =>
    name
      .replace(/\.service$/, '')
      .replace(/\.exe$/, '')
      .replace(/[/\\]+$/, '');
  return short(one) === short(other);
}

function unitOf(what: string, written: string): string | null {
  if (unitsOf(what).length > 0) {
    const size = (what.endsWith('rate') ? written.replace(/\/s$/, '') : written) || 'B';
    return SIZES.includes(size) ? size : null;
  }
  const possible = what.endsWith('percent')
    ? ['', '%']
    : what.endsWith('celsius')
      ? ['', 'C', '°C']
      : what.endsWith('watts')
        ? ['', 'W']
        : what.endsWith('rpm')
          ? ['', 'rpm']
          : [''];
  return possible.includes(written) ? '' : null;
}

/** Where the names to choose from are in the live data, and what to watch to get them. */
export const NAMES: Record<Thing, { needs: Partial<Needs>; of: (live: Live) => string[] }> = {
  core: { needs: { cpu: true }, of: ({ cpu }) => cpu?.cores.map((_, index) => String(index)) ?? [] },
  disk: { needs: { disks: true }, of: ({ disks }) => disks.map(({ mount }) => mount) },
  network: {
    needs: { networks: true },
    of: ({ networks }) => networks.filter(({ physical }) => physical).map(({ name }) => name),
  },
  sensor: { needs: { temperatures: true }, of: ({ temperatures }) => temperatures.map(({ label }) => label) },
  'graphics card': { needs: { gpus: true }, of: ({ gpus }) => gpus.map(({ name }) => name) },
  battery: { needs: { batteries: true }, of: ({ batteries }) => batteries.map((_, index) => String(index)) },
  process: { needs: { processes: true }, of: ({ processes }) => processes.map(({ name }) => name) },
  service: { needs: { services: true }, of: ({ services }) => services.map(({ name }) => name) },
  fan: { needs: { fans: true }, of: ({ fans }) => fans.map(({ label }) => label) },
  container: { needs: { containers: true }, of: ({ containers }) => containers.map(({ name }) => name) },
};

/** A few names that go with what was typed. All of them when there are only a few. */
export function suggest(names: string[], typed: string, most = 8): string[] {
  const all = [...new Set(names)].filter(Boolean).sort();
  if (all.length <= most) return all;
  const words = typed.trim().toLowerCase();
  return all.filter((name) => name.toLowerCase().includes(words)).slice(0, most);
}
