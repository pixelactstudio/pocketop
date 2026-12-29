import assert from 'node:assert/strict';
import { test } from 'node:test';
import { date } from '@pocketop/client/format.ts';

import { checkSeen, hasNews, NEWS, timeOf } from './news.ts';

const news = [
  { day: '2027-01-03', items: [] },
  { day: '2026-12-28', items: [] },
];

test('shows the news once after an update, and never to somebody new', () => {
  assert.ok(hasNews(null, true, news), 'from a version that had no news');
  assert.ok(hasNews('2026-12-28', true, news));
  assert.ok(!hasNews('2027-01-03', true, news));
  assert.ok(!hasNews(null, false, news));
  assert.ok(!hasNews(null, true, []));
  assert.deepEqual(['2026-12-28', 'x', 5, null].map(checkSeen), ['2026-12-28', null, null, null]);
});

test('the newest stands first, each on a real day', () => {
  const days = NEWS.map(({ day }) => day);
  assert.deepEqual(days, [...new Set(days)].sort().reverse());
  for (const { day, items } of NEWS) {
    assert.equal(checkSeen(day), day);
    assert.ok(date(timeOf(day)).startsWith(`${Number(day.slice(8))} `));
    assert.ok(items.length > 0);
  }
});
