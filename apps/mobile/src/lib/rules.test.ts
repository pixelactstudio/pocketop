import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { RuleSettings } from '@pocketop/protocol';

import { allowAllCommand, allowCommand } from './admin.ts';
import { EMPTY } from './condition.ts';
import { formOf, isChanged, readable, settingsOf, withSimple } from './rules.ts';

const rule: RuleSettings = {
  name: 'disk full',
  when: 'disk.used_percent > 97  and disk.free_bytes < 2GB',
  severity: 'critical',
  lasting: '1m',
  cooldown: null,
  except: ['/boot', '/mnt/a, b'],
  notify: null,
  message: null,
};

test('a rule survives opening and saving', () => {
  for (const when of [rule.when, 'disk["/home"].used_percent>90%', 'something from later']) {
    for (const notify of [null, [], ['phone']]) {
      const before = { ...rule, when, notify };
      assert.deepEqual(settingsOf(formOf(before)), before);
    }
  }
  assert.equal(formOf(rule).simple, null, 'this one is changed as text');
  assert.equal(isChanged(formOf(rule), formOf(rule)), false);
  assert.equal(isChanged({ ...formOf(rule), lasting: '2m' }, formOf(rule)), true);
  assert.equal(isChanged({ ...formOf(rule), simple: null }, formOf(rule)), false);
});

test('a new rule', () => {
  const form = { ...formOf(null), name: ' backup ', except: '/a\n\n /b ', message: ' ' };
  assert.match(settingsOf({ ...form, name: '' }) as string, /name/);
  assert.match(settingsOf(form) as string, /number/);
  assert.match(settingsOf({ ...form, simple: null }) as string, /condition/);
  const full = { ...form, ...withSimple({ ...EMPTY, number: '80' }) };
  for (const lasting of ['5', 'soon', '-5m', '5 minutes']) {
    assert.match(settingsOf({ ...full, lasting }) as string, /no time/);
  }
  assert.deepEqual(settingsOf({ ...full, cooldown: '1.5h' }), {
    name: 'backup',
    when: 'disk.used_percent > 80',
    severity: 'warning',
    lasting: '5m',
    cooldown: '1.5h',
    except: ['/a', '/b'],
    notify: null,
    message: null,
  });
});

test('a condition that was text is sent as it was', () => {
  const when = 'disk.used_percent > 97\n  and disk.free_bytes < 2GB ';
  const before = { ...rule, when };
  const other = { ...formOf(before), lasting: '2m' };
  assert.equal((settingsOf(other, when) as RuleSettings).when, when);
  assert.equal((settingsOf({ ...other, when: 'cpu.load > 1\nand cpu.load < 9' }, when) as RuleSettings).when, 'cpu.load > 1 and cpu.load < 9');
});

test('names the place of a mistake', () => {
  const problem = 'expected a number\n    temperature["é"].celsius > hot\n    ' + ' '.repeat(27) + '^^^';
  assert.equal(readable(problem), 'expected a number (at “hot”)');
  assert.equal(readable('such as `x`\n    a >\n       ^'), 'such as `x`');
  assert.equal(readable('no answer\nfrom the server\nat all'), 'no answer\nfrom the server\nat all');
});

test('a command for one permission repeats the others', () => {
  const has = { kill: true, services: false, alerts: false, logs: false, settings: false };
  assert.equal(allowCommand('d1', has, 'alerts'), 'pocketop devices allow d1 --kill --alerts');
  assert.equal(
    allowCommand('d1', { ...has, alerts: true }, 'services'),
    'pocketop devices allow d1 --kill --services --alerts',
  );
  assert.equal(allowCommand('d1', has, 'logs'), 'pocketop devices allow d1 --kill --logs');
  assert.equal(allowAllCommand('d1', 1), 'pocketop devices allow d1 --kill --services --alerts');
  assert.match(allowAllCommand('d1', 2), /--alerts --logs --settings$/);
});
