/**
 * Strict O(N) ROM ASCII/run indexing and 6-mode signature matching.
 */

import type {
  RomAsciiToken,
  RomPrintableRun,
  SignatureMatchMode,
  SignatureSpec,
} from './classifierSchema.ts';

const MAX_WILDCARD_STAR_SPAN = 16;


export function isAsciiAlnum(code: number): boolean {
  return (
    (code >= 0x30 && code <= 0x39) ||
    (code >= 0x41 && code <= 0x5a) ||
    (code >= 0x61 && code <= 0x7a)
  );
}

export function isAsciiDigit(ch: string): boolean {
  const c = ch.charCodeAt(0);
  return c >= 0x30 && c <= 0x39;
}

function isTokenByte(b: number): boolean {
  return isAsciiAlnum(b) || b === 0x2d /* - */ || b === 0x5f /* _ */ || b === 0x2e /* . */;
}

function decodeAsciiSlice(bytes: Uint8Array, start: number, end: number): string {
  let out = '';
  for (let i = start; i < end; i++) {
    out += String.fromCharCode(bytes[i]);
  }
  return out;
}

function trimEdgeDotsHyphens(raw: string): { trimmed: string; lead: number } {
  let s = 0;
  let e = raw.length;
  while (s < e && (raw[s] === '.' || raw[s] === '-')) s++;
  while (e > s && (raw[e - 1] === '.' || raw[e - 1] === '-')) e--;
  return { trimmed: raw.slice(s, e), lead: s };
}

function normalizeWs(input: string): string {
  return input.trim().replace(/[\s]+/g, ' ');
}

export function normaliseToken(text: string): string {
  let out = '';
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (isAsciiAlnum(code)) {
      out += text[i].toUpperCase();
    }
  }
  return out;
}

export function parseMaskedHexPattern(patternStr: string): (number | null)[] | string {
  const parts = patternStr.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) {
    return 'Pattern cannot be empty';
  }
  const tokens: (number | null)[] = [];
  for (const part of parts) {
    if (part === '??' || part === '?') {
      tokens.push(null);
    } else if (/^[0-9a-fA-F]{1,2}$/.test(part)) {
      tokens.push(Number.parseInt(part, 16));
    } else {
      return 'Invalid hexadecimal byte in pattern';
    }
  }
  return tokens;
}

export function validateWildcardSignature(pattern: string): string | null {
  if (!pattern) {
    return 'wildcard pattern cannot be empty';
  }
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern.charCodeAt(i);
    if (c <= 0x20 || c === 0x7f) {
      return `wildcard pattern '${pattern}' cannot contain whitespace or control chars`;
    }
  }
  if (!/^[A-Za-z0-9\-_.*?]+$/.test(pattern)) {
    return `wildcard pattern '${pattern}' contains disallowed characters`;
  }
  if (pattern.includes('**')) {
    return `wildcard pattern '${pattern}' cannot contain consecutive '**'`;
  }
  let literalAlnum = 0;
  for (let i = 0; i < pattern.length; i++) {
    if (isAsciiAlnum(pattern.charCodeAt(i))) literalAlnum++;
  }
  if (literalAlnum < 3) {
    return `wildcard pattern '${pattern}' must contain at least 3 literal alphanumeric characters`;
  }
  if (literalAlnum * 2 < pattern.length) {
    return `wildcard pattern '${pattern}' literal ratio is below 50%`;
  }
  const hyphenIdx = pattern.indexOf('-');
  if (hyphenIdx !== -1) {
    const genPrefix = pattern.slice(0, hyphenIdx);
    if (genPrefix.includes('*') || genPrefix.includes('?') || genPrefix.length < 3) {
      return `wildcard pattern '${pattern}' cannot place wildcards inside generation prefix '${genPrefix}'`;
    }
  }
  if (pattern.includes('*') || pattern.includes('?')) {
    let prefixAlnum = 0;
    for (let i = 0; i < pattern.length; i++) {
      const ch = pattern[i];
      if (ch === '*' || ch === '?') break;
      if (isAsciiAlnum(ch.charCodeAt(0))) prefixAlnum++;
    }
    if (prefixAlnum < 3) {
      return `wildcard pattern '${pattern}' must start with at least 3 literal alphanumeric characters`;
    }
  }
  return null;
}

