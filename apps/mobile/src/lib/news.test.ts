import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { test } from 'node:test';
import { date } from '@pocketop/client/format.ts';

import { checkSeen, hasNews, NEWS, newsPage, slidesOf, timeOf } from './news.ts';

const news = [
  { day: '2027-01-03', after: '0.3.0', items: [] },
  { day: '2026-12-28', after: '0.2.0', items: [] },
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

test('one entry for each release', () => {
  const versions = NEWS.map(({ after }) => after);
  assert.deepEqual(versions, [...new Set(versions)], 'add to the newest entry instead');
});

test('only the newest entry has pictures, three at most, and none is left over', () => {
  const [newest, ...older] = NEWS;
  const pictures = slidesOf(newest!).map(({ picture }) => picture);
  assert.ok(pictures.length <= 3);
  assert.deepEqual(older.flatMap(slidesOf), []);
  const files = readdirSync(new URL('../ui/news/', import.meta.url)).filter((file) => file !== 'index.ts');
  assert.deepEqual(files.sort(), pictures.map((picture) => `${picture}.tsx`).sort());
  assert.equal(newsPage([{ ...newest!, items: [] }]), '/settings/news');
});

test('the words fit below a picture', () => {
  for (const { title, second } of slidesOf(NEWS[0]!)) {
    assert.ok(title.length <= 40, title);
    assert.ok(second.length <= 60, second);
    assert.doesNotMatch(title + second, /\.$/, 'the page adds the full stop');
  }
});
