// What an alert says, in the fewest words: which thing, and what is wrong with it.
import { thingOf } from './events.ts';
import { shortService } from './running.ts';

/** The number that systemd gives each run of a template, such as `@12-3456-0`. Not `@16-main` or `@1000`. */
const RUN = /@(?=[\d_-]{6,}$)\d+[_-][\d_-]+$/;

/** `systemd-coredump` for `systemd-coredump@12-3456-0.service`. Each of its runs is the same thing. */
export const unitName = (name: string): string => shortService(name).replace(RUN, '');

export const capital = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

export type Said = {
  /** `nginx`, `Disk /srv/media`, `Memory`. */
  thing: string;
  /** Below its name: `Service failed`, `91% used`. Empty when a rule has a text of its own. */
  what: string;
  /** Both in one line: `nginx failed`, `Disk /srv/media: 91% used`. */
  line: string;
};

/** Takes the message of an alert apart: `Service nginx.service: failed`, `Disk /srv/media: 91% used`. */
export function saidOf(message: string): Said {
  const whole = thingOf(message);
  const rest = message.slice(whole.length + 2);
  if (!rest) return { thing: message, what: '', line: message };
  const [, kind, name] = /^(Service|Container|Process) (.+)$/.exec(whole) ?? [];
  if (!kind || !name) return { thing: whole, what: capital(rest), line: message };
  const thing = kind === 'Service' ? unitName(name) : name;
  // A state is a word, and a value begins with its number.
  if (!/^[a-z]/.test(rest)) return { thing, what: rest, line: `${thing}: ${rest}` };
  return { thing, what: `${kind} ${rest}`, line: `${thing} ${rest}` };
}

type Alerting = { rule: string; subject: string; message: string };

/**
 * What a rule is about in an alert, the same for each run of a service. It can stand for the subject.
 * Events of an older agent name no subject: what stands for it then is the start of the message, with
 * its kind before the name.
 */
export const thingKey = ({ subject, message }: Omit<Alerting, 'rule'>): string =>
  unitName((subject || thingOf(message)).replace(/^(Service|Container|Process) /, ''));

/** Alerts of one rule about one thing as one entry, in the order in which the first of each stands. */
export function repeated<T extends Alerting>(alerts: readonly T[], also: (alert: T) => string = () => ''): [T, ...T[]][] {
  const found = new Map<string, [T, ...T[]]>();
  for (const alert of alerts) {
    const key = JSON.stringify([also(alert), alert.rule, thingKey(alert)]);
    const before = found.get(key);
    if (before) before.push(alert);
    else found.set(key, [alert]);
  }
  return [...found.values()];
}

/** `Failed 14 times`, or `Fired 14 times` when it is not about a state. */
export function timesText(message: string, times: number): string {
  const state = /^\w+ (failed|stopped|not running)$/.exec(saidOf(message).what)?.[1];
  return `${state === 'failed' ? 'Failed' : state ? 'Stopped' : 'Fired'} ${times === 1 ? 'once' : times === 2 ? 'twice' : `${times} times`}`;
}

/** `2 services failed`. Null when the alert is about a value, which each thing has its own of. */
export function severalText(message: string, count: number): string | null {
  const [, kind, state] = /^(Service|Container|Process) ([a-z].*)$/.exec(saidOf(message).what) ?? [];
  return kind ? `${count} ${kind.toLowerCase()}${kind === 'Process' ? 'es' : 's'} ${state}` : null;
}
