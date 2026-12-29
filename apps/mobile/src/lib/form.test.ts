import assert from 'node:assert/strict';
import { test } from 'node:test';

import { formOf, isShortCover, type Fold } from './form.ts';

const upright = (x: number, height: number, half = false, wide = 0): Fold => ({
  left: x,
  top: 0,
  right: x + wide,
  bottom: height,
  vertical: true,
  half,
});
const across = (y: number, width: number, half: boolean, wide = 0): Fold => ({
  left: 0,
  top: y,
  right: width,
  bottom: y + wide,
  vertical: false,
  half,
});

test('a window with a small side is a phone, also sideways, split and on a cover', () => {
  for (const [width, height] of [
    [411, 914],
    [914, 411],
    [475, 751],
    [752, 400],
    [599, 1200],
  ] as const) {
    assert.equal(formOf(width, height, null).form, 'phone', `${width} by ${height}`);
  }
  assert.equal(formOf(500, 900, across(450, 500, true)).form, 'phone');
});

test('two pages meet at the fold, and without one in the middle', () => {
  assert.deepEqual(formOf(752, 835, upright(376, 835)), { form: 'open', from: 376, to: 376 });
  assert.deepEqual(formOf(700, 900, null), { form: 'open', from: 350, to: 350 });
  // A hinge that hides a strip of the screen.
  assert.deepEqual(formOf(752, 835, upright(362, 835, false, 28)), { form: 'open', from: 362, to: 390 });
});

test('the tabs go to the left from 840 wide', () => {
  assert.equal(formOf(839, 700, null).form, 'open');
  assert.deepEqual(formOf(840, 700, null), { form: 'wide', from: 420, to: 420 });
  assert.deepEqual(formOf(932, 704, upright(466, 704)), { form: 'wide', from: 466, to: 466 });
  // A tablet, upright and sideways.
  assert.equal(formOf(800, 1280, null).form, 'open');
  assert.equal(formOf(1280, 800, null).form, 'wide');
});

test('half folded across is a table, and half folded the other way is not', () => {
  assert.deepEqual(formOf(835, 752, across(376, 835, true)), { form: 'table', from: 376, to: 376 });
  assert.deepEqual(formOf(752, 835, upright(376, 835, true)), { form: 'open', from: 376, to: 376 });
  // Flat, the fold runs across the two pages, so they meet in the middle.
  assert.deepEqual(formOf(835, 752, across(376, 835, false)), { form: 'open', from: 417.5, to: 417.5 });
});

test('a fold near an edge of the window does not squeeze a page', () => {
  assert.deepEqual(formOf(700, 900, upright(100, 900)), { form: 'open', from: 350, to: 350 });
  assert.deepEqual(formOf(835, 752, across(700, 835, true)), { form: 'table', from: 376, to: 376 });
});

test('only a cover screen is short: not a phone, also not sideways or split', () => {
  assert.equal(isShortCover(475, 751), true);
  for (const [width, height] of [
    [411, 914],
    [448, 998],
    [914, 411],
    [411, 450],
    [752, 835],
  ] as const) {
    assert.equal(isShortCover(width, height), false, `${width} by ${height}`);
  }
});
