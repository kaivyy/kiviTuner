import test from 'node:test';
import assert from 'node:assert/strict';
import {
  detectCircularReferencesTs,
  evalEquation,
  invertEquation,
  invertEquationStrict,
  MAX_EQUATION_DEPTH,
  MAX_EQUATION_TOKENS,
  tryEvalEquation,
  tryInvertEquation,
  tryInvertEquationStrict,
  validateFloatRoundtripTs,
} from '../../lib/equationEval.ts';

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

test('equationEval: evaluates NOR (!|), NAND (!&), semicolon separators, float roundtrip, and circular refs', () => {
  assert.strictEqual(evalEquation('0 !| 0', 0), -1);
  assert.strictEqual(evalEquation('(10 !| 12) & 15', 0), 1);
  assert.strictEqual(evalEquation('(10 !& 12) & 15', 0), 7);
  assert.strictEqual(evalEquation('(3 !& 1) & 1', 0), 0);
  assert.strictEqual(evalEquation('IF(X > 2; 10; 20)', 5), 10);
  assert.strictEqual(evalEquation('IF(X > 2; 10; 20)', 1), 20);

  assert.strictEqual(validateFloatRoundtripTs('X * 0.5 + 10'), true);
  assert.strictEqual(validateFloatRoundtripTs('1 / 0'), false);

  const cycles = detectCircularReferencesTs([
    { unique_id: '0x10', math_vars: [{ kind: 'link', link_id: '0x20' }] },
    { unique_id: '0x20', x_axis: { link_obj_id: '0x10' } },
  ]);
  assert.ok(cycles.length > 0);
});

test('equationEval extended parity: LOG=ln, LOG10, SQR, TRUE/FALSE, non-finite bitwise safety, ADDRESS(4), THAT()', () => {
  assert.ok(Math.abs(evalEquation('LOG(E)', 0) - 1) < 1e-12);
  assert.ok(Math.abs(evalEquation('LOG(X)', Math.E * Math.E) - 2) < 1e-12);
  assert.ok(Math.abs(evalEquation('LOG10(100)', 0) - 2) < 1e-12);
  assert.strictEqual(evalEquation('SQR(5)', 0), 25);
  assert.strictEqual(evalEquation('TRUE', 0), 1);
  assert.strictEqual(evalEquation('FALSE', 0), 0);
  assert.strictEqual(evalEquation('IF(TRUE; SQR(3); FALSE)', 0), 9);

  // Non-finite inputs must throw clean finite error (not unhandled BigInt RangeError)
  assert.throws(
    () => evalEquation('XOR(X, 1)', Number.NaN),
    (err: unknown) => err instanceof Error && !(err instanceof RangeError)
  );
  assert.throws(
    () => evalEquation('GETBIT(X, 0)', Number.POSITIVE_INFINITY),
    (err: unknown) => err instanceof Error && !(err instanceof RangeError)
  );

  const ctx = {
    cellAddress: 0x1234,
    baseOffset: 0x100,
    evalDepth: 0,
    romReader: (addr: number, bits: number, lsb: boolean, signed: boolean) => {
      if (addr === 0x110 && bits === 16 && lsb && !signed) return 4660;
      if (addr === 0x110 && bits === 16 && !lsb && signed) return -120;
      return null;
    },
    thatReader: (uid: string, row: number, col: number, precalc: boolean, depth: number) => {
      assert.strictEqual(depth, 1);
      if (uid === '0x200' && row === 0 && col === 1 && !precalc) return 42.5;
      if (uid === '512' && row === 1 && col === 0 && precalc) return 100;
      return null;
    },
  };
  assert.strictEqual(evalEquation('ADDRESS()', 0, ctx), 0x1234);
  assert.strictEqual(evalEquation('ADDRESS(0x10; 16; TRUE; FALSE)', 0, ctx), 4660);
  assert.strictEqual(evalEquation('ADDRESS(0x10; 16; FALSE; TRUE)', 0, ctx), -120);
  assert.strictEqual(evalEquation('THAT("0x200"; 0; 1; FALSE)', 0, ctx), 42.5);
  assert.strictEqual(evalEquation('THAT(512; 1; 0; TRUE)', 0, ctx), 100);
  assert.throws(() => evalEquation('THAT("0x200"; 0; 1; FALSE)', 0, { ...ctx, evalDepth: 8 }));

  // Wave 3 DEF-XDF-01: uninvertible or non-finite scaling must never silently fall back to raw physicalValue
  assert.strictEqual(tryInvertEquation('X * 0 + 10', 25), null);
  assert.strictEqual(tryInvertEquation('1 / 0', 10), null);
  assert.strictEqual(tryInvertEquation('X * 2', Number.NaN), null);
  assert.throws(() => invertEquation('X * 0 + 10', 25), /Failed to invert equation/);
  assert.strictEqual(invertEquationStrict('X', 255, 'u8'), 255);
  assert.strictEqual(tryInvertEquationStrict('X * 2', 600, 'u8'), null);
  assert.throws(() => invertEquationStrict('X', 300, 'u8'), /outside U8 range/);
  assert.throws(() => invertEquationStrict('X', -5, 'u8'), /outside U8 range/);

  // Parity & solver regression checks:
  assert.strictEqual(invertEquationStrict('X * X', 36, 'u8'), 6);
  assert.strictEqual(evalEquation('IF(X == 0; 99; 100 / X)', 0), 99);
  assert.strictEqual(evalEquation('X == 0 ? 7 : 100 / X', 0), 7);
  assert.strictEqual(evalEquation('TRUE || (1 / 0 == 1)', 0), 1);
  assert.strictEqual(evalEquation('FALSE && (1 / 0 == 1)', 0), 0);
  assert.strictEqual(evalEquation('ROUND(-1.5)', 0), -2);
  assert.strictEqual(evalEquation('MROUND(-2.5, 1)', 0), -3);
  assert.throws(() => evalEquation('0x10000000000000000', 0), /overflow/i);
});
