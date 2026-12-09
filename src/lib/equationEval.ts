import type { DType } from '../types/kivi';

export const MAX_EQUATION_TOKENS = 1024;
export const MAX_EQUATION_DEPTH = 128;
export const MAX_THAT_DEPTH = 8;

export interface EquationContext {
  row?: number;
  col?: number;
  rows?: number;
  cols?: number;
  cellAddress?: number;
  baseOffset?: number;
  evalDepth?: number;
  vars?: Record<string, number>;
  cellReader?: (row: number, col: number, useRaw: boolean) => number | null;
  romReader?: (addr: number, sizeBits: number, lsbFirst: boolean, signed: boolean) => number | null;
  thatReader?: (uidOrName: string, row: number, col: number, precalc: boolean, nextDepth: number) => number | null;
}

type Token =
  | { kind: 'num'; value: number }
  | { kind: 'str'; value: string }
  | { kind: 'ident'; name: string }
  | { kind: 'op'; op: string };

type CallArg =
  | { kind: 'num'; value: number }
  | { kind: 'str'; value: string };

function argAsNum(arg: CallArg): number {
  if (arg.kind === 'str') {
    throw new Error(`Unexpected string argument '${arg.value}'`);
  }
  return arg.value;
}

function toSafeBigInt(v: number): bigint {
  if (!Number.isFinite(v) || Math.abs(v) >= 1.7014118346046923e38) {
    throw new Error('Bitwise operation requires finite numeric operand within integer range');
  }
  return BigInt.asIntN(64, BigInt(Math.trunc(v)));
}

function roundHalfAwayFromZero(v: number): number {
  if (v === 0) return 0;
  return v < 0 ? -Math.floor(-v + 0.5) : Math.floor(v + 0.5);
}

const TWO_CHAR_OPS = new Set(['<<', '>>', '<=', '>=', '==', '!=', '<>', '&&', '||', '!|', '!&']);
const ONE_CHAR_OPS = new Set([
  '(', ')', '[', ']', ',', ';', '?', ':', '+', '-', '*', '/', '%', '^', '!', '~', '&', '|', '<', '>', '=',
]);

function tokenize(input: string): Token[] {
  const len = input.length;
  const tokens: Token[] = [];
  let i = 0;

  while (i < len) {
    const ch = input[i];
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    if (tokens.length >= MAX_EQUATION_TOKENS) {
      throw new Error(`Equation exceeds maximum token limit (${MAX_EQUATION_TOKENS})`);
    }

    // Hex literal 0x...
    if (ch === '0' && i + 1 < len && (input[i + 1] === 'x' || input[i + 1] === 'X')) {
      let end = i + 2;
      while (end < len && /[0-9a-fA-F]/.test(input[end])) end++;
      if (end === i + 2) throw new Error('Malformed hex literal in equation');
      const hexStr = input.slice(i + 2, end);
      let bigVal: bigint;
      try {
        bigVal = BigInt(`0x${hexStr}`);
      } catch {
        throw new Error('Malformed hex literal in equation');
      }
      if (bigVal > 0xffffffffffffffffn) {
        throw new Error(`Hex literal overflow: 0x${hexStr}`);
      }
      const val = Number(bigVal);
      if (!Number.isFinite(val)) throw new Error('Hex literal out of range');
      tokens.push({ kind: 'num', value: val });
      i = end;
      continue;
    }

    // Decimal / float / scientific literal
    if (/[0-9]/.test(ch) || (ch === '.' && i + 1 < len && /[0-9]/.test(input[i + 1]))) {
      const start = i;
      let hasDot = false;
      while (i < len) {
        const c = input[i];
        if (/[0-9]/.test(c)) {
          i++;
        } else if (c === '.' && !hasDot) {
          hasDot = true;
          i++;
        } else {
          break;
        }
      }
      if (i < len && (input[i] === 'e' || input[i] === 'E')) {
        const expPos = i;
        let j = i + 1;
        if (j < len && (input[j] === '+' || input[j] === '-')) j++;
        if (j < len && /[0-9]/.test(input[j])) {
          while (j < len && /[0-9]/.test(input[j])) j++;
          i = j;
        } else {
          i = expPos;
        }
      }
      const val = Number(input.slice(start, i));
      if (!Number.isFinite(val)) throw new Error('Numeric literal out of range');
      tokens.push({ kind: 'num', value: val });
      continue;
    }

    // Quoted string literal "..." or '...'
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i++;
      let val = '';
      let closed = false;
      while (i < len) {
        const c = input[i];
        if (c === '\\' && i + 1 < len) {
          val += input[i + 1];
          i += 2;
          continue;
        }
        if (c === quote) {
          i++;
          closed = true;
          break;
        }
        val += c;
        i++;
      }
      if (!closed) throw new Error('Unterminated string literal in equation');
      tokens.push({ kind: 'str', value: val });
      continue;
    }

    // Identifier
    if (/[a-zA-Z_]/.test(ch)) {
      const start = i;
      i++;
      while (i < len && /[a-zA-Z0-9_]/.test(input[i])) i++;
      tokens.push({ kind: 'ident', name: input.slice(start, i).toUpperCase() });
      continue;
    }

    if (i + 1 < len) {
      const two = input.slice(i, i + 2);
      if (TWO_CHAR_OPS.has(two)) {
        tokens.push({ kind: 'op', op: two });
        i += 2;
        continue;
      }
    }

    if (ONE_CHAR_OPS.has(ch)) {
      tokens.push({ kind: 'op', op: ch === '=' ? '==' : ch });
      i++;
      continue;
    }

    throw new Error(`Unexpected character '${ch}' in equation`);
  }

  return tokens;
}

