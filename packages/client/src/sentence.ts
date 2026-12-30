// Rules in words: as a line in a list, as a sentence, and as the words that can be tapped.
import type { Alert, AlertRule } from '@pocketop/protocol';

import { asks, asksFailing, limitOf, problemOf, testsOf, type Compare, type Test, type Tests } from './condition.ts';
import { capacity, count, heat, listed, period, periodMs, share, since, size, speed, type Scale } from './format.ts';
import type { RuleForm } from './rules.ts';

/** Words for what a condition compares. */
type Words = {
  /** As in "When the … is above". */
  name: string;
  /** Behind a value: `10 GB free`. */
  after?: string;
  /** Which of them, when none is named. */
  any?: string;
  /** For a sentence, when `is above` is not what one would say. Gets such as `more than 2 GB`. */
  does?: (amount: string) => string;
};

const WORDS: Record<string, Words> = {
  'cpu.used_percent': { name: 'CPU use' },
  'cpu.core_used_percent': { name: 'use', any: 'a core' },
  'cpu.load': { name: 'load' },
  'cpu.watts': { name: 'power of the processor' },
  'memory.used_percent': { name: 'used memory' },
  'memory.used_bytes': { name: 'used memory' },
  'swap.used_percent': { name: 'used swap' },
  'disk.used_percent': { name: 'used space', any: 'a disk' },
  'disk.free_bytes': { name: 'free space', after: 'free', any: 'a disk', does: (amount) => `has ${amount} free` },
  'disk.read_rate': { name: 'reading', after: 'read', any: 'a disk', does: (amount) => `reads ${amount}` },
  'disk.write_rate': { name: 'writing', after: 'written', any: 'a disk', does: (amount) => `writes ${amount}` },
  'disk.busy_percent': { name: 'busy time', any: 'a disk' },
  'disk.inodes_used_percent': { name: 'used inodes', any: 'a disk' },
  'disk.failing': { name: 'failing, 1 or 0,', any: 'a disk' },
  'disk.wear_percent': { name: 'wear', after: 'worn', any: 'a disk', does: (amount) => `is ${amount} worn` },
  'network.down_rate': { name: 'download', after: 'down', any: 'a network', does: (amount) => `receives ${amount}` },
  'network.up_rate': { name: 'upload', after: 'up', any: 'a network', does: (amount) => `sends ${amount}` },
  'temperature.celsius': { name: 'temperature', any: 'a sensor' },
  'gpu.used_percent': { name: 'use', any: 'a graphics card' },
  'gpu.memory_used_percent': {
    name: 'used memory',
    any: 'a graphics card',
    does: (amount) => `uses ${amount} of its memory`,
  },
  'gpu.celsius': { name: 'temperature', any: 'a graphics card' },
  'gpu.watts': { name: 'power', any: 'a graphics card', does: (amount) => `draws ${amount}` },
  'fan.rpm': { name: 'speed', after: 'turns a minute', any: 'a fan', does: (amount) => `makes ${amount} turns a minute` },
  'battery.percent': { name: 'charge', any: 'a battery' },
  'battery.watts': { name: 'power', any: 'a battery' },
  'battery.discharging': { name: 'running down, 1 or 0,', any: 'a battery' },
  'battery.health_percent': { name: 'original capacity', any: 'a battery', does: (amount) => `holds ${amount} of its original capacity` },
  'battery.cycles': { name: 'charge cycles', any: 'a battery', does: (amount) => `has ${amount} charge cycles` },
  'process.cpu_percent': { name: 'CPU use', any: 'a process', does: (amount) => `uses ${amount} of one core` },
  'process.memory_bytes': { name: 'memory', any: 'a process', does: (amount) => `uses ${amount} of memory` },
  'process.memory_percent': { name: 'memory', any: 'a process', does: (amount) => `uses ${amount} of the memory` },
};

/** What the values are called in the list "What to watch", such as `Used space`. */
export function nameOf(what: string): string {
  const name = WORDS[what]?.name ?? what;
  return name.charAt(0).toUpperCase() + name.slice(1);
}

const POSITION: Record<Compare, string> = { '>': 'above', '>=': 'at least', '<': 'below', '<=': 'at most' };
const AMOUNT: Record<Compare, string> = { '>': 'more than', '>=': 'at least', '<': 'less than', '<=': 'at most' };

/** A value or a limit with its unit, such as `90%`, `10 GB` or `97 °C`. */
export function valueText(what: string, value: number, scale: Scale): string {
  const rounded = String(Number(value.toFixed(1)));
  if (what.endsWith('percent')) return `${value >= 1000 ? count(value) : rounded}%`;
  if (what.endsWith('bytes')) return capacity(value).replace('.0 ', ' ');
  if (what.endsWith('rate')) return `${capacity(value).replace('.0 ', ' ')}/s`;
  if (what.endsWith('celsius')) return heat(value, scale);
  if (what.endsWith('watts')) return `${rounded} W`;
  return value >= 1000 ? count(value) : rounded;
}

