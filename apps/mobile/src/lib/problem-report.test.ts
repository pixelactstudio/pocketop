import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { issueLink, servicesOf } from './problem-report.ts';

const machines = [
  { system: 'Ubuntu 26.04 LTS', version: '0.2.0' },
  { system: 'My secret box', version: '0.1.1' },
  { system: 'Debian 13', version: '0.2.0' },
  { system: 'Windows 11', version: '0.2.0-nightly.20261228.41' },
  { system: 'macOS 26', version: '10.0.0.7 is my address' },
];

test('only versions and kinds of systems go into the issue', () => {
  assert.deepEqual(servicesOf(machines), [
    ['Linux', '0.2.0 and 0.1.1'],
    ['Windows', '0.2.0-nightly.20261228.41'],
    ['macOS', 'another version'],
  ]);
  const link = decodeURIComponent(issueLink({ app: '0.2.0', android: 'Android 16', machines }));
  assert.doesNotMatch(link, /secret|address|Ubuntu/);
  assert.match(link, /phone=Android 16, Pocketop 0\.2\.0&report=Service on Linux: 0\.2\.0 and 0\.1\.1\nService on Windows/);
  assert.ok(!issueLink({ app: '0.2.0', android: 'Android 16', machines: [] }).includes('report='));
});

test('the form on GitHub has these fields', () => {
  const form = readFileSync(new URL('../../../../.github/ISSUE_TEMPLATE/bug.yml', import.meta.url), 'utf8');
  for (const part of ['id: where', '- Android app', 'id: phone', 'id: report']) assert.ok(form.includes(part), part);
});
