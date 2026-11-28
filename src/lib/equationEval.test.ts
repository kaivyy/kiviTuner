import test from 'node:test';
import assert from 'node:assert/strict';
import {
  evalEquation,
  invertEquation,
  MAX_EQUATION_DEPTH,
  MAX_EQUATION_TOKENS,
  tryEvalEquation,
} from './equationEval.ts';

test('equationEval: handles float division, scientific notation, and brackets', () => {
  assert.ok(Math.abs(evalEquation('(1/128) * X', 256) - 2) < 1e-12);
  assert.ok(Math.abs(evalEquation('1.5e-2 * [X] + 1e1', 200) - 13) < 1e-12);
  assert.strictEqual(evalEquation('0x10 + (1 << 4)', 0), 32);
  assert.ok(Math.abs(evalEquation('SQRT(X) + MROUND(14.3, 0.5)', 9) - 17.5) < 1e-12);
});

test('equationEval: enforces shift and recursion safety limits', () => {
  assert.strictEqual(tryEvalEquation('X << 64', 1), null);
  assert.strictEqual(tryEvalEquation('X << -1', 1), null);
  assert.strictEqual(tryEvalEquation('1 / 0', 1), null);
  const deep = `${'('.repeat(MAX_EQUATION_DEPTH + 10)}X${')'.repeat(MAX_EQUATION_DEPTH + 10)}`;
  assert.strictEqual(tryEvalEquation(deep, 1), null);
  const tooManyTokens = `X${' + 1'.repeat(MAX_EQUATION_TOKENS)}`;
  assert.strictEqual(tryEvalEquation(tooManyTokens, 1), null);
});

test('equationEval: inverts reciprocals and picks best integer raw byte', () => {
  const solved = invertEquation('1875000 / X', 6000);
  assert.ok(Math.abs(solved - 312.5) < 1e-5);
  assert.strictEqual(invertEquation('1875000 / X', 6000, 'u16'), 313);
  assert.ok(Math.abs(invertEquation('(1/128) * X', 2, 'u16') - 256) < 1e-6);
  assert.strictEqual(invertEquation('X', 300, 'u8'), 255);
  assert.ok(Math.abs(invertEquation('X * 0.5', 1.25, 'f32') - 2.5) < 1e-6);
});

test('equationEval: evaluates context vars and THIS/ROW/CELL callbacks', () => {
  const v = evalEquation('X * A + ROW() + CELL(1, 2)', 4, {
    row: 2,
    col: 3,
    rows: 10,
    cols: 8,
    cellAddress: 0x1000,
    vars: { A: 5 },
    cellReader: (r, c) => r * 10 + c,
  });
  assert.strictEqual(v, 34);
});
