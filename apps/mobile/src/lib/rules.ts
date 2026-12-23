// What a form for an alert rule holds, and the rule that comes out of it.
import type { AlertRule, RuleSettings } from '@pocketop/protocol';

import { EMPTY, parse, problemOf, write, type Simple } from './condition.ts';

export type RuleForm = {
  name: string;
  /** What is sent. Stays as it came until somebody changes the condition. */
  when: string;
  /** The condition in parts, or null while it is edited as text. */
  simple: Simple | null;
  severity: RuleSettings['severity'];
  lasting: string;
  cooldown: string;
  /** Null when the config file decides. */
  notify: string[] | null;
  /** One name per line. */
  except: string;
  message: string;
};

export function formOf(rule: RuleSettings | null): RuleForm {
  if (!rule) {
    return {
      name: '',
      when: '',
      simple: EMPTY,
      severity: 'warning',
      lasting: '5m',
      cooldown: '',
      notify: null,
      except: '',
      message: '',
    };
  }
  return {
    name: rule.name,
    when: rule.when,
    simple: parse(rule.when),
    severity: rule.severity,
    lasting: rule.lasting ?? '',
    cooldown: rule.cooldown ?? '',
    notify: rule.notify,
    except: rule.except.join('\n'),
    message: rule.message ?? '',
  };
}

/** The condition after a change of its parts. */
export function withSimple(simple: Simple): Pick<RuleForm, 'when' | 'simple'> {
  return { simple, when: write(simple) };
}

export function isChanged(form: RuleForm, before: RuleForm): boolean {
  // `simple` only says how the condition is shown.
  const content = ({ simple: _, ...rest }: RuleForm) => JSON.stringify(rest);
  return content(form) !== content(before);
}

const PERIOD = /^\d+(\.\d+)?\s*(ms|s|m|h|d|y)$/;

/** A string says what is wrong. */
export function settingsOf(form: RuleForm): RuleSettings | string {
  const name = form.name.trim();
  const when = form.when.replace(/[\r\n]+/g, ' ').trim();
  const [lasting, cooldown] = [form.lasting.trim(), form.cooldown.trim()];
  if (!name) return 'The rule needs a name.';
  const problem = form.simple ? problemOf(form.simple) : when ? null : 'The rule needs a condition.';
  if (problem) return problem;
  for (const period of [lasting, cooldown]) {
    if (period && !PERIOD.test(period)) return `“${period}” is no time. Write it like 30s, 5m, 2h or 1d.`;
  }
  return {
    name,
    when,
    severity: form.severity,
    lasting: lasting || null,
    cooldown: cooldown || null,
    except: form.except
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean),
    notify: form.notify,
    message: form.message.trim() || null,
  };
}

const SOURCES: Record<string, string> = {
  preset: 'From Pocketop',
  changed: 'From Pocketop, changed',
  own: 'Own rule',
  file: 'In the config file',
};

export function describe({ on, source, goesTo }: AlertRule): string {
  const to = goesTo.length > 0 ? `Goes to ${goesTo.join(', ')}` : 'Goes to nobody';
  return [on ? 'On' : 'Off', SOURCES[source] ?? source, to].join(' · ');
}

/**
 * The agent repeats a wrong condition and marks the place with `^` in the line below. That only
 * lines up in a terminal, so this names the place instead.
 */
export function readable(problem: string): string {
  const [says = '', condition = '', marks = ''] = problem.split('\n');
  if (!/^\s*\^+$/.test(marks)) return problem;
  const place = [...condition].slice(marks.indexOf('^'), marks.length).join('').trim();
  return place ? `${says} (at “${place}”)` : says;
}
