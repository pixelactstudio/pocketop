import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';

import { qr } from './qr.ts';

const hash = (text: string) =>
  createHash('sha256')
    .update(qr(text)!.map((row) => row.map(Number).join('')).join('\n'))
    .digest('hex');

test('makes the codes that decoders read', () => {
  // These two were checked module for module against `uqr`, and read with zxing and OpenCV.
  assert.equal(qr('pocketop')!.length, 21);
  assert.equal(hash('pocketop'), 'c7c23ec5266a2dbe164164bb4966866ab346f00dc06d7658887f1df15d9bc000');
  // Version 22: several blocks of two lengths, alignment patterns and the version.
  const long = 'pocketop://pair?v=2&m=é '.repeat(40);
  assert.equal(qr(long)!.length, 105);
  assert.equal(hash(long), '60b36f085af0a1d9fd0d8d22035a897a49bbeae93cc025c2cd2ecf41076e3c0a');
});

test('holds up to what the largest code holds', () => {
  assert.equal(qr('a'.repeat(2953))!.length, 177);
  assert.equal(qr('a'.repeat(2954)), null);
});
