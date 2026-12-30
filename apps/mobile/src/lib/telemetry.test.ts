import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  allowed,
  checkConsent,
  choose,
  filtered,
  isDue,
  phoneSends,
  regionFrom,
  screenName,
  scrub,
  sheetFor,
  switches,
} from './telemetry.ts';

const NOW = Date.parse('2026-12-27T12:00:00Z');
const DAY = 86_400_000;
const BOTH = { usage: true, crashes: true };
const NONE = { usage: false, crashes: false };

const fresh = checkConsent(null);
const free = { ...fresh, asks: false, country: 'US', checked: NOW };
const asking = { ...fresh, asks: true, country: 'DE', checked: NOW };

test('nothing is sent before the server has said where the phone is', () => {
  assert.deepEqual(switches(fresh), NONE);
  assert.deepEqual(allowed(fresh, NOW), NONE);
  assert.equal(sheetFor(fresh), null);
  assert.equal(isDue(fresh, NOW), true);
  assert.equal(phoneSends(fresh), 'Off');
});

test('where nobody has to be asked, it is on and the notice says so once', () => {
  assert.deepEqual(allowed(free, NOW), BOTH);
  assert.equal(sheetFor(free), 'notice');
  assert.equal(sheetFor({ ...free, told: true }), null);
  assert.equal(isDue(free, NOW), false);
});

test('without a choice, the answer counts for a day, because people travel', () => {
  assert.deepEqual(allowed(free, NOW + DAY - 1), BOTH);
  assert.deepEqual(allowed(free, NOW + DAY), NONE);
  assert.equal(isDue(free, NOW + DAY), true);
  // Seeing the notice is not a choice.
  assert.deepEqual(switches({ ...free, told: true, asks: true }), NONE);
});

test('where one has to be asked, nothing is sent before', () => {
  assert.deepEqual(allowed(asking, NOW), NONE);
  assert.equal(sheetFor(asking), 'question');
  assert.equal(phoneSends(asking), 'Not decided yet');
});

test('closing the question is no consent, but it does not come back', () => {
  const closed = checkConsent(JSON.parse(JSON.stringify({ ...asking, asked: true })));
  assert.equal(sheetFor(closed), null);
  assert.deepEqual(allowed(closed, NOW), NONE);
  assert.equal(phoneSends(closed), 'Not decided yet');
  assert.equal(sheetFor({ ...closed, asks: false }), 'notice', 'elsewhere it is on, so the notice still comes');
});

test('a choice stays, and with both off nothing is asked anywhere', () => {
  const yes = choose(asking, BOTH);
  assert.deepEqual(allowed(yes, NOW + 10 * DAY), BOTH);
  assert.equal(sheetFor(yes), null);
  assert.equal(isDue(yes, NOW + DAY), true, 'the country of who sends stays up to date');
  const no = choose(free, NONE);
  assert.deepEqual(allowed(no, NOW), NONE);
  assert.equal(isDue(no, NOW + 10 * DAY), false);
  assert.equal(phoneSends(no), 'Off');
});

test('turning one switch leaves the other', () => {
  assert.deepEqual(switches(choose(free, { usage: false })), { usage: false, crashes: true });
  assert.deepEqual(switches(choose(asking, { crashes: true })), { usage: false, crashes: true });
  assert.equal(phoneSends(choose(asking, { crashes: true })), 'Crash reports');
});

test('reads the answer about the region', () => {
  assert.deepEqual(regionFrom({ country: 'DE', asks: true }), { country: 'DE', asks: true });
  assert.deepEqual(regionFrom({ country: null, asks: true }), { country: null, asks: true });
  assert.deepEqual(regionFrom({ country: 'Berlin', asks: false }), { country: null, asks: false });
  assert.equal(regionFrom({ country: 'US' }), null);
  assert.equal(regionFrom(null), null);
});

test('a screen is named by its route, without the groups', () => {
  assert.equal(screenName([]), 'index');
  assert.equal(screenName(['machine', '[id]', '(tabs)']), 'machine/[id]');
  assert.equal(screenName(['machine', '[id]', 'cpu']), 'machine/[id]/cpu');
});

const common = {
  program: 'app',
  os: 'Android',
  os_version: '16',
  phone_model: 'Pixel 9',
  version: '0.1.0',
  theme: 'dark',
  machines: 2,
  country: 'US',
};
const MARKS = { $process_person_profile: false, $geoip_disable: true };
const send = (event: string, properties: Record<string, unknown> = {}, may = BOTH) =>
  filtered({ event, properties }, may, common, ['atlas'])?.properties;

