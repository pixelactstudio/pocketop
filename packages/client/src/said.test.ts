import assert from 'node:assert/strict';
import { test } from 'node:test';

import { repeated, saidOf, severalText, thingKey, timesText, unitName } from './said.ts';

test('the number of a run goes, a name after the @ stays', () => {
  assert.equal(unitName('systemd-coredump@12-3456-0.service'), 'systemd-coredump');
  assert.equal(unitName('systemd-coredump@3-9071_9080-0.service'), 'systemd-coredump');
  assert.equal(unitName('postgresql@16-main.service'), 'postgresql@16-main');
  assert.equal(unitName('user@1000.service'), 'user@1000');
  assert.equal(unitName('getty@tty1.service'), 'getty@tty1');
  assert.equal(unitName('nginx'), 'nginx');
});

test('an alert says its thing first', () => {
  assert.deepEqual(saidOf('Service nginx.service: failed'), { thing: 'nginx', what: 'Service failed', line: 'nginx failed' });
  assert.deepEqual(saidOf('Process ffmpeg: 640% CPU'), { thing: 'ffmpeg', what: '640% CPU', line: 'ffmpeg: 640% CPU' });
  assert.deepEqual(saidOf('Disk /srv/media: 91% used, 4 GB free'), {
    thing: 'Disk /srv/media',
    what: '91% used, 4 GB free',
    line: 'Disk /srv/media: 91% used, 4 GB free',
  });
  assert.equal(saidOf('The backup did not run').line, 'The backup did not run');
});

test('the runs of one service are one entry', () => {
  const alert = (rule: string, subject: string) => ({ rule, subject, message: `Service ${subject}: failed` });
  const all = [alert('a', 'dump@1-22-0.service'), alert('a', 'web.service'), alert('b', 'web.service'), alert('a', 'dump@2-33-0.service')];
  assert.deepEqual(repeated(all).map((some) => some.length), [2, 1, 1]);
  assert.equal(repeated(all, ({ subject }) => subject).length, 4);
  assert.equal(timesText(all[0]!.message, 14), 'Failed 14 times');
  assert.equal(timesText('Process db: not running', 2), 'Stopped twice');
  assert.equal(timesText('Memory: 96% used', 3), 'Fired 3 times');
  assert.equal(timesText('Memory: 96% used', 1), 'Fired once');
  // An alert about the whole machine has no subject, and its page finds it again by its key.
  const memory = thingKey({ subject: '', message: 'Memory: 96% used' });
  assert.equal(memory, 'Memory');
  assert.equal(thingKey({ subject: memory, message: '' }), memory);
  // An older agent named no subject, so its events count as the same service as those of a newer one.
  const run = 'Service sync@410-37161-0.service: failed';
  assert.equal(thingKey({ subject: 'Service sync@80-13639-0', message: run }), thingKey({ subject: 'sync@410-37161-0.service', message: run }));
});

test('several things in the same state are counted, values are not', () => {
  assert.equal(severalText('Service nginx.service: failed', 2), '2 services failed');
  assert.equal(severalText('Process db: not running', 3), '3 processes not running');
  assert.equal(severalText('Disk /: 91% used', 2), null);
});
