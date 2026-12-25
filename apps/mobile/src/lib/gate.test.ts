import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Gate } from './gate.ts';

test('holds back until it is open, and then does each thing once', () => {
  let isOpen = false;
  const done: string[] = [];
  const gate = new Gate(() => isOpen);
  gate.pass('page', () => done.push('first link'));
  gate.pass('question', () => done.push('question'));
  gate.pass('page', () => done.push('second link'));
  gate.look();
  assert.equal(done.length, 0, 'still locked');
  isOpen = true;
  gate.look();
  gate.look();
  assert.deepEqual(done, ['question', 'second link']);
  gate.pass('page', () => done.push('third link'));
  assert.deepEqual(done, ['question', 'second link', 'third link'], 'nothing waits while it is open');
});

test('what waits can lock it again', () => {
  let isOpen = false;
  const done: string[] = [];
  const gate = new Gate(() => isOpen);
  gate.pass('a', () => {
    done.push('a');
    isOpen = false;
  });
  gate.pass('b', () => done.push('b'));
  isOpen = true;
  gate.look();
  assert.deepEqual(done, ['a']);
  isOpen = true;
  gate.look();
  assert.deepEqual(done, ['a', 'b']);
});
