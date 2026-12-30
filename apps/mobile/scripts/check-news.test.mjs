import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { missing } from './check-news.mjs';

const NEWS = 'apps/mobile/src/lib/news.ts';
const says = (change) =>
  missing({ title: 'feat(mobile): x', body: '', files: ['apps/mobile/src/a.ts'], after: '0.2.0', version: '0.2.0', ...change });

test('something new in the app needs its news', () => {
  assert.match(says({}), /not apps\/mobile/);
  assert.match(says({ title: 'feat: x' }), /not apps\/mobile/, 'also when the title does not name the app');
  assert.match(says({ title: 'feat(mobile)!: x' }), /not apps\/mobile/);
  assert.equal(says({ files: ['apps/mobile/src/a.ts', NEWS] }), null);
  assert.match(says({ files: ['apps/mobile/src/a.ts', NEWS], version: '0.3.0' }), /after: '0\.3\.0'/);
});

test('everything else does not', () => {
  assert.equal(says({ title: 'fix(mobile): x' }), null);
  assert.equal(says({ files: ['apps/agent/crates/core/src/cpu.rs', 'apps/mobile/README.md', 'apps/mobile/src/a.test.ts', ''] }), null);
});

test('a reason is enough, but only a real one', () => {
  assert.equal(says({ body: 'Text\r\n\r\nNo news: only for developers\r\n' }), null);
  assert.ok(says({ body: 'No news:' }));
  const template = readFileSync(new URL('../../../.github/pull_request_template.md', import.meta.url), 'utf8');
  assert.match(template, /No news: /);
  assert.ok(says({ body: template }), 'the template only explains it');
});
