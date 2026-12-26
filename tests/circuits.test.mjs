// Circuit editor of the web interface: node --test tests/
import test from 'node:test';
import assert from 'node:assert/strict';
import { cutAfter, link, toggleBlank, parse, format, mirrorRows, reverse } from '../web/js/circuits.js';

const C = [[5, 6, 2, 1], [7, 8, 4, 3]];

test('cut', () => {
  assert.deepEqual(cutAfter(C, 6), [[5, 6], [2, 1], [7, 8, 4, 3]]);
  assert.deepEqual(cutAfter(C, 1), C); // outlet: nothing to cut
});

test('link', () => {
  assert.deepEqual(link(cutAfter(C, 6), 6, 2), C); // undoes the cut
  // 6 → 4: the ends left free become circuits of their own.
  const l = link(C, 6, 4).map((c) => c.join());
  assert.deepEqual(l.sort(), ['2,1', '5,6,4,3', '7,8']);
  assert.throws(() => link(C, 1, 5), /upstream/);
  assert.throws(() => link(C, 1, 6), /upstream/);
  // Shortcut inside a circuit: 5 → 2 leaves 6 alone.
  assert.deepEqual(link(C, 5, 2).map((c) => c.join()).sort(), ['5,2,1', '6', '7,8,4,3']);
  // Blank tubes join.
  assert.deepEqual(link([[1]], 2, 3), [[1], [2, 3]]);
  assert.deepEqual(C, [[5, 6, 2, 1], [7, 8, 4, 3]]); // input untouched
});

test('blank', () => {
  assert.deepEqual(toggleBlank(C, 6), [[5, 2, 1], [7, 8, 4, 3]]);
  assert.deepEqual(toggleBlank([[1]], 2), [[1], [2]]);
  assert.deepEqual(toggleBlank([[1], [2]], 2), [[1]]);
});

test('text', () => {
  assert.deepEqual(parse(format(C), 8), C);
  assert.deepEqual(parse('1 → 2 - 3\n\n4,5', 8), [[1, 2, 3], [4, 5]]);
  assert.throws(() => parse('1 2\n2 3', 8), /line 2: tube 2 already used on line 1/);
  assert.throws(() => parse('9', 8), /invalid/);
  assert.throws(() => parse(' \n', 8), /empty/);
});

test('mirror and reverse', () => {
  assert.deepEqual(mirrorRows(C, 2, 4), [[1, 2, 6, 5], [3, 4, 8, 7]]);
  assert.deepEqual(mirrorRows(mirrorRows(C, 2, 4), 2, 4), C);
  assert.deepEqual(reverse(C), [[1, 2, 6, 5], [3, 4, 8, 7]]);
});