export function validateSignatureSpec(spec: SignatureSpec): string | null {
  if (!spec || typeof spec !== 'object') {
    return 'signature spec must be an object';
  }
  if (spec.min_occurrences === 0) {
    return 'signature min_occurrences must be >= 1';
  }
  if (spec.min_len != null && spec.max_len != null && spec.min_len > spec.max_len) {
    return `signature min_len (${spec.min_len}) > max_len (${spec.max_len})`;
  }
  if (spec.addr_min != null && spec.addr_max != null && spec.addr_min > spec.addr_max) {
    return `signature addr_min (0x${spec.addr_min.toString(16).toUpperCase()}) > addr_max (0x${spec.addr_max.toString(16).toUpperCase()})`;
  }

  let effectiveMode: SignatureMatchMode = spec.mode;
  if (spec.mode === 'contextual') {
    const ctxPatterns = spec.context_patterns ?? [];
    if (ctxPatterns.length === 0) {
      return 'contextual signature requires at least one context pattern';
    }
    const pm = spec.primary_mode ?? 'exact_token';
    if (pm === 'contextual') {
      return 'contextual signature primary_mode cannot be contextual';
    }
    for (const ctx of ctxPatterns) {
      if (ctx.mode === 'contextual') {
        return 'nested contextual patterns are not permitted';
      }
      const err = validateSignatureSpec(ctx);
      if (err) return err;
    }
    effectiveMode = pm;
  }

  switch (effectiveMode) {
    case 'exact_token': {
      const p = spec.normalize_whitespace ? normalizeWs(spec.pattern) : spec.pattern.trim();
      if (p.length < 2 || p.length > 128) {
        return `exact token pattern '${spec.pattern}' must be between 2 and 128 characters`;
      }
      return null;
    }
    case 'anchored_prefix':
    case 'anchored_suffix': {
      const p = spec.pattern.trim();
      if (p.length < 2 || p.length > 128) {
        return `anchored signature '${spec.pattern}' must be between 2 and 128 characters`;
      }
      return null;
    }
    case 'explicit_wildcard':
      return validateWildcardSignature(spec.pattern.trim());
    case 'binary_pattern': {
      const parsed = parseMaskedHexPattern(spec.pattern);
      if (typeof parsed === 'string') {
        return `invalid binary signature '${spec.pattern}': ${parsed}`;
      }
      if (parsed.length > 256) {
        return 'binary signature exceeds 256 bytes';
      }
      const minLit = Math.max(1, spec.min_literal_bytes ?? 2);
      const litCount = parsed.filter((b) => b !== null).length;
      if (litCount < minLit) {
        return `binary signature '${spec.pattern}' has ${litCount} literal byte(s), fewer than required ${minLit}`;
      }
      return null;
    }
    default:
      return 'invalid contextual signature state';
  }
}

export function extractRomAsciiIndex(rom: Uint8Array): {
  tokens: RomAsciiToken[];
  runs: RomPrintableRun[];
} {
  const tokens: RomAsciiToken[] = [];
  const runs: RomPrintableRun[] = [];

  let tokStart: number | null = null;
  let runStart: number | null = null;

  for (let idx = 0; idx < rom.length; idx++) {
    const b = rom[idx];
    const isTok = isTokenByte(b);
    const isPrint = b >= 0x20 && b <= 0x7e;

    if (tokStart === null && isTok) {
      tokStart = idx;
    } else if (tokStart !== null && !isTok) {
      if (idx - tokStart >= 2) {
        const raw = decodeAsciiSlice(rom, tokStart, idx);
        const { trimmed, lead } = trimEdgeDotsHyphens(raw);
        if (trimmed.length >= 2) {
          tokens.push({
            offset: tokStart + lead,
            raw: trimmed,
            upper: trimmed.toUpperCase(),
          });
        }
      }
      tokStart = null;
    }

    if (runStart === null && isPrint) {
      runStart = idx;
    } else if (runStart !== null && !isPrint) {
      if (idx - runStart >= 3) {
        const raw = decodeAsciiSlice(rom, runStart, idx);
        const trimmed = raw.trim();
        if (trimmed.length >= 2) {
          const lead = raw.length - raw.trimStart().length;
          runs.push({
            offset: runStart + lead,
            raw: trimmed,
            upper: trimmed.toUpperCase(),
          });
        }
      }
      runStart = null;
    }
  }

  if (tokStart !== null && rom.length - tokStart >= 2) {
    const raw = decodeAsciiSlice(rom, tokStart, rom.length);
    const { trimmed, lead } = trimEdgeDotsHyphens(raw);
    if (trimmed.length >= 2) {
      tokens.push({
        offset: tokStart + lead,
        raw: trimmed,
        upper: trimmed.toUpperCase(),
      });
    }
  }
  if (runStart !== null && rom.length - runStart >= 3) {
    const raw = decodeAsciiSlice(rom, runStart, rom.length);
    const trimmed = raw.trim();
    if (trimmed.length >= 2) {
      const lead = raw.length - raw.trimStart().length;
      runs.push({
        offset: runStart + lead,
        raw: trimmed,
        upper: trimmed.toUpperCase(),
      });
    }
  }

  return { tokens, runs };
}