/** A value as it is now: `91%`, `512 GB free`, `186 MB/s`. */
export function nowText(what: string, value: number, scale: Scale): string {
  if (what === 'disk.failing') return value > 0 ? 'Failing' : 'Not failing';
  if (what.endsWith('percent')) return share(value);
  if (what.endsWith('rate')) return speed(value);
  if (what.endsWith('bytes')) return `${size(value)}${what === 'disk.free_bytes' ? ' free' : ''}`;
  return valueText(what, value, scale);
}

/** `limit 95% for 10 min`. */
export function limitText({ what, limit }: Test, lasting: string | null, scale: Scale): string {
  return `limit ${valueText(what, limit, scale)}${lasting ? ` for ${period(lasting)}` : ''}`;
}

const withoutKind = (name: string): string => name.replace(/\.service$/, '');
const isPercentOfProcess = (what: string) => what === 'process.cpu_percent';
const runsDown = (test: Test) => asks(test, 'battery.discharging');

/** Without the upper end that only leaves out sensors that are not connected. */
const mainTests = ({ tests }: Tests): Test[] =>
  tests.filter((test, index) => tests.findIndex(({ what }) => what === test.what) === index);

/** One line below the name of a rule: `Above 90%, below 10 GB free, for 10 min`. */
export function ruleLine({ settings, source }: AlertRule, alert: Alert | null, now: number, scale: Scale): string {
  const { when, lasting } = settings;
  const condition = testsOf(when);
  const parts = condition ? [conditionLine(condition, scale)] : [when === 'port opened' ? 'Any port' : when];
  if (alert) parts.push(since(alert.since, now));
  else if (lasting) parts.push(`for ${period(lasting)}`);
  if (source === 'changed') parts.push('changed');
  return parts.join(', ');
}

function conditionLine(condition: Tests, scale: Scale): string {
  const { which, state } = condition;
  if (state) {
    const [kind, what] = state.split(' ') as [string, string];
    return which ? `${withoutKind(which)} ${what}` : `Any ${kind}`;
  }
  const main = mainTests(condition);
  const line = main.map((test, index) => {
    if (runsDown(test)) return 'while it runs down';
    if (asksFailing(test)) return 'says that it is failing';
    if (index > 0 && test.what === 'memory.used_percent') return `when ${valueText(test.what, test.limit, scale)} is in use`;
    const { what, limit } = test;
    const value =
      isPercentOfProcess(what) && limit >= 100
        ? `${Number((limit / 100).toFixed(1))} ${limit === 100 ? 'core' : 'cores'}`
        : valueText(what, limit, scale);
    const after = WORDS[what]?.after;
    return `${POSITION[test.compare]} ${value}${after ? ` ${after}` : ''}`;
  });
  const text = line.join(', ');
  return which ? `${which} ${text}` : text.charAt(0).toUpperCase() + text.slice(1);
}

/** The rule in one of the facts of an alert: `media disk, above 90%`, `nginx stopped, for 1 min`. */
export function ruleShort(rule: AlertRule, scale: Scale): string {
  const { name, when, lasting } = rule.settings;
  const condition = testsOf(when);
  if (condition?.state && condition.which) return ruleLine({ ...rule, source: 'own' }, null, 0, scale);
  const time = lasting ? `for ${period(lasting)}` : '';
  const limit = condition && !condition.state ? conditionLine({ ...condition, which: '' }, scale) : '';
  return [name, limit.charAt(0).toLowerCase() + limit.slice(1), time].filter(Boolean).join(', ');
}

/**
 * A whole rule for reading only. Null when this app does not understand its condition. `mark` wraps
 * the parts that stand out: the limits, how bad it is and who gets the message.
 */
export function ruleSentence({ settings, goesTo }: AlertRule, scale: Scale, mark = (text: string) => text): string | null {
  const condition = testsOf(settings.when);
  if (!condition) return null;
  const lasting = settings.lasting ? ` for ${period(settings.lasting)}` : '';
  const article = settings.severity === 'info' ? 'an' : 'a';
  const kind = `${article} ${mark(settings.severity)}`;
  const then =
    goesTo.length > 0
      ? `send ${kind} message to ${mark(listed(goesTo))}`
      : `show ${kind} alert, and send no message`;
  return `When ${conditionSentence(condition, scale, mark)}${lasting}, ${then}.`;
}

