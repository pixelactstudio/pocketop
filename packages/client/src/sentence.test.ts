import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { AlertRule, RuleSettings } from '@pocketop/protocol';

import { EMPTY, watch } from './condition.ts';
import { formOf, withSimple } from './rules.ts';
import { limitText, moreLine, nameOf, nowText, ruleLine, ruleSentence, ruleShort, sentenceOf } from './sentence.ts';

const NOW = new Date(2026, 11, 23, 8, 14).getTime();

const rule = (when: string, settings: Partial<RuleSettings> = {}, parts: Partial<AlertRule> = {}): AlertRule => ({
  settings: {
    name: 'a',
    when,
    severity: 'warning',
    lasting: null,
    cooldown: null,
    except: [],
    notify: null,
    message: null,
    ...settings,
  },
  source: 'preset',
  on: true,
  goesTo: ['phone', 'family'],
  ...parts,
});

test('a rule as one line', () => {
  for (const [when, lasting, line] of [
    ['disk.used_percent > 90 and disk.free_bytes < 10GB', '10m', 'Above 90%, below 10 GB free, for 10 min'],
    ['temperature.celsius > 97 and temperature.celsius < 120', '15m', 'Above 97 °C, for 15 min'],
    ['service failed', '5m', 'Any service, for 5 min'],
    ['process.cpu_percent > 300', '4h', 'Above 3 cores, for 4 h'],
    ['process.memory_percent > 50 and memory.used_percent > 90', '15m', 'Above 50%, when 90% is in use, for 15 min'],
    ['battery.percent < 10 and battery.discharging > 0', '2m', 'Below 10%, while it runs down, for 2 min'],
    ['disk.used_percent["/srv/media"] > 90', null, '/srv/media above 90%'],
    ['disk.failing > 0', '1m', 'Says that it is failing, for 1 min'],
    ['disk.wear_percent > 90', null, 'Above 90% worn'],
    ['service["nginx.service"] stopped', '1m', 'nginx stopped, for 1 min'],
    ['container["shop"] stopped', null, 'shop stopped'],
    ['something from later', '1m', 'something from later, for 1 min'],
  ] as const) {
    assert.equal(ruleLine(rule(when, { lasting }), null, NOW, 'C'), line);
  }
  const alert = { rule: 'a', subject: '/', severity: 'warning' as const, message: '', since: NOW - 60_000 };
  assert.equal(
    ruleLine(rule('gpu.celsius > 95', { lasting: '1m' }, { source: 'changed' }), alert, NOW, 'F'),
    'Above 203 °F, since 08:13, changed',
  );
});

test('a rule as a sentence', () => {
  assert.equal(
    ruleSentence(rule('disk.failing > 0', { lasting: '1m', severity: 'critical' }), 'C'),
    'When a disk says that it is failing for 1 min, send a critical message to phone and family.',
  );
  const full = rule('disk.used_percent > 97 and disk.free_bytes < 2GB', { lasting: '1m', severity: 'critical' }, { goesTo: ['phone'] });
  assert.equal(
    ruleSentence(full, 'C'),
    'When a disk is above 97% and has less than 2 GB free for 1 min, send a critical message to phone.',
  );
  assert.equal(
    ruleSentence(rule('process.cpu_percent > 300', { lasting: '4h', severity: 'info' }), 'C'),
    'When a process uses more than 300% of one core for 4 h, send an info message to phone and family.',
  );
  assert.equal(
    ruleSentence(rule('process.memory_percent > 50 and memory.used_percent > 90', {}, { goesTo: [] }), 'C'),
    'When a process uses more than 50% of the memory and the used memory is above 90%, show a warning alert, and send no message.',
  );
  assert.equal(ruleSentence(rule('cpu.load > 1 or cpu.load < 0'), 'C'), null);
});

test('the words of a form', () => {
  const words = (form: ReturnType<typeof formOf>) => sentenceOf(form, 'C').map(({ text }) => text).join(' ');
  const media = formOf(rule('disk.used_percent["/srv/media"] > 90', { notify: ['phone', 'family'] }).settings);
  assert.equal(
    words(media),
    'When the used space of /srv/media is above 90% even for a moment send a warning to phone and family',
  );
  const fresh = { ...formOf(null), ...withSimple({ ...EMPTY, what: 'cpu.used_percent' }), lasting: '10m' };
  assert.equal(words(fresh), 'When the CPU use is above number for 10 min send a warning to the usual receivers');
  assert.equal(
    words(formOf(rule('service["nginx"] stopped', { severity: 'info', notify: [] }).settings)),
    'When the service nginx is stopped for 1 min send an info to nobody',
  );
  assert.equal(
    words(formOf(rule('service failed', { lasting: '5m' }).settings)),
    'When any service has failed for 5 min send a warning to the usual receivers',
  );
  const failing = 'When a disk says that it is failing for 1 min send a critical to the usual receivers';
  assert.equal(words(formOf(rule('disk.failing > 0', { lasting: '1m', severity: 'critical' }).settings)), failing);
  const chosen = withSimple(watch({ ...EMPTY, compare: '<', number: '5' }, 'disk.failing'));
  assert.equal(chosen.when, 'disk.failing > 0');
  assert.equal(words({ ...formOf(null), ...chosen, lasting: '1m', severity: 'critical' }), failing);
  assert.equal(
    words(formOf(rule('disk.failing < 1', { lasting: '1m' }).settings)),
    'When the failing, 1 or 0, of a disk is below 1 for 1 min send a warning to the usual receivers',
  );
  const text = formOf(rule('temperature.celsius > 97 and temperature.celsius < 120', { lasting: '15m' }).settings);
  assert.equal(words(text), 'for 15 min send a warning to the usual receivers');
});

test('what stands out in a sentence', () => {
  const full = rule('disk.free_bytes < 2GB', { severity: 'critical' }, { goesTo: ['phone'] });
  assert.equal(
    ruleSentence(full, 'C', (text) => `[${text}]`),
    'When a disk has [less than 2 GB] free, send a [critical] message to [phone].',
  );
});

test('the rule as a fact of an alert', () => {
  for (const [when, name, lasting, short] of [
    ['disk.used_percent["/srv/media"] > 90', 'media disk', null, 'media disk, above 90%'],
    ['service["nginx"] stopped', 'nginx down', '1m', 'nginx stopped, for 1 min'],
    ['service failed', 'service failed', '5m', 'service failed, for 5 min'],
    ['something later', 'x', null, 'x'],
  ] as const) {
    assert.equal(ruleShort(rule(when, { name, lasting }, { source: 'changed' }), 'C'), short);
  }
});

test('small texts', () => {
  assert.equal(limitText({ what: 'disk.free_bytes', compare: '<', limit: 10 * 1024 ** 3 }, '10m', 'C'), 'limit 10 GB for 10 min');
  assert.equal(nowText('disk.used_percent', 91.9, 'C'), '91%');
  assert.equal(nowText('disk.free_bytes', 512 * 1024 ** 3, 'C'), '512 GB free');
  assert.equal(nameOf('disk.free_bytes'), 'Free space');
  assert.equal(moreLine(formOf(null)), 'A message every hour, nothing left out, the usual text');
  assert.equal(
    moreLine({ ...formOf(null), cooldown: '6h', except: '/a\n\n/b', message: 'x' }),
    'A message every 6 h, 2 left out, an own text',
  );
  assert.match(moreLine({ ...formOf(null), cooldown: 'soon' }), /^The time between messages is wrong,/);
});
