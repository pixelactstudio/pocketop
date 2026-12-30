// "Alert me about this": the rules that a page offers about the thing it shows, already filled in.
import type { AlertRule } from '@pocketop/protocol';

import { EMPTY, isState, problemOf, same, testsOf, unitsOf, WATCHED, type Simple } from './condition.ts';
import { sizeParts } from './format.ts';
import { formOf, withSimple, type RuleForm } from './rules.ts';
import { shortService } from './running.ts';

export type Wish = {
  icon: 'disk' | 'end' | 'memory' | 'processor' | 'critical';
  title: string;
  /** What it is now, such as "Now 3.9 GB". */
  second?: string;
  simple: Simple;
};

const wish = (icon: Wish['icon'], title: string, simple: Partial<Simple>, second?: string): Wish => ({
  icon,
  title,
  second,
  simple: { ...EMPTY, ...simple },
});

/** The next usual limit above what is used now. */
export function aboutDisk(mount: string, used: number): Wish[] {
  const limit = [90, 95, 98].find((one) => one > used + 1) ?? 99;
  return [wish('disk', 'When it gets too full', { what: 'disk.used_percent', which: mount, number: String(limit) })];
}

/**
 * `now` is what one process uses, as a rule looks at each of them alone. Without it, that is said
 * instead. The limits stand well above it, but not above what there is.
 */
export function aboutProgram(
  name: string,
  now: { cpu?: number; memory?: number } = {},
  has: { threads?: number; memory?: number } = {},
): Wish[] {
  const memory = Math.min((now.memory ?? 1024 ** 3) * 1.5, (has.memory ?? Infinity) * 0.9);
  // Whole units, but at least one more than it is now.
  const unit = memory < 1024 ** 3 ? 'MB' : 'GB';
  const amount = Math.max(1, Math.ceil(memory / 1024 ** (unit === 'MB' ? 2 : 3)));
  const cores = Math.max(1, Math.min(Math.ceil(((now.cpu ?? 100) / 100) * 1.5), (has.threads ?? Infinity) - 1));
  const { number, unit: shown } = sizeParts(now.memory ?? 0);
  const alone = 'Each of its processes by itself';
  return [
    wish('end', 'When it stops', { what: 'process stopped', which: name }),
    wish(
      'memory',
      'When it uses more memory',
      { what: 'process.memory_bytes', which: name, number: String(amount), unit },
      now.memory === undefined ? alone : `Now ${number} ${shown}`,
    ),
    wish(
      'processor',
      'When it keeps cores busy',
      { what: 'process.cpu_percent', which: name, number: String(cores * 100) },
      now.cpu === undefined ? alone : `Now ${(now.cpu / 100).toFixed(1)} cores`,
    ),
  ];
}

export const aboutService = (name: string): Wish[] => [
  wish('critical', 'When it fails', { what: 'service failed', which: name }),
  wish('end', 'When it stops', { what: 'service stopped', which: name }),
];

/** Values that say the same in another unit. */
const ALIKE: Record<string, string> = { 'disk.free_bytes': 'disk.used_percent', 'process.memory_percent': 'process.memory_bytes' };
const kind = (what: string) => ALIKE[what] ?? what;

/**
 * The rule that is there for this already. One about every service that fails is one, but not one
 * about every disk: its limit is not made for this one.
 */
export function ruleFor(rules: readonly AlertRule[], { what, which }: Simple): AlertRule | null {
  const found = rules.filter(({ on, settings }) => {
    const condition = testsOf(settings.when);
    if (!condition || settings.except.some((left) => same(left, which))) return false;
    const watches = condition.state === null ? condition.tests.some((test) => kind(test.what) === kind(what)) : condition.state === what;
    return watches && (condition.which ? same(condition.which, which) : on && isState(what));
  });
  // The one that names it says more.
  return found.find(({ settings }) => testsOf(settings.when)?.which) ?? found[0] ?? null;
}

/** What the page of a rule gets, as parts of its address. */
export const partsOf = ({ what, which, number, unit }: Simple): Record<string, string> => ({ what, which, number, unit });

const LONGEST_NAME = 60;

function nameOf({ what, which, number, unit }: Simple): string {
  const says: Record<string, string> = {
    'disk.used_percent': ` fuller than ${number}%`,
    'process stopped': ' stopped',
    'process.memory_bytes': ` over ${number} ${unit} of memory`,
    'process.cpu_percent': ` over ${number}% of a core`,
    'service failed': ' failed',
    'service stopped': ' stopped',
  };
  const end = says[what] ?? '';
  // A program and its service often have the same name, and a rule needs one of its own.
  const start = what.startsWith('service ') ? 'service ' : '';
  // The agent takes no backtick in a name.
  const thing = shortService(which).replaceAll('`', '').slice(0, LONGEST_NAME - start.length - end.length);
  return `${start}${thing}${end}`;
}

/** The form for these parts, or null when they are not from `partsOf`. */
export function filledIn({ what, which, number, unit }: Record<string, string | undefined>): RuleForm | null {
  if (!what || !which || which.length > 500 || !WATCHED.some(({ name }) => name === what)) return null;
  const units = unitsOf(what);
  const simple: Simple = { ...EMPTY, what, which, number: number ?? '', unit: unit ?? '' };
  if ((units.length > 0 && !units.includes(simple.unit)) || problemOf(simple)) return null;
  // A program that starts anew is not gone.
  return { ...formOf(null), ...withSimple(simple), name: nameOf(simple), lasting: isState(what) ? '1m' : '10m' };
}