export function boundedGlobMatch(pat: string, txt: string, pi = 0, ti = 0, depth = 0): boolean {
  if (depth > 64) return false;
  if (pi === pat.length) return ti === txt.length;
  const ch = pat[pi];
  if (ch === '?') {
    return ti < txt.length && boundedGlobMatch(pat, txt, pi + 1, ti + 1, depth + 1);
  }
  if (ch === '*') {
    const maxTake = Math.min(txt.length - ti, MAX_WILDCARD_STAR_SPAN);
    for (let take = 0; take <= maxTake; take++) {
      if (boundedGlobMatch(pat, txt, pi + 1, ti + take, depth + 1)) {
        return true;
      }
    }
    return false;
  }
  return ti < txt.length && txt[ti] === ch && boundedGlobMatch(pat, txt, pi + 1, ti + 1, depth + 1);
}

function lenInBounds(len: number, minLen?: number | null, maxLen?: number | null): boolean {
  return (minLen == null || len >= minLen) && (maxLen == null || len <= maxLen);
}

function offsetInBounds(off: number, addrMin?: number | null, addrMax?: number | null): boolean {
  return (addrMin == null || off >= addrMin) && (addrMax == null || off <= addrMax);
}

function collectPrimaryMatchOffsets(
  rom: Uint8Array,
  tokens: RomAsciiToken[],
  runs: RomPrintableRun[],
  spec: SignatureSpec,
  mode: SignatureMatchMode
): number[] {
  const offsets: number[] = [];
  const caseSens = Boolean(spec.case_sensitive);
  const normWs = Boolean(spec.normalize_whitespace);

  switch (mode) {
    case 'exact_token': {
      const pat = normWs ? normalizeWs(spec.pattern) : spec.pattern.trim();
      const patCmp = caseSens ? pat : pat.toUpperCase();
      if (/\s/.test(pat)) {
        for (const r of runs) {
          const base = caseSens ? r.raw : r.upper;
          const hay = normWs ? normalizeWs(base) : base;
          let from = 0;
          while (from < hay.length) {
            const pos = hay.indexOf(patCmp, from);
            if (pos === -1) break;
            const e = pos + patCmp.length;
            const sOk = pos === 0 || !isAsciiAlnum(hay.charCodeAt(pos - 1));
            const eOk = e === hay.length || !isAsciiAlnum(hay.charCodeAt(e));
            const absOff = r.offset + pos;
            if (
              sOk &&
              eOk &&
              lenInBounds(pat.length, spec.min_len, spec.max_len) &&
              offsetInBounds(absOff, spec.addr_min, spec.addr_max)
            ) {
              offsets.push(absOff);
            }
            from = Math.max(e, from + 1);
          }
        }
      } else {
        for (const t of tokens) {
          if (
            !lenInBounds(t.raw.length, spec.min_len, spec.max_len) ||
            !offsetInBounds(t.offset, spec.addr_min, spec.addr_max)
          ) {
            continue;
          }
          const cand = caseSens ? t.raw : t.upper;
          if (cand === patCmp) offsets.push(t.offset);
        }
      }
      break;
    }
    case 'anchored_prefix': {
      const pat = spec.pattern.trim();
      const patCmp = caseSens ? pat : pat.toUpperCase();
      for (const t of tokens) {
        if (
          !lenInBounds(t.raw.length, spec.min_len, spec.max_len) ||
          !offsetInBounds(t.offset, spec.addr_min, spec.addr_max)
        ) {
          continue;
        }
        const cand = caseSens ? t.raw : t.upper;
        if (cand.startsWith(patCmp)) offsets.push(t.offset);
      }
      break;
    }
    case 'anchored_suffix': {
      const pat = spec.pattern.trim();
      const patCmp = caseSens ? pat : pat.toUpperCase();
      for (const t of tokens) {
        if (
          !lenInBounds(t.raw.length, spec.min_len, spec.max_len) ||
          !offsetInBounds(t.offset, spec.addr_min, spec.addr_max)
        ) {
          continue;
        }
        const cand = caseSens ? t.raw : t.upper;
        if (cand.endsWith(patCmp)) offsets.push(t.offset);
      }
      break;
    }
    case 'explicit_wildcard': {
      const pat = spec.pattern.trim();
      const patCmp = caseSens ? pat : pat.toUpperCase();
      for (const t of tokens) {
        if (
          !lenInBounds(t.raw.length, spec.min_len, spec.max_len) ||
          !offsetInBounds(t.offset, spec.addr_min, spec.addr_max)
        ) {
          continue;
        }
        const cand = caseSens ? t.raw : t.upper;
        if (boundedGlobMatch(patCmp, cand)) offsets.push(t.offset);
      }
      break;
    }
    case 'binary_pattern': {
      const parsed = parseMaskedHexPattern(spec.pattern);
      if (typeof parsed !== 'string') {
        const start = Math.min(spec.addr_min ?? 0, rom.length);
        const end =
          spec.addr_max != null
            ? Math.min(spec.addr_max + parsed.length, rom.length)
            : rom.length;
        if (start + parsed.length <= end) {
          let pos = start;
          const limit = end - parsed.length;
          while (pos <= limit) {
            let matched = true;
            for (let i = 0; i < parsed.length; i++) {
              const exp = parsed[i];
              if (exp !== null && rom[pos + i] !== exp) {
                matched = false;
                break;
              }
            }
            if (matched) {
              if (offsetInBounds(pos, spec.addr_min, spec.addr_max)) {
                offsets.push(pos);
              }
              pos += Math.max(parsed.length, 1);
            } else {
              pos += 1;
            }
          }
        }
      }
      break;
    }
    case 'contextual':
      break;
  }
  return offsets;
}