function checkFinite(v: number): number {
  if (!Number.isFinite(v)) {
    throw new Error('Equation produced non-finite value');
  }
  return v;
}

function validateShift(rhs: number): number {
  if (!Number.isFinite(rhs) || Math.abs(rhs - Math.round(rhs)) > 1e-9) {
    throw new Error(`Invalid bit shift count: ${rhs}`);
  }
  const shift = Math.round(rhs);
  if (shift < 0 || shift >= 64) {
    throw new Error(`Invalid bit shift count: ${rhs}`);
  }
  return shift;
}

class Parser {
  private pos = 0;
  private evalEnabled = true;
  private readonly tokens: Token[];
  private readonly xVal: number;
  private readonly ctx: EquationContext;

  constructor(tokens: Token[], xVal: number, ctx: EquationContext) {
    this.tokens = tokens;
    this.xVal = xVal;
    this.ctx = ctx;
  }

  private peek(): Token | undefined {
    return this.tokens[this.pos];
  }

  private next(): Token | undefined {
    const t = this.tokens[this.pos];
    if (t !== undefined) this.pos++;
    return t;
  }

  private peekOp(): string | null {
    const t = this.peek();
    return t && t.kind === 'op' ? t.op : null;
  }

  parseExpr(depth: number): number {
    if (depth > MAX_EQUATION_DEPTH) {
      throw new Error(`Equation exceeds maximum AST depth (${MAX_EQUATION_DEPTH})`);
    }
    return this.parseTernary(depth + 1);
  }

  private parseTernary(depth: number): number {
    const cond = this.parseOr(depth);
    if (this.peekOp() === '?') {
      this.next();
      const prevEnabled = this.evalEnabled;
      let whenTrue = 0;
      let whenFalse = 0;
      try {
        this.evalEnabled = prevEnabled && cond !== 0;
        whenTrue = this.parseExpr(depth + 1);
        const colon = this.next();
        if (!colon || colon.kind !== 'op' || colon.op !== ':') {
          throw new Error("Expected ':' in ternary expression");
        }
        this.evalEnabled = prevEnabled && cond === 0;
        whenFalse = this.parseExpr(depth + 1);
      } finally {
        this.evalEnabled = prevEnabled;
      }
      if (!prevEnabled) return 0;
      return cond !== 0 ? whenTrue : whenFalse;
    }
    return cond;
  }

  private parseOr(depth: number): number {
    let lhs = this.parseAnd(depth);
    while (this.peekOp() === '||') {
      this.next();
      const prevEnabled = this.evalEnabled;
      let rhs = 0;
      try {
        this.evalEnabled = prevEnabled && lhs === 0;
        rhs = this.parseAnd(depth);
      } finally {
        this.evalEnabled = prevEnabled;
      }
      if (prevEnabled) {
        lhs = lhs !== 0 || rhs !== 0 ? 1 : 0;
      }
    }
    return lhs;
  }

  private parseAnd(depth: number): number {
    let lhs = this.parseBitOr(depth);
    while (this.peekOp() === '&&') {
      this.next();
      const prevEnabled = this.evalEnabled;
      let rhs = 0;
      try {
        this.evalEnabled = prevEnabled && lhs !== 0;
        rhs = this.parseBitOr(depth);
      } finally {
        this.evalEnabled = prevEnabled;
      }
      if (prevEnabled) {
        lhs = lhs !== 0 && rhs !== 0 ? 1 : 0;
      }
    }
    return lhs;
  }

