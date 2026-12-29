import assert from 'node:assert/strict';
import { test } from 'node:test';
import { listed, logoNames, markOf, SIGN_OF } from '@pocketop/client/kinds.ts';

import { ICONS } from '../ui/icons.ts';
import { logoPath } from '../ui/logos.ts';
import { plainPath, widgetMark } from './marks.ts';

test('every name of the table leads to a logo or to a sign that exists', () => {
  for (const name of listed()) {
    const token = markOf(name);
    if (token.startsWith('.')) assert.ok(token.slice(1) in SIGN_OF, `${name}: ${token}`);
    else assert.ok(token === 'pocketop' || logoPath(token), `${name}: ${token}`);
  }
  for (const slug of logoNames()) assert.ok(logoPath(slug), slug);
  for (const icon of Object.values(SIGN_OF)) assert.ok(ICONS[icon], icon);
});

test('writes every logo and sign so that Android can read it', () => {
  const takes: Record<string, number> = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 };
  const all = [...logoNames().map((name) => [name, logoPath(name)!]), ...Object.values(SIGN_OF).map((name) => [name, ICONS[name]])];
  assert.ok(all.length > 100);
  for (const [name, path] of all as [string, string][]) {
    const plain = plainPath(path);
    assert.ok(plain, name);
    assert.equal(plainPath(plain), plain, name);
    for (const [, command, rest] of plain.matchAll(/([a-z])([^a-z]*)/gi)) {
      const numbers = rest!.trim() === '' ? [] : rest!.trim().split(' ');
      const most = takes[command!.toLowerCase()]!;
      assert.ok(numbers.every((number) => Number.isFinite(Number(number))), name);
      assert.ok(most === 0 ? numbers.length === 0 : numbers.length > 0 && numbers.length % most === 0, `${name} ${command}`);
      if (most === 7) assert.ok(numbers.every((number, index) => ![3, 4].includes(index % 7) || /^[01]$/.test(number)), name);
    }
  }
});

test('takes the numbers of a path apart', () => {
  assert.equal(plainPath('M1.5.5-2-.3a1 1 0 012.6.8z'), 'M 1.5 .5 -2 -.3 a 1 1 0 0 1 2.6 .8 z');
  assert.equal(plainPath('m1,2 l3 4\n5 6'), 'm 1 2 l 3 4 5 6');
  for (const wrong of ['', '1 2', 'M1', 'M1 2 3', 'M1 2x', 'a1 1 0 2 1 3 4', 'M1 2 z3']) assert.equal(plainPath(wrong), null, wrong);
});

test('knows a logo, and has a sign for all others', () => {
  assert.deepEqual(widgetMark('postgres', null, 'program'), { path: plainPath(logoPath('postgresql')!), filled: true });
  const unknown = widgetMark('zzyzx', null, 'service')!;
  assert.deepEqual(unknown, { path: plainPath(ICONS.service), filled: false });
  assert.equal(widgetMark('pocketop', null, 'program')!.filled, false);
});