export function evalSignatureSpec(
  rom: Uint8Array,
  tokens: RomAsciiToken[],
  runs: RomPrintableRun[],
  spec: SignatureSpec
): boolean {
  if (validateSignatureSpec(spec) !== null) return false;
  const minOcc = Math.max(1, spec.min_occurrences ?? 1);
  if (spec.mode === 'contextual') {
    const pm = spec.primary_mode ?? 'exact_token';
    const primaryOffsets = collectPrimaryMatchOffsets(rom, tokens, runs, spec, pm);
    if (primaryOffsets.length < minOcc) return false;
    const ctxPatterns = spec.context_patterns ?? [];
    const ctxOffsetsList: number[][] = [];
    for (const ctx of ctxPatterns) {
      const offs = collectPrimaryMatchOffsets(rom, tokens, runs, ctx, ctx.mode);
      if (offs.length < Math.max(1, ctx.min_occurrences ?? 1)) return false;
      ctxOffsetsList.push(offs);
    }
    let validPrimary = 0;
    for (const po of primaryOffsets) {
      const ok = ctxOffsetsList.every((cOffs) =>
        spec.context_window_bytes != null
          ? cOffs.some((co) => Math.abs(co - po) <= (spec.context_window_bytes as number))
          : cOffs.length > 0
      );
      if (ok) validPrimary++;
    }
    return validPrimary >= minOcc;
  }
  return collectPrimaryMatchOffsets(rom, tokens, runs, spec, spec.mode).length >= minOcc;
}

export function evalLegacyAsciiStrict(
  rom: Uint8Array,
  tokens: RomAsciiToken[],
  text: string
): boolean {
  const q = text.trim();
  if (q.length < 3) return false;
  const up = q.toUpperCase();
  if (up === '0261' || up === '0281') {
    return tokens.some((t) => {
      if (t.raw.length !== 10 || !t.upper.startsWith(up)) return false;
      let digits = 0;
      for (const ch of t.upper) {
        if (isAsciiDigit(ch)) digits++;
      }
      return digits >= 8;
    });
  }

  const qBytes: number[] = [];
  for (let i = 0; i < up.length; i++) qBytes.push(up.charCodeAt(i));

  const eqUpperAt = (start: number): boolean => {
    for (let j = 0; j < qBytes.length; j++) {
      let b = rom[start + j];
      if (b >= 0x61 && b <= 0x7a) b -= 32;
      if (b !== qBytes[j]) return false;
    }
    return true;
  };

  if (up.endsWith('-') || up.endsWith('.')) {
    for (let i = 0; i + qBytes.length <= rom.length; i++) {
      if (eqUpperAt(i) && (i === 0 || !isAsciiAlnum(rom[i - 1]))) {
        return true;
      }
    }
    return false;
  }

  for (let i = 0; i + qBytes.length <= rom.length; i++) {
    if (!eqUpperAt(i)) continue;
    const leftOk = i === 0 || !isAsciiAlnum(rom[i - 1]);
    const rightIdx = i + qBytes.length;
    const rightOk = rightIdx === rom.length || !isAsciiAlnum(rom[rightIdx]);
    if (leftOk && rightOk) return true;
  }
  return false;
}

export function evalLegacyPatternStrict(rom: Uint8Array, pattern: string): boolean {
  const parsed = parseMaskedHexPattern(pattern);
  if (typeof parsed === 'string') return false;
  if (parsed.length > 256 || parsed.filter((b) => b !== null).length < 2) return false;
  if (rom.length < parsed.length) return false;
  for (let pos = 0; pos <= rom.length - parsed.length; pos++) {
    let ok = true;
    for (let i = 0; i < parsed.length; i++) {
      const exp = parsed[i];
      if (exp !== null && rom[pos + i] !== exp) {
        ok = false;
        break;
      }
    }
    if (ok) return true;
  }
  return false;
}