function conditionSentence(condition: Tests, scale: Scale, mark: (text: string) => string): string {
  const { which, state } = condition;
  if (state) {
    const [kind, what] = state.split(' ') as [string, string];
    const name = which ? `the ${kind} ${withoutKind(which)}` : `a ${kind}`;
    return `${name} ${what === 'failed' ? 'has failed' : 'does not run'}`;
  }
  let last = '';
  return mainTests(condition)
    .map((test) => {
      const { what, compare, limit } = test;
      const words = WORDS[what]!;
      const value = valueText(what, limit, scale);
      const subject = words.any ? which || words.any : `the ${words.name}`;
      const does = runsDown(test)
        ? 'runs down'
        : asksFailing(test)
          ? 'says that it is failing'
          : (words.does?.(mark(`${AMOUNT[compare]} ${value}`)) ?? `is ${mark(`${POSITION[compare]} ${value}`)}`);
      const text = subject === last ? does : `${subject} ${does}`;
      last = subject;
      return text;
    })
    .join(' and ');
}

/** What a tap on a word changes. */
export type Part = 'what' | 'which' | 'compare' | 'number' | 'lasting' | 'severity' | 'notify';

/** A piece of the sentence. Without a part it only holds the others together. */
export type Word = { text: string; part: Part | null };

const DEFAULT_LASTING = { stopped: 'for 1 min' };

/** `for 10 min`, or what it means when nothing is chosen. */
export function lastingWords(lasting: string, what = ''): string {
  const text = lasting.trim();
  if (text && !/^0+(\.0+)?\s*(ms|s|m|h|d|y)$/.test(text)) return `for ${period(text)}`;
  // Otherwise every restart would be an alert.
  return !text && what.endsWith('stopped') ? DEFAULT_LASTING.stopped : 'even for a moment';
}

/** The times to choose from. The empty one is "At once". */
export const LASTING: readonly { label: string; value: string }[] = [
  { label: 'At once', value: '' },
  ...['1m', '5m', '10m', '30m', '2h'].map((value) => ({ label: period(value), value })),
];

/**
 * The sentence of the form: "When the | used space | of | /srv/media | is | above | 90% | for 10 min
 * | send a | warning | to | phone", or "When the | container | shop | is | stopped". A change goes
 * through `withSimple`. Without choices, only what stands behind the condition.
 */
export function sentenceOf(form: RuleForm, scale: Scale): Word[] {
  const { simple, lasting, severity, notify } = form;
  const words: Word[] = [];
  const add = (text: string, part: Part | null = null) => words.push({ text, part });
  if (simple) {
    const { what, which, compare, number } = simple;
    if (what.includes(' ')) {
      const [kind, state] = what.split(' ') as [string, string];
      const name = withoutKind(which.trim());
      // Only what failed can be about any one.
      if (!name && state === 'failed') {
        add('When');
        add('any', 'which');
        add(kind, 'what');
        add('has');
      } else {
        add('When the');
        add(kind, 'what');
        add(name || 'name', 'which');
        add(state === 'failed' ? 'has' : 'is');
      }
      add(state, 'what');
    } else if (asksFailing({ what, compare, limit: limitOf(simple) })) {
      add('When');
      add(which.trim() || 'a disk', 'which');
      add('says that it is failing', 'what');
    } else {
      const { name, any } = WORDS[what]!;
      add('When the');
      add(name, 'what');
      if (any) {
        add('of');
        add(which.trim() || any, 'which');
      }
      add('is');
      add(POSITION[compare], 'compare');
      const isNumber = number.trim() !== '' && Number.isFinite(limitOf(simple));
      add(isNumber ? valueText(what, limitOf(simple), scale) : 'number', 'number');
    }
  }
  add(lastingWords(lasting, simple?.what ?? form.when), 'lasting');
  add(`send ${severity === 'info' ? 'an' : 'a'}`);
  add(severity, 'severity');
  add('to');
  add(notify === null ? 'the usual receivers' : listed(notify) || 'nobody', 'notify');
  return words;
}

/** Whether the graph can show a limit already. */
export const isComplete = ({ simple }: RuleForm): boolean => simple !== null && problemOf(simple) === null;

/** What is behind "More": `A message every hour, nothing left out, the usual text`. */
export function moreLine({ cooldown, except, message }: RuleForm): string {
  const names = except.split('\n').filter((line) => line.trim()).length;
  const typed = cooldown.trim() || '1h';
  const text = period(typed);
  return [
    periodMs(typed) === null ? 'The time between messages is wrong' : `A message every ${{ '1 h': 'hour', '1 day': 'day' }[text] ?? text}`,
    names === 0 ? 'nothing left out' : `${names} left out`,
    message.trim() ? 'an own text' : 'the usual text',
  ].join(', ');
}
