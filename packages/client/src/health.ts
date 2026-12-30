// Compares the rules with the live values: which one is nearest to its limit?
import type { Alert, AlertRule, Process } from '@pocketop/protocol';

import { holds, same, testsOf, type Test, type Tests } from './condition.ts';
import type { Live } from './live.ts';
import { programOf, valuesOf } from './readings.ts';

export type Nearness = {
  rule: AlertRule;
  /** Which disk, process and so on is nearest. Empty when there is only one, or nothing to compare. */
  name: string;
  /** The part of the condition that is furthest from being true. Null for a state. */
  test: Test | null;
  /**
   * Its value now. For a state, how many of these services have failed, or 1 for one that is
   * stopped. Null when the machine has no such thing.
   */
  value: number | null;
  /** 1 is at the limit, and more is beyond it. */
  near: number;
  /** The alert of the rule, the one that fires the longest. */
  alert: Alert | null;
};

/** Every rule that is on. What fires comes first, then what is nearest to its limit. */
export function health(rules: AlertRule[], live: Live, alerts: Alert[]): Nearness[] {
  return rules
    .filter(({ on }) => on)
    .map((rule) => nearest(rule, live, alerts))
    .sort((a, b) => Number(b.alert !== null) - Number(a.alert !== null) || b.near - a.near);
}

/** What a machine may lack for good, under the word that a rule starts with. */
export type Has = Record<'battery' | 'gpu' | 'temperature', boolean>;

/** Without the rules about something that this machine does not have, such as a battery. */
export function relevant(rules: AlertRule[], has: Has): AlertRule[] {
  return rules.filter(({ settings }) =>
    testsOf(settings.when)?.tests.every(({ what }) => has[what.split('.')[0] as keyof Has] !== false) ?? true,
  );
}

/** What a rule of Pocketop watches, so that two about the room of a disk are one. Rules that somebody wrote stand alone. */
function areaOf({ settings, source }: AlertRule): string {
  const condition = source === 'own' || source === 'file' ? null : testsOf(settings.when);
  if (!condition) return `own ${settings.name}`;
  const what = condition.state ?? condition.tests[0]!.what;
  return `${what === 'disk.free_bytes' ? 'disk.used_percent' : what} ${condition.which}`;
}

/** One entry for each thing that is watched: the rule that fires, or else the one nearest to its limit. */
export function byArea(sorted: Nearness[]): Nearness[] {
  const seen = new Set<string>();
  return sorted.filter(({ rule }) => {
    const area = areaOf(rule);
    if (seen.has(area)) return false;
    seen.add(area);
    return true;
  });
}

/** For "9 of 10 fine". */
export function fine(all: Nearness[]): number {
  return all.filter(({ alert }) => alert === null).length;
}

function nearest(rule: AlertRule, live: Live, alerts: Alert[]): Nearness {
  const own = alerts.filter((alert) => alert.rule === rule.settings.name);
  const alert = own.reduce<Alert | null>((old, one) => (old && old.since <= one.since ? old : one), null);
  const nothing: Nearness = { rule, name: '', test: null, value: null, near: 0, alert };
  const condition = testsOf(rule.settings.when);
  if (!condition) return nothing;
  const counts = (name: string) => !rule.settings.except.some((left) => same(left, name));
  if (condition.state) return { ...nothing, ...stateOf(condition.state, condition.which, live, counts) };

  let best = nothing;
  for (const { name, found } of things(condition, live)) {
    if (!counts(name)) continue;
    const one = furthest(condition.tests, found);
    if (!one) continue;
    // The one that fires is what the rule is about now, also when another came nearer meanwhile.
    const fires = alert !== null && alert.subject !== '' && same(name, alert.subject);
    if (best.value === null || one.near > best.near || fires) best = { ...nothing, name, ...one };
    if (fires) break;
  }
  return best;
}

function stateOf(state: string, which: string, live: Live, counts: (name: string) => boolean) {
  if (state === 'service failed') {
    const known = live.services.filter(
      ({ name }) => counts(name) && (which ? same(name, which) : !passesOnACrash(name)),
    );
    const failed = known.filter((service) => service.state === 'failed');
    return {
      name: failed[0]?.name ?? which,
      value: live.services.length > 0 ? failed.length : null,
      near: Math.min(1, failed.length),
    };
  }
  const [known, runs] = {
    'service stopped': [
      live.services.length,
      live.services.some((one) => same(one.name, which) && one.state === 'running'),
    ],
    'container stopped': [
      live.containers.length,
      live.containers.some((one) => one.name === which && one.running),
    ],
    'process stopped': [live.processes.length, live.processes.some((process) => isCalled(process, which))],
  }[state] ?? [0, false];
  const stopped = runs ? 0 : 1;
  return { name: which, value: known ? stopped : null, near: known ? stopped : 0 };
}

/** As the agent: what only passes on the crash of another program fails for no rule that names none. */
const CRASH_HANDLER = /^(systemd-coredump|drkonqi-coredump-processor|apport-coredump-hook|apport-forward)@/;

export const passesOnACrash = (name: string): boolean => CRASH_HANDLER.test(name);

const isCalled = (process: Process, name: string): boolean =>
  same(process.name, name) || same(programOf(process), name);

/** Everything the condition is about, with a value for each of its tests. */
function things({ tests, which }: Tests, live: Live): { name: string; found: (number | null)[] }[] {
  if (tests.some(({ what }) => what.startsWith('process.'))) {
    // Two processes can have the same name, so each is looked at alone.
    return live.processes
      .filter((process) => !which || isCalled(process, which))
      .map((process) => {
        const alone = { ...live, processes: [process] };
        return { name: process.name, found: tests.map(({ what }) => valuesOf(alone, what)[0]?.value ?? null) };
      });
  }
  const all = tests.map(({ what }) => valuesOf(live, what));
  const named = all.find((values) => values.some(({ name }) => name)) ?? all[0] ?? [];
  return named
    .filter(({ name }) => !which || same(name, which))
    .map(({ name }) => ({
      name,
      found: all.map((values) => values.find((one) => one.name === name || one.name === '')?.value ?? null),
    }));
}

/** All parts must hold, so the one that is furthest away says how near it is. */
function furthest(tests: Test[], found: (number | null)[]): Pick<Nearness, 'test' | 'value' | 'near'> | null {
  let result = null;
  let isOpen = false;
  let switchedOff = false;
  for (const [index, test] of tests.entries()) {
    const value = found[index] ?? null;
    if (value === null) return null;
    const isTrue = holds(test, value);
    if (test.what === 'battery.discharging') {
      // It is only true or not, which says nothing about a distance.
      switchedOff ||= !isTrue;
      continue;
    }
    // The other end of a range leaves out what makes no sense, such as a sensor that is not connected.
    if (!isTrue && tests.findIndex(({ what }) => what === test.what) < index) return null;
    const near = nearness(test, value);
    // A part that is true already does not hold the alert back.
    if (!result || (!isTrue && (!isOpen || near < result.near))) result = { test, value, near };
    isOpen ||= !isTrue;
  }
  return result && switchedOff ? { ...result, near: 0 } : result;
}

function nearness({ compare, limit }: Test, value: number): number {
  const [part, whole] = compare.startsWith('>') ? [value, limit] : [limit, value];
  if (whole > 0) return Math.max(0, part / whole);
  return holds({ what: '', compare, limit }, value) ? 1 : 0;
}
