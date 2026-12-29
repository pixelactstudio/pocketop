import assert from 'node:assert/strict';
import { test } from 'node:test';

import { textLeft, treeBoxes } from './tree.ts';

test('the lines of the levels above pass the whole height, left of the words', () => {
  // Level 3, below two that have one more each.
  const boxes = treeBoxes({ level: 3, more: false, through: 0b11 }, 'grey');
  assert.deepEqual(
    boxes.map(({ key, style }) => [key, style.left + 0.75, style.bottom]),
    [['on 1', 36, 0], ['on 2', 76, 0], ['own 3', 104, '50%']],
  );
  for (const { style } of boxes) assert.ok(style.left + style.width < textLeft(3) - 12);
});

test('a turn that another row follows goes on below', () => {
  assert.deepEqual(
    treeBoxes({ level: 1, more: true, through: 0 }, 'grey').map((box) => box.key),
    ['on 1', 'own 1'],
  );
});

test('the line of a level stands below the words of the level above', () => {
  for (let level = 2; level <= 4; level++) {
    const [turn] = treeBoxes({ level, more: false, through: 0 }, 'grey');
    assert.equal(turn!.style.left + 0.75, textLeft(level - 1) + 8);
    assert.ok(turn!.style.left + turn!.style.width < textLeft(level));
  }
});

test('a row deeper than the lines has none of its own, and stands further in', () => {
  assert.deepEqual(
    treeBoxes({ level: 6, more: true, through: 0b11001 }, 'grey').map((box) => box.key),
    ['on 1', 'on 4'],
  );
  assert.ok(textLeft(6) > textLeft(4));
});

test('nothing turns to the first one when nothing stands above it', () => {
  assert.deepEqual(treeBoxes({ level: 1, more: false, through: 0 }, 'grey', true), []);
  assert.equal(treeBoxes({ level: 2, more: false, through: 0 }, 'grey', true).length, 1);
});
