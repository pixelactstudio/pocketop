import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { AlertRule } from '@pocketop/protocol';

import { aboutDisk, aboutProgram, aboutService, filledIn, partsOf, ruleFor } from './alert-me.ts';
import { settingsOf } from './rules.ts';

const rule = (name: string, when: string, parts: Partial<AlertRule> = {}, except: string[] = []): AlertRule => ({
  on: true,
  source: 'own',
  goesTo: [],
  ...parts,
  settings: { name, when, severity: 'warning', lasting: null, cooldown: null, except, notify: null, message: null },
});
/** The rule that a wish leads to, through the address of the page. */
const made = (wish: { simple: Parameters<typeof partsOf>[0] }) => settingsOf(filledIn(partsOf(wish.simple))!);

test('fills in a rule about a disk, above what is used now', () => {
  const limits = [42, 89.5, 91, 97.5, 100].map((used) => aboutDisk('/srv', used)[0]!.simple.number);
  assert.deepEqual(limits, ['90', '95', '95', '99', '99']);
  assert.deepEqual(made(aboutDisk('/srv/media', 91)[0]!), {
    name: '/srv/media fuller than 95%',
    when: 'disk.used_percent["/srv/media"] > 95',
    severity: 'warning',
    lasting: '10m',
    cooldown: null,
    except: [],
    notify: null,
    message: null,
  });
});

test('fills in rules about a program and a service', () => {
  const [stops, memory, cpu] = aboutProgram('ffmpeg', { cpu: 610, memory: 3.9 * 1024 ** 3 }, { threads: 32 });
  const whens = [stops, memory, cpu].map((wish) => (made(wish!) as { when: string }).when);
  assert.deepEqual(whens, [
    'process["ffmpeg"] stopped',
    'process.memory_bytes["ffmpeg"] > 6GB',
    'process.cpu_percent["ffmpeg"] > 1000',
  ]);
  assert.deepEqual([memory!.second, cpu!.second], ['Now 3.9 GB', 'Now 6.1 cores']);
  assert.equal(aboutProgram('ffmpeg')[1]!.second, 'Each of its processes by itself');
  // Not more than there is, and never below one.
  const small = aboutProgram('x', { cpu: 390, memory: 900 * 1024 ** 2 }, { threads: 4, memory: 1024 ** 3 });
  assert.deepEqual(small.slice(1).map(({ simple }) => simple.number + simple.unit), ['922MB', '300']);
  assert.equal(aboutProgram('x', { cpu: 0 }, { threads: 1 })[2]!.simple.number, '100');
  assert.deepEqual(aboutService('nginx.service').map((wish) => (made(wish) as { name: string }).name), ['service nginx failed', 'service nginx stopped']);
  assert.equal((made(aboutService('a'.repeat(90))[0]!) as { name: string }).name.length, 60);
});

test('finds the rule that is there already', () => {
  const [disk] = aboutDisk('/srv', 50);
  const [fails, stops] = aboutService('nginx.service');
  const rules = [
    rule('disk almost full', 'disk.used_percent > 90 and disk.free_bytes < 10GB'),
    rule('service failed', 'service failed', {}, ['cups.service']),
    rule('srv', 'disk.free_bytes["/srv/"] < 50GB', { on: false }),
  ];
  assert.equal(ruleFor(rules, disk!.simple)?.settings.name, 'srv', 'also when it is off');
  assert.equal(ruleFor(rules.slice(0, 1), disk!.simple), null, 'one about every disk has another limit');
  assert.equal(ruleFor(rules, fails!.simple)?.settings.name, 'service failed');
  assert.equal(ruleFor(rules, stops!.simple), null);
  assert.equal(ruleFor(rules, aboutService('cups')[0]!.simple), null, 'the rule leaves it out');
  assert.equal(ruleFor([{ ...rules[1]!, on: false }], fails!.simple), null);
  assert.equal(ruleFor([...rules, rule('web', 'service["nginx"] failed')], fails!.simple)?.settings.name, 'web');
});

test('an address with anything else fills in nothing', () => {
  for (const parts of [{}, { what: 'disk.used_percent' }, { what: 'x', which: 'y' }, { what: 'disk.used_percent', which: '/', number: 'x' }, { what: 'process.memory_bytes', which: 'x', number: '1', unit: 'XB' }]) {
    assert.equal(filledIn(parts), null, JSON.stringify(parts));
  }
});