  private parseBitOr(depth: number): number {
    let lhs = this.parseBitAnd(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '|') {
        this.next();
        const rhs = this.parseBitAnd(depth);
        if (this.evalEnabled) {
          lhs = Number(toSafeBigInt(lhs) | toSafeBigInt(rhs));
        }
      } else if (op === '!|') {
        this.next();
        const rhs = this.parseBitAnd(depth);
        if (this.evalEnabled) {
          lhs = Number(~(toSafeBigInt(lhs) | toSafeBigInt(rhs)));
        }
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseBitAnd(depth: number): number {
    let lhs = this.parseEq(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '&') {
        this.next();
        const rhs = this.parseEq(depth);
        if (this.evalEnabled) {
          lhs = Number(toSafeBigInt(lhs) & toSafeBigInt(rhs));
        }
      } else if (op === '!&') {
        this.next();
        const rhs = this.parseEq(depth);
        if (this.evalEnabled) {
          lhs = Number(~(toSafeBigInt(lhs) & toSafeBigInt(rhs)));
        }
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseEq(depth: number): number {
    let lhs = this.parseRel(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '==') {
        this.next();
        const rhs = this.parseRel(depth);
        lhs = Math.abs(lhs - rhs) <= 1e-12 ? 1 : 0;
      } else if (op === '!=' || op === '<>') {
        this.next();
        const rhs = this.parseRel(depth);
        lhs = Math.abs(lhs - rhs) > 1e-12 ? 1 : 0;
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseRel(depth: number): number {
    let lhs = this.parseShift(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '<') {
        this.next();
        lhs = lhs < this.parseShift(depth) ? 1 : 0;
      } else if (op === '<=') {
        this.next();
        lhs = lhs <= this.parseShift(depth) ? 1 : 0;
      } else if (op === '>') {
        this.next();
        lhs = lhs > this.parseShift(depth) ? 1 : 0;
      } else if (op === '>=') {
        this.next();
        lhs = lhs >= this.parseShift(depth) ? 1 : 0;
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseShift(depth: number): number {
    let lhs = this.parseAdd(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '<<') {
        this.next();
        const rhs = this.parseAdd(depth);
        if (this.evalEnabled) {
          const shift = validateShift(rhs);
          lhs = Number(BigInt.asIntN(64, toSafeBigInt(lhs) << BigInt(shift)));
        }
      } else if (op === '>>') {
        this.next();
        const rhs = this.parseAdd(depth);
        if (this.evalEnabled) {
          const shift = validateShift(rhs);
          lhs = Number(BigInt.asIntN(64, toSafeBigInt(lhs) >> BigInt(shift)));
        }
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseAdd(depth: number): number {
    let lhs = this.parseMul(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '+') {
        this.next();
        const rhs = this.parseMul(depth);
        if (this.evalEnabled) lhs = checkFinite(lhs + rhs);
      } else if (op === '-') {
        this.next();
        const rhs = this.parseMul(depth);
        if (this.evalEnabled) lhs = checkFinite(lhs - rhs);
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseMul(depth: number): number {
    let lhs = this.parseUnary(depth);
    while (true) {
      const op = this.peekOp();
      if (op === '*') {
        this.next();
        const rhs = this.parseUnary(depth);
        if (this.evalEnabled) lhs = checkFinite(lhs * rhs);
      } else if (op === '/') {
        this.next();
        const rhs = this.parseUnary(depth);
        if (this.evalEnabled) {
          if (rhs === 0) throw new Error('Division by zero');
          lhs = checkFinite(lhs / rhs);
        }
      } else if (op === '%') {
        this.next();
        const rhs = this.parseUnary(depth);
        if (this.evalEnabled) {
          if (rhs === 0) throw new Error('Modulo by zero');
          lhs = checkFinite(lhs % rhs);
        }
      } else {
        break;
      }
    }
    return lhs;
  }

  private parseUnary(depth: number): number {
    if (depth > MAX_EQUATION_DEPTH) {
      throw new Error(`Equation exceeds maximum AST depth (${MAX_EQUATION_DEPTH})`);
    }
    const op = this.peekOp();
    if (op === '+') {
      this.next();
      return this.parseUnary(depth + 1);
    }
    if (op === '-') {
      this.next();
      const v = this.parseUnary(depth + 1);
      return this.evalEnabled ? checkFinite(-v) : 0;
    }
    if (op === '!') {
      this.next();
      const v = this.parseUnary(depth + 1);
      return this.evalEnabled && v === 0 ? 1 : 0;
    }
    if (op === '~') {
      this.next();
      const v = this.parseUnary(depth + 1);
      return this.evalEnabled ? Number(~toSafeBigInt(v)) : 0;
    }
    return this.parsePower(depth);
  }

  private parsePower(depth: number): number {
    const base = this.parsePrimary(depth);
    if (this.peekOp() === '^') {
      this.next();
      const exp = this.parseUnary(depth + 1);
      return this.evalEnabled ? checkFinite(Math.pow(base, exp)) : 0;
    }
    return base;
  }

  private parseIfCall(depth: number): number {
    this.next(); // consume '('
    const first = this.peek();
    if (!first || (first.kind === 'op' && first.op === ')') || first.kind === 'str') {
      throw new Error('IF() expects 3 numeric arguments');
    }
    const cond = this.parseExpr(depth + 1);
    const sep1 = this.peekOp();
    if (sep1 !== ',' && sep1 !== ';') {
      throw new Error("Expected ',', ';' in call to IF (expects 3 arguments)");
    }
    this.next();
    const prevEnabled = this.evalEnabled;
    let whenTrue = 0;
    let whenFalse = 0;
    try {
      this.evalEnabled = prevEnabled && cond !== 0;
      const t2 = this.peek();
      if (t2 && t2.kind === 'str') throw new Error('IF() expects numeric branch arguments');
      whenTrue = this.parseExpr(depth + 1);
      const sep2 = this.peekOp();
      if (sep2 !== ',' && sep2 !== ';') {
        throw new Error("Expected ',', ';' in call to IF (expects 3 arguments)");
      }
      this.next();
      this.evalEnabled = prevEnabled && cond === 0;
      const t3 = this.peek();
      if (t3 && t3.kind === 'str') throw new Error('IF() expects numeric branch arguments');
      whenFalse = this.parseExpr(depth + 1);
      if (this.peekOp() !== ')') {
        throw new Error("Expected ')' in call to IF (expects 3 arguments)");
      }
      this.next();
    } finally {
      this.evalEnabled = prevEnabled;
    }
    if (!prevEnabled) return 0;
    return cond !== 0 ? whenTrue : whenFalse;
  }

  private parsePrimary(depth: number): number {
    if (depth > MAX_EQUATION_DEPTH) {
      throw new Error(`Equation exceeds maximum AST depth (${MAX_EQUATION_DEPTH})`);
    }
    const tok = this.next();
    if (!tok) throw new Error('Unexpected end of equation');

    if (tok.kind === 'num') return this.evalEnabled ? checkFinite(tok.value) : 0;

    if (tok.kind === 'op' && tok.op === '(') {
      const v = this.parseExpr(depth + 1);
      const close = this.next();
      if (!close || close.kind !== 'op' || close.op !== ')') {
        throw new Error("Expected closing ')'");
      }
      return v;
    }

    if (tok.kind === 'op' && tok.op === '[') {
      const v = this.parseExpr(depth + 1);
      const close = this.next();
      if (!close || close.kind !== 'op' || close.op !== ']') {
        throw new Error("Expected closing ']'");
      }
      return v;
    }

    if (tok.kind === 'ident') {
      if (this.peekOp() === '(') {
        if (tok.name === 'IF') {
          return this.parseIfCall(depth);
        }
        this.next();
        const args: CallArg[] = [];
        if (this.peekOp() !== ')') {
          while (true) {
            const nxt = this.peek();
            if (nxt && nxt.kind === 'str') {
              this.next();
              args.push({ kind: 'str', value: nxt.value });
            } else {
              args.push({ kind: 'num', value: this.parseExpr(depth + 1) });
            }
            const sep = this.peekOp();
            if (sep === ',' || sep === ';') {
              this.next();
            } else if (sep === ')') {
              break;
            } else {
              throw new Error(`Expected ',', ';', or ')' in call to ${tok.name}`);
            }
          }
        }
        this.next();
        return this.evalFunction(tok.name, args);
      }

      if (!this.evalEnabled) return 0;
      if (tok.name === 'X') return checkFinite(this.xVal);
      if (this.ctx.vars && tok.name in this.ctx.vars) {
        return checkFinite(this.ctx.vars[tok.name]);
      }
      if (tok.name === 'PI') return Math.PI;
      if (tok.name === 'E') return Math.E;
      if (tok.name === 'TRUE') return 1;
      if (tok.name === 'FALSE') return 0;
      throw new Error(`Unknown variable '${tok.name}'`);
    }

    throw new Error('Unexpected token in equation');
  }

  private evalFunction(name: string, rawArgs: CallArg[]): number {
    if (!this.evalEnabled) {
      return 0;
    }
    if (name === 'THAT') {
      if (rawArgs.length < 1 || rawArgs.length > 4) {
        throw new Error(`THAT() expects 1..4 arguments, got ${rawArgs.length}`);
      }
      const depth = this.ctx.evalDepth ?? 0;
      if (depth >= MAX_THAT_DEPTH) {
        throw new Error(`THAT() recursion depth limit (${MAX_THAT_DEPTH}) exceeded`);
      }
      if (!this.ctx.thatReader) {
        throw new Error('Linked object reader unavailable for THAT(...)');
      }
      const idArg = rawArgs[0];
      let uidStr: string;
      if (idArg.kind === 'str') {
        uidStr = idArg.value.trim();
      } else {
        if (!Number.isFinite(idArg.value) || idArg.value < 0) {
          throw new Error(`THAT() invalid object id: ${idArg.value}`);
        }
        uidStr = String(Math.round(idArg.value));
      }
      const r = rawArgs.length > 1 ? Math.max(0, Math.round(argAsNum(rawArgs[1]))) : 0;
      const c = rawArgs.length > 2 ? Math.max(0, Math.round(argAsNum(rawArgs[2]))) : 0;
      const precalc = rawArgs.length > 3 ? argAsNum(rawArgs[3]) !== 0 : false;
      const res = this.ctx.thatReader(uidStr, r, c, precalc, depth + 1);
      if (res === null || !Number.isFinite(res)) {
        throw new Error(`THAT('${uidStr}', ${r}, ${c}) reference failed`);
      }
      return res;
    }

    const args = rawArgs.map(argAsNum);

    const check = (n: number) => {
      if (args.length !== n) throw new Error(`${name}() expects ${n} argument(s), got ${args.length}`);
    };
    const checkMin = (min: number) => {
      if (args.length < min) throw new Error(`${name}() expects >= ${min} argument(s)`);
    };

    const readCell = (r: number, c: number, useRaw: boolean): number => {
      if (!this.ctx.cellReader) throw new Error('Cell reader unavailable');
      const v = this.ctx.cellReader(r, c, useRaw);
      if (v === null || !Number.isFinite(v)) throw new Error('Cell reference out of bounds');
      return v;
    };

    return checkFinite(this.evalBuiltinFunction(name, args, check, checkMin, readCell));
  }

  private evalBuiltinFunction(
    name: string,
    args: number[],
    check: (n: number) => void,
    checkMin: (min: number) => void,
    readCell: (r: number, c: number, useRaw: boolean) => number
  ): number {
    switch (name) {
      case 'ABS': check(1); return Math.abs(args[0]);
      case 'SQRT': check(1); if (args[0] < 0) throw new Error('SQRT domain error'); return Math.sqrt(args[0]);
      case 'SQR': check(1); return checkFinite(args[0] * args[0]);
      case 'POW': check(2); return checkFinite(Math.pow(args[0], args[1]));
      case 'EXP': check(1); return checkFinite(Math.exp(args[0]));
      case 'LN': check(1); if (args[0] <= 0) throw new Error('LN domain error'); return Math.log(args[0]);
      case 'LOG':
        if (args.length === 1) {
          if (args[0] <= 0) throw new Error('LOG domain error');
          return Math.log(args[0]);
        }
        if (args.length === 2) {
          if (args[0] <= 0 || args[1] <= 0 || Math.abs(args[1] - 1) < 1e-12) {
            throw new Error('LOG domain error');
          }
          return Math.log(args[0]) / Math.log(args[1]);
        }
        throw new Error('LOG() expects 1 or 2 arguments');
      case 'LOG10': check(1); if (args[0] <= 0) throw new Error('LOG10 domain error'); return Math.log10(args[0]);
      case 'LOG2': check(1); if (args[0] <= 0) throw new Error('LOG2 domain error'); return Math.log2(args[0]);
      case 'SIN': check(1); return Math.sin(args[0]);
      case 'COS': check(1); return Math.cos(args[0]);
      case 'TAN': check(1); return checkFinite(Math.tan(args[0]));
      case 'ASIN': check(1); return checkFinite(Math.asin(args[0]));
      case 'ACOS': check(1); return checkFinite(Math.acos(args[0]));
      case 'ATAN': check(1); return Math.atan(args[0]);
      case 'ATAN2': check(2); return Math.atan2(args[0], args[1]);
      case 'SINH': check(1); return checkFinite(Math.sinh(args[0]));
      case 'COSH': check(1); return checkFinite(Math.cosh(args[0]));
      case 'TANH': check(1); return Math.tanh(args[0]);
      case 'ASINH': check(1); return Math.asinh(args[0]);
      case 'ACOSH': check(1); return checkFinite(Math.acosh(args[0]));
      case 'ATANH': check(1); return checkFinite(Math.atanh(args[0]));
      case 'RADIANS': check(1); return (args[0] * Math.PI) / 180;
      case 'DEGREES': check(1); return (args[0] * 180) / Math.PI;
      case 'ROUND':
        if (args.length === 1) return roundHalfAwayFromZero(args[0]);
        if (args.length === 2) {
          const factor = Math.pow(10, Math.max(-12, Math.min(12, Math.trunc(args[1]))));
          return roundHalfAwayFromZero(args[0] * factor) / factor;
        }
        throw new Error('ROUND() expects 1 or 2 arguments');
      case 'MROUND': {
        check(2);
        const step = Math.abs(args[1]);
        return step === 0 ? 0 : roundHalfAwayFromZero(args[0] / step) * step;
      }
      case 'FLOOR':
        if (args.length === 1) return Math.floor(args[0]);
        if (args.length === 2) {
          const step = Math.abs(args[1]);
          if (step === 0) throw new Error('FLOOR() step must be non-zero');
          return Math.floor(args[0] / step) * step;
        }
        throw new Error('FLOOR() expects 1 or 2 arguments');
      case 'CEIL':
      case 'CEILING':
        if (args.length === 1) return Math.ceil(args[0]);
        if (args.length === 2) {
          const step = Math.abs(args[1]);
          if (step === 0) throw new Error('CEILING() step must be non-zero');
          return Math.ceil(args[0] / step) * step;
        }
        throw new Error(`${name}() expects 1 or 2 arguments`);
      case 'TRUNC': check(1); return Math.trunc(args[0]);
      case 'SIGN': check(1); return Math.sign(args[0]);
      case 'MOD': check(2); if (args[1] === 0) throw new Error('MOD divisor cannot be zero'); return args[0] % args[1];
      case 'MIN': checkMin(1); return Math.min(...args);
      case 'MAX': checkMin(1); return Math.max(...args);
      case 'SUM': checkMin(1); return args.reduce((a, b) => a + b, 0);
      case 'AVG': checkMin(1); return args.reduce((a, b) => a + b, 0) / args.length;
      case 'IF': check(3); return args[0] !== 0 ? args[1] : args[2];
      case 'CLAMP': check(3); return Math.max(Math.min(args[1], args[2]), Math.min(Math.max(args[1], args[2]), args[0]));
      case 'XOR': check(2); return Number(toSafeBigInt(args[0]) ^ toSafeBigInt(args[1]));
      case 'GETBIT':
      case 'TESTBIT': {
        check(2);
        const bit = validateShift(args[1]);
        return ((toSafeBigInt(args[0]) >> BigInt(bit)) & 1n) !== 0n ? 1 : 0;
      }
      case 'ROW': check(0); return this.ctx.row ?? 0;
      case 'COL': check(0); return this.ctx.col ?? 0;
      case 'ROWS': check(0); return this.ctx.rows ?? 0;
      case 'COLS': check(0); return this.ctx.cols ?? 0;
      case 'INDEX':
        check(0);
        return (this.ctx.row ?? 0) * Math.max(this.ctx.cols ?? 1, 1) + (this.ctx.col ?? 0);
      case 'INDEXES': check(0); return (this.ctx.rows ?? 0) * (this.ctx.cols ?? 0);
      case 'ADDRESS': {
        if (args.length === 0) return this.ctx.cellAddress ?? 0;
        if (args.length > 4) throw new Error(`ADDRESS() expects 0..4 arguments, got ${args.length}`);
        if (!this.ctx.romReader) throw new Error('ROM reader unavailable for ADDRESS(...)');
        const rawAddr = args[0];
        if (!Number.isFinite(rawAddr) || rawAddr < 0) {
          throw new Error(`ADDRESS() invalid address ${rawAddr}`);
        }
        const effAddr = Math.round(rawAddr) + (this.ctx.baseOffset ?? 0);
        if (effAddr < 0) throw new Error('ADDRESS() resolves to negative ROM offset');
        const sizeBits = args.length > 1 ? Math.round(args[1]) : 8;
        if (sizeBits !== 8 && sizeBits !== 16 && sizeBits !== 32) {
          throw new Error(`ADDRESS() unsupported sizebits ${sizeBits}`);
        }
        const lsbFirst = (args[2] ?? 1) !== 0;
        const signed = (args[3] ?? 0) !== 0;
        const val = this.ctx.romReader(effAddr, sizeBits, lsbFirst, signed);
        if (val === null || !Number.isFinite(val)) {
          throw new Error(`ADDRESS(0x${effAddr.toString(16)}) out of ROM bounds`);
        }
        return val;
      }
      case 'THIS':
        if (args.length === 0) return this.xVal;
        if (args.length === 1) {
          const d = Math.round(args[0]);
          return (this.ctx.rows ?? 1) <= 1
            ? readCell(0, (this.ctx.col ?? 0) + d, false)
            : readCell((this.ctx.row ?? 0) + d, this.ctx.col ?? 0, false);
        }
        if (args.length === 2) {
          return readCell(
            (this.ctx.row ?? 0) + Math.round(args[0]),
            (this.ctx.col ?? 0) + Math.round(args[1]),
            false
          );
        }
        throw new Error('THIS() expects 0..2 arguments');
      case 'CELL':
        if (args.length < 2 || args.length > 3) throw new Error('CELL() expects 2 or 3 arguments');
        return readCell(Math.round(args[0]), Math.round(args[1]), (args[2] ?? 0) !== 0);
      default:
        throw new Error(`Unknown function '${name}'`);
    }
  }

  get consumedAll(): boolean {
    return this.pos >= this.tokens.length;
  }
}

export function evalEquation(equation: string, xVal: number, ctx: EquationContext = {}): number {
  if (!Number.isFinite(xVal)) throw new Error('Non-finite input value');
  const eq = equation.trim();
  if (!eq || eq === 'X' || eq === 'x' || eq === '[X]' || eq === '[x]') return xVal;
  const tokens = tokenize(eq);
  if (tokens.length === 0) return xVal;
  const parser = new Parser(tokens, xVal, ctx);
  const val = parser.parseExpr(0);
  if (!parser.consumedAll) throw new Error('Unexpected trailing token in equation');
  return checkFinite(val);
}

export function tryEvalEquation(
  equation: string,
  xVal: number,
  ctx: EquationContext = {}
): number | null {
  try {
    return evalEquation(equation, xVal, ctx);
  } catch {
    return null;
  }
}

export function dtypeNumericBounds(dtype: DType): {
  min: number;
  max: number;
  isInteger: boolean;
} {
  switch (dtype) {
    case 'u8': return { min: 0, max: 255, isInteger: true };
    case 'i8': return { min: -128, max: 127, isInteger: true };
    case 'u16': return { min: 0, max: 65535, isInteger: true };
    case 'i16': return { min: -32768, max: 32767, isInteger: true };
    case 'u32': return { min: 0, max: 4294967295, isInteger: true };
    case 'i32': return { min: -2147483648, max: 2147483647, isInteger: true };
    case 'f32': return { min: -3.4028235e38, max: 3.4028235e38, isInteger: false };
  }
}

const INVERT_PROBES = [
  -1e7, -65535, -1000, -100, -10, -1, -0.01, -1e-5,
  0,
  1e-5, 0.01, 0.5, 1, 5, 20, 100, 255, 1000, 5000, 20000, 65535, 1e6, 1e8,
];

function bisectBracket(
  evalFn: (x: number) => number | null,
  a0: number,
  b0: number,
  da0: number,
  db0: number,
  target: number,
  tol: number
): number | null {
  let a = a0;
  let b = b0;
  let da = da0;
  let db = db0;
  for (let i = 0; i < 96; i++) {
    const mid = 0.5 * (a + b);
    const ym = evalFn(mid);
    if (ym === null) return null;
    const dm = ym - target;
    if (Math.abs(dm) <= tol * 1e-3) {
      return mid;
    }
    if (Math.abs(b - a) <= 1e-12 * (1 + Math.abs(mid))) {
      return Math.abs(dm) <= tol ? mid : null;
    }
    if (da * dm <= 0) {
      b = mid;
      db = dm;
    } else if (dm * db <= 0) {
      a = mid;
      da = dm;
    } else {
      return null;
    }
  }
  const mid = 0.5 * (a + b);
  const y = evalFn(mid);
  return y !== null && Math.abs(y - target) <= tol ? mid : null;
}

function solveRawEquation(
  equation: string,
  physicalValue: number,
  dtype?: DType,
  ctx: EquationContext = {}
): number | null {
  if (!Number.isFinite(physicalValue)) return null;
  const eq = equation.trim();
  const evalFn = (x: number) => tryEvalEquation(eq, x, ctx);

  if (!eq || eq === 'X' || eq === 'x' || eq === '[X]' || eq === '[x]') {
    return physicalValue;
  }

  const tol = 1e-6 * (1 + Math.abs(physicalValue));
  const y0 = evalFn(0);
  const y1 = evalFn(1);
  const y2 = evalFn(2);
  const y10 = evalFn(10);
  const y100 = evalFn(100);
  if (y0 !== null && y1 !== null && y2 !== null && y10 !== null && y100 !== null) {
    const slope = y1 - y0;
    const linScale = 1e-8 * (1 + Math.abs(y100));
    if (
      Number.isFinite(slope) &&
      Math.abs(slope) > 1e-12 &&
      Math.abs(y2 - (y0 + slope * 2)) <= linScale &&
      Math.abs(y10 - (y0 + slope * 10)) <= linScale &&
      Math.abs(y100 - (y0 + slope * 100)) <= linScale
    ) {
      const cand = (physicalValue - y0) / slope;
      const yc = evalFn(cand);
      if (yc !== null && Math.abs(yc - physicalValue) <= tol) {
        return cand;
      }
    }
  }

  const solvePhase = (bounds: { min: number; max: number } | null): number | null => {
    let probeXs: number[];
    if (bounds) {
      probeXs = [];
      if (Number.isFinite(bounds.min) && Math.abs(bounds.min) <= 1e9) probeXs.push(bounds.min);
      for (const p of INVERT_PROBES) {
        if (p >= bounds.min && p <= bounds.max) probeXs.push(p);
      }
      if (Number.isFinite(bounds.max) && Math.abs(bounds.max) <= 1e9) probeXs.push(bounds.max);
      probeXs.sort((a, b) => a - b);
      probeXs = probeXs.filter((v, idx) => idx === 0 || Math.abs(v - probeXs[idx - 1]) > 1e-12);
    } else {
      probeXs = INVERT_PROBES;
    }

    const samples: Array<{ x: number; y: number }> = [];
    for (const p of probeXs) {
      const y = evalFn(p);
      if (y === null) continue;
      if (Math.abs(y - physicalValue) <= tol * 1e-3) {
        return p;
      }
      samples.push({ x: p, y });
    }

    let bestSample: { x: number; err: number } | null = null;
    for (let i = 0; i + 1 < samples.length; i++) {
      const { x: x0, y: s0 } = samples[i];
      const { x: x1, y: s1 } = samples[i + 1];
      if ((x0 < 0 && x1 > 0) || ((x0 < 0) !== (x1 < 0) && (x0 === 0 || x1 === 0))) {
        continue;
      }
      const d0 = s0 - physicalValue;
      const d1 = s1 - physicalValue;
      if (d0 * d1 <= 0) {
        const root = bisectBracket(evalFn, x0, x1, d0, d1, physicalValue, tol);
        if (root !== null) {
          return root;
        }
      }
      if (!bestSample || Math.abs(d0) < bestSample.err) bestSample = { x: x0, err: Math.abs(d0) };
      if (!bestSample || Math.abs(d1) < bestSample.err) bestSample = { x: x1, err: Math.abs(d1) };
    }

    const baseSeeds = [100, 1, -100, 1000, 10, 0];
    const seeds = bounds
      ? (() => {
          const s = baseSeeds.filter((v) => v >= bounds.min && v <= bounds.max);
          const mid =
            0.5 * (Math.max(-1e6, Math.min(1e6, bounds.min)) + Math.max(-1e6, Math.min(1e6, bounds.max)));
          if (!s.some((v) => Math.abs(v - mid) <= 1e-9)) s.push(mid);
          return s;
        })()
      : [...baseSeeds];
    if (bestSample) seeds.unshift(bestSample.x);

    const inBounds = (x: number) => (bounds ? x >= bounds.min - 1e-9 && x <= bounds.max + 1e-9 : true);

    for (const seed of seeds) {
      let x = seed;
      for (let iter = 0; iter < 80; iter++) {
        const y = evalFn(x);
        if (y === null) break;
        const diff = y - physicalValue;
        if (Math.abs(diff) <= tol) {
          if (inBounds(x)) return x;
          break;
        }
        const h = 1e-6 * (1 + Math.abs(x));
        const yp = evalFn(x + h);
        if (yp === null) break;
        const deriv = (yp - y) / h;
        if (!Number.isFinite(deriv) || Math.abs(deriv) < 1e-14) break;
        let step = diff / deriv;
        const maxStep = 1e6 + 4 * Math.abs(x);
        if (Math.abs(step) > maxStep) step = Math.sign(step) * maxStep;
        const nx = x - step;
        if (!Number.isFinite(nx)) break;
        x = nx;
      }
      const fy = evalFn(x);
      if (fy !== null && Math.abs(fy - physicalValue) <= tol * 100 && inBounds(x)) {
        return x;
      }
    }
    return null;
  };

  if (dtype) {
    const b = dtypeNumericBounds(dtype);
    const bounded = solvePhase({ min: b.min, max: b.max });
    if (bounded !== null && Number.isFinite(bounded)) return bounded;
  }
  const unconstrained = solvePhase(null);
  return unconstrained !== null && Number.isFinite(unconstrained) ? unconstrained : null;
}

function quantizeInvertedForDtype(
  equation: string,
  solved: number,
  physicalValue: number,
  dtype: DType,
  ctx: EquationContext
): number {
  const evalFn = (x: number) => tryEvalEquation(equation.trim(), x, ctx);
  const bounds = dtypeNumericBounds(dtype);
  const clamped = Math.max(bounds.min, Math.min(bounds.max, solved));
  if (!bounds.isInteger) return clamped;

  const candidates = [
    Math.max(bounds.min, Math.min(bounds.max, Math.floor(clamped))),
    Math.max(bounds.min, Math.min(bounds.max, Math.round(clamped))),
    Math.max(bounds.min, Math.min(bounds.max, Math.ceil(clamped))),
  ];
  let best = candidates[1];
  let bestErr = Number.POSITIVE_INFINITY;
  for (const cand of candidates) {
    const sy = evalFn(cand);
    if (sy !== null) {
      const err = Math.abs(sy - physicalValue);
      if (err < bestErr) {
        bestErr = err;
        best = cand;
      }
    }
  }
  return best;
}

/**
 * Solves `evalEquation(equation, raw) ≈ physicalValue` and optionally picks the nearest
 * representable integer/float value for `dtype` minimizing forward evaluation error.
 */
export function tryInvertEquation(
  equation: string,
  physicalValue: number,
  dtype?: DType,
  ctx: EquationContext = {}
): number | null {
  const solved = solveRawEquation(equation, physicalValue, dtype, ctx);
  if (solved === null || !Number.isFinite(solved)) {
    return null;
  }
  if (!dtype) return solved;
  return quantizeInvertedForDtype(equation, solved, physicalValue, dtype, ctx);
}

export function invertEquation(
  equation: string,
  physicalValue: number,
  dtype?: DType,
  ctx: EquationContext = {}
): number {
  const solved = tryInvertEquation(equation, physicalValue, dtype, ctx);
  if (solved === null) {
    throw new Error(
      `Failed to invert equation '${equation}' for physical value ${physicalValue}`
    );
  }
  return solved;
}

export function invertEquationStrict(
  equation: string,
  physicalValue: number,
  dtype?: DType,
  ctx: EquationContext = {}
): number {
  const unclipped = solveRawEquation(equation, physicalValue, dtype, ctx);
  if (unclipped === null || !Number.isFinite(unclipped)) {
    throw new Error(
      `Failed to invert equation '${equation}' for physical value ${physicalValue}`
    );
  }
  if (!dtype) return unclipped;
  const bounds = dtypeNumericBounds(dtype);
  const tol = bounds.isInteger ? 1e-6 : 1e-6 * Math.max(1, Math.abs(bounds.max));
  if (unclipped < bounds.min - tol || unclipped > bounds.max + tol) {
    throw new Error(
      `Scaled value ${physicalValue} resolves to raw ${unclipped.toFixed(4)}, outside ${dtype.toUpperCase()} range [${bounds.min}, ${bounds.max}]`
    );
  }
  return quantizeInvertedForDtype(equation, unclipped, physicalValue, dtype, ctx);
}

export function tryInvertEquationStrict(
  equation: string,
  physicalValue: number,
  dtype?: DType,
  ctx: EquationContext = {}
): number | null {
  try {
    return invertEquationStrict(equation, physicalValue, dtype, ctx);
  } catch {
    return null;
  }
}

export function validateFloatRoundtripTs(equation: string, samples?: number[]): boolean {
  const eq = equation.trim();
  if (!eq || eq === 'X' || eq === 'x' || eq === '[X]' || eq === '[x]') return true;
  const points = samples && samples.length > 0 ? samples : [1, 10, 42.5, 100];
  for (const raw of points) {
    const phys = tryEvalEquation(eq, raw);
    if (phys === null) return false;
    const solved = tryInvertEquation(eq, phys);
    if (solved === null) return false;
    const tol = 1e-4 * (1 + Math.abs(raw));
    if (Math.abs(solved - raw) > tol) return false;
  }
  return true;
}

export function detectCircularReferencesTs(
  maps: Array<{
    unique_id?: string | null;
    math_vars?: Array<{ kind: string; link_id?: string | null }>;
    x_axis?: { link_obj_id?: string | null } | null;
    y_axis?: { link_obj_id?: string | null } | null;
  }>
): string[] {
  const graph = new Map<string, string[]>();
  for (const m of maps) {
    if (!m.unique_id) continue;
    const deps: string[] = [];
    for (const v of m.math_vars ?? []) {
      if (v.kind === 'link' && v.link_id) deps.push(v.link_id);
    }
    if (m.x_axis?.link_obj_id) deps.push(m.x_axis.link_obj_id);
    if (m.y_axis?.link_obj_id) deps.push(m.y_axis.link_obj_id);
    if (deps.length > 0) graph.set(m.unique_id, deps);
  }
  const cycles: string[] = [];
  const visited = new Set<string>();
  const active = new Set<string>();
  const dfs = (node: string) => {
    if (active.has(node)) {
      if (!cycles.includes(node)) cycles.push(node);
      return;
    }
    if (visited.has(node)) return;
    visited.add(node);
    active.add(node);
    for (const next of graph.get(node) ?? []) dfs(next);
    active.delete(node);
  };
  for (const k of graph.keys()) dfs(k);
  return cycles;
}