test('only the events and properties of the list get through', () => {
  const { program: _, ...usage } = common;
  const added = { $session_id: 's', $locale: 'de-DE', $device_name: "Anna's phone", $ip: '1.2.3.4' };
  assert.deepEqual(send('screen', { screen: 'index', ...added }), { screen: 'index', ...usage, ...MARKS });
  assert.deepEqual(send('action', { action: 'kill' }), { action: 'kill', ...usage, ...MARKS });
  for (const event of ['Application Opened', '$identify', '$autocapture', '$snapshot', '$pageview']) {
    assert.equal(send(event), undefined, event);
  }
  const person = filtered({ event: 'app opened', $set: { name: 'x' }, $set_once: { a: 1 } }, BOTH, common, []);
  assert.deepEqual([person!.$set, person!.$set_once], [undefined, undefined]);
});

test('each switch covers its own events', () => {
  assert.equal(send('screen', {}, { usage: false, crashes: true }), undefined);
  assert.equal(send('$exception', {}, { usage: true, crashes: false }), undefined);
});

test('a crash report goes without private things', () => {
  const frame = {
    platform: 'hermes',
    function: 'open',
    filename: '/data/user/0/app.pocketop/files/index.android.bundle',
    lineno: 1,
    colno: 2,
    in_app: true,
    chunk_id: 'c',
    vars: { password: 'x' },
  };
  const properties = send(
    '$exception',
    {
      $exception_level: 'fatal',
      $exception_list: [
        {
          type: 'Error',
          value: 'atlas did not answer',
          mechanism: { type: 'onuncaughtexception', handled: false },
          stacktrace: { type: 'raw', frames: [frame] },
        },
        { type: 'MachineSaid', value: 'No process nginx' },
      ],
      $exception_steps: [{ message: 'atlas' }],
    },
    { usage: false, crashes: true },
  )!;
  assert.deepEqual(Object.keys(properties).sort(), [
    '$exception_level',
    '$exception_list',
    '$geoip_disable',
    '$process_person_profile',
    'country',
    'os',
    'os_version',
    'program',
    'version',
  ]);
  const [first, second] = properties.$exception_list as {
    value: string;
    stacktrace?: { frames: Record<string, unknown>[] };
  }[];
  assert.equal(first!.value, '<name> did not answer');
  const { vars: _, filename: _path, ...kept } = frame;
  assert.deepEqual(first!.stacktrace!.frames, [{ ...kept, filename: 'index.android.bundle' }]);
  assert.equal(second!.value, '');
});

test('takes private things out of the text of an error', () => {
  const clean = (text: string) => scrub(text, ['atlas', 'Home Server', 'box 7']);
  assert.equal(clean("Cannot read property 'token' of undefined"), 'Cannot read property … of undefined');
  assert.equal(clean('No "nginx.service" and `ollama serve` there'), 'No … and … there');
  assert.equal(clean('It’s “secret” and ‘secret’'), 'It’s … and …');
  assert.equal(clean("can't find the user's 'secret'"), "can't find the user's …");
  assert.equal(clean('Unexpected token "secret'), 'Unexpected token …');
  assert.equal(clean("Unexpected 'secret"), 'Unexpected …');
  assert.equal(clean('open /home/anna/keys.txt failed'), 'open <path>');
  assert.equal(clean('open /home/anna/My Plans/tax 2026.pdf: denied'), 'open <path>: denied');
  assert.equal(clean('open C:\\Users\\anna\\key and ./notes/a.txt'), 'open <path>');
  assert.equal(clean('GET https://10.0.0.1:7677/a?token=1 failed'), 'GET <url> failed');
  assert.equal(clean('Mail anna@example.org now'), 'Mail <email> now');
  assert.equal(clean('to 192.168.1.20:7677 and fe80::1%wlan0 and 2001:db8:0:0:0:0:0:1'), 'to <address> and <address> and <address>');
  assert.equal(clean('Atlas, home server and box 7 are away'), '<name>, <name> and <name> are away');
  assert.equal(clean('to nas.tail1234.ts.net or my-box.local'), 'to <name> or <name>');
  assert.equal(clean("left 'over\ntwo lines' here"), 'left … here');
  assert.equal(clean('atlases stay'), 'atlases stay');
  assert.equal(clean('TypeError: undefined is not a function'), 'TypeError: undefined is not a function');
  assert.equal(clean('x'.repeat(5000)).length, 500);
});
