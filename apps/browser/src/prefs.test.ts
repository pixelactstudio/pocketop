import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

import { priceFrom, scaleOf, themeOf } from './prefs.ts';

test('takes anything that stands in the storage', () => {
  assert.deepEqual(['dark', 'light', 'system', 'pink', null].map(themeOf), ['dark', 'light', 'system', 'system', 'system']);
  assert.deepEqual(['F', 'C', 'K', null].map(scaleOf), ['F', 'C', 'C', 'C']);
  assert.deepEqual(priceFrom('{"text":"0.30","currency":"$"}'), { text: '0.30', currency: '$' });
  for (const wrong of [null, '', 'null', '7', '{', '{"text":3,"currency":"?"}']) {
    assert.deepEqual(priceFrom(wrong), { text: '', currency: '€' }, String(wrong));
  }
});

/** What `public/theme.js` does before anything is drawn. */
function themeAtStart(getItem: (key: string) => string | null) {
  const dataset: { theme?: string } = {};
  const said: (() => void)[] = [];
  runInNewContext(readFileSync(new URL('../public/theme.js', import.meta.url), 'utf8'), {
    document: { documentElement: { dataset } },
    localStorage: { getItem },
    addEventListener: (_: string, listener: () => void) => said.push(listener),
  });
  return dataset.theme;
}

test('sets the theme before the page is drawn, also without storage', () => {
  assert.equal(themeAtStart((key) => (key === 'pocketop-theme' ? 'light' : null)), 'light');
  assert.equal(themeAtStart(() => null), 'system');
  assert.equal(
    themeAtStart(() => {
      throw new Error('no storage');
    }),
    undefined,
  );
});
