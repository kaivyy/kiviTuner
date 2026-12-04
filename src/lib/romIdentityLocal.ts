/**
 * Browser-parity mirror of `crates/kivi-scanner/src/rom_identity.rs`.
 * Performs variant-safe ROM <-> definition identity comparison without 6-char
 * sliding-window prefix collisions.
 */

export type IdentityStatus = 'confirmed' | 'conflict' | 'family_match_unverified' | 'unknown';

export interface IdentityToken {
  offset: number;
  token: string;
  is_wildcard: boolean;
}

export interface IdentityVerification {
  status: IdentityStatus;
  matched_token: string | null;
  rom_tokens: string[];
  definition_tokens: string[];
  conflict_detail: string | null;
  reason: string;
}

const MIN_TOKEN_LEN = 6;
const KEIHIN_MODELS = new Set([
  'MKH', 'MKF', 'MKN', 'MJE', 'MGZ', 'MJW', 'MGP', 'MJC', 'N1A', 'MEL', 'MEE', 'MFL',
  'MFN', 'MGJ', 'MFJ', 'MGM', 'K64', 'K61', 'K26', 'KYJ', 'KYK', 'KPP', 'KWW', 'K16',
  'KZL', 'KVB', 'KZV', 'KYZ', 'K03', 'KN6',
]);
const VAG_PREFIXES = ['03L', '04L', '06A', '036', '038', '03G', '074', '8E0', '8K0', '8S0', '4G0'];
const REGION_SUFFIXES = ['US', 'EU', 'JP', 'UK', 'AU', 'CA'];

export function normaliseIdentityText(text: string): string {
  return text.replace(/[^A-Za-z0-9]/g, '').toUpperCase();
}

function trimSeparators(run: string): string {
  return run.replace(/^[^A-Za-z0-9*]+|[^A-Za-z0-9*]+$/g, '');
}

function stripWildcardTail(run: string): { clean: string; wildcard: boolean } {
  const star = run.indexOf('*');
  if (star >= 0) {
    return { clean: trimSeparators(run.slice(0, star)), wildcard: true };
  }
  return { clean: trimSeparators(run), wildcard: false };
}

function looksLikePartNumber(run: string): boolean {
  const t = trimSeparators(run);
  if (t.length < MIN_TOKEN_LEN) return false;
  if (!/^[A-Za-z0-9\-_ .]+$/.test(t)) return false;
  let digits = 0;
  let letters = 0;
  for (let i = 0; i < t.length; i++) {
    const ch = t[i];
    if (ch >= '0' && ch <= '9') digits += 1;
    else if ((ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z')) letters += 1;
  }
  if (digits + letters === 0) return false;
  const ratio = digits / (digits + letters);
  return ratio >= 0.15 && ratio <= 0.92 && letters <= 12;
}

export function extractRomIdentityTokensLocal(rom: Uint8Array): IdentityToken[] {
  const out: IdentityToken[] = [];
  let start = 0;
  let cur = '';
  const pushRun = (off: number, raw: string) => {
    const { clean, wildcard } = stripWildcardTail(raw);
    if (looksLikePartNumber(clean)) {
      const norm = normaliseIdentityText(clean);
      if (norm.length >= MIN_TOKEN_LEN) {
        out.push({ offset: off, token: norm, is_wildcard: wildcard });
      }
    }
  };
  for (let i = 0; i < rom.length; i++) {
    const b = rom[i];
    if (b >= 0x20 && b <= 0x7e) {
      if (cur.length === 0) start = i;
      cur += String.fromCharCode(b);
    } else if (cur.length > 0) {
      pushRun(start, cur);
      cur = '';
    }
  }
  if (cur.length > 0) {
    pushRun(start, cur);
  }
  if (out.some((t) => t.token.startsWith('32990'))) {
    return out.filter((t) => !t.token.startsWith('32920'));
  }
  return out;
}

function pushUniqueDefToken(out: IdentityToken[], token: string): void {
  if (token.length >= MIN_TOKEN_LEN && !out.some((t) => t.token === token)) {
    out.push({ offset: 0, token, is_wildcard: false });
  }
}

export function extractDefinitionIdentityTokensLocal(
  filename: string,
  title: string
): IdentityToken[] {
  const out: IdentityToken[] = [];
  const lastDot = filename.lastIndexOf('.');
  const stem = lastDot > 0 ? filename.slice(0, lastDot) : filename;

  for (const source of [stem, title]) {
    if (!source) continue;
    const whole = normaliseIdentityText(source);
    if (whole.length >= MIN_TOKEN_LEN && /[A-Z]/.test(whole) && /\d/.test(whole)) {
      pushUniqueDefToken(out, whole);
    }
    for (const compound of source.split(/[^A-Za-z0-9\-_]+/)) {
      const trimmed = trimSeparators(compound);
      if (looksLikePartNumber(trimmed)) {
        pushUniqueDefToken(out, normaliseIdentityText(trimmed));
      }
      const up = trimmed.toUpperCase();
      const idx = up.indexOf('38770-');
      if (idx >= 0) {
        const segs = up.slice(idx).split(/[-_]/).slice(0, 3);
        if (segs.length === 3 && segs[1] && segs[2]) {
          const hondaPn = normaliseIdentityText(`${segs[0]}${segs[1]}${segs[2]}`);
          if (hondaPn.length >= 10) {
            pushUniqueDefToken(out, hondaPn);
          }
        }
      }
    }
    for (const piece of source.split(/[^A-Za-z0-9]+/)) {
      const digitCount = (piece.match(/\d/g) ?? []).length;
      if (digitCount >= 2 && looksLikePartNumber(piece)) {
        pushUniqueDefToken(out, normaliseIdentityText(piece));
      }
    }
  }
  return out;
}

function stripOptionalRegionSuffix(defNorm: string): string {
  for (const suf of REGION_SUFFIXES) {
    if (defNorm.length > 8 && defNorm.endsWith(suf)) {
      return defNorm.slice(0, defNorm.length - suf.length);
    }
  }
  return defNorm;
}

function tokensConfirmMatch(r: IdentityToken, d: IdentityToken): string | null {
  const rt = r.token;
  const dt = d.token;
  if (rt.length < MIN_TOKEN_LEN || dt.length < MIN_TOKEN_LEN) return null;
  if (rt === dt) return rt;
  if (r.is_wildcard && rt.length >= 8 && dt.startsWith(rt)) return rt;
  const dtBase = stripOptionalRegionSuffix(dt);
  if (!r.is_wildcard && (dt.endsWith(rt) || dtBase.endsWith(rt))) return rt;
  if (rt.includes(dt) && !r.is_wildcard) return dt;
  if (dt.startsWith('MS4') && dt.length >= 8) {
    const core = dt.slice(2);
    if (core.length >= MIN_TOKEN_LEN && /^\d+$/.test(core) && rt.includes(core)) {
      return core;
    }
  }
  return null;
}

type StructuredOemId =
  | { kind: 'suzuki_32990'; key: string }
  | { kind: 'suzuki_5jcz'; key: string }
  | { kind: 'honda_38770'; model: string; key: string }
  | { kind: 'honda_internal'; model: string; key: string }
  | { kind: 'honda_shindengen'; key: string }
  | { kind: 'bosch_hwsw'; key: string }
  | { kind: 'vag_part'; key: string }
  | { kind: 'bmw_prog'; key: string }
  | { kind: 'subaru_denso'; key: string };

function classifyStructuredOemId(tok: string): StructuredOemId | null {
  if (tok.startsWith('32990') && tok.length >= 9) {
    return { kind: 'suzuki_32990', key: stripOptionalRegionSuffix(tok) };
  }
  if (tok.startsWith('5JCZ') && tok.length >= 8) {
    return { kind: 'suzuki_5jcz', key: tok.slice(0, 8) };
  }
  if (tok.startsWith('38770') && tok.length >= 11) {
    const rest = tok.slice(5);
    if (/^[A-Z][A-Z0-9]{2}/.test(rest)) {
      return { kind: 'honda_38770', model: rest.slice(0, 3), key: tok };
    }
  }
  if (tok.length === 7 && KEIHIN_MODELS.has(tok.slice(0, 3)) && /\d/.test(tok.slice(3))) {
    return { kind: 'honda_internal', model: tok.slice(0, 3), key: tok };
  }
  if (
    (tok.startsWith('SH850') || tok.startsWith('DH850') || tok.startsWith('SV850')) &&
    tok.length >= 8
  ) {
    return { kind: 'honda_shindengen', key: tok };
  }
  if (
    tok.length === 10 &&
    (tok.startsWith('0261') ||
      tok.startsWith('0281') ||
      tok.startsWith('1037') ||
      tok.startsWith('1039') ||
      tok.startsWith('10SW')) &&
    (tok.match(/\d/g) ?? []).length >= 8
  ) {
    return { kind: 'bosch_hwsw', key: tok };
  }
  if (
    tok.length >= 9 &&
    tok.length <= 12 &&
    VAG_PREFIXES.some((p) => tok.startsWith(p)) &&
    /^\d{6}$/.test(tok.slice(3, 9))
  ) {
    return { kind: 'vag_part', key: tok };
  }
  if (
    (tok.length === 14 && tok.startsWith('0000') && /^[0-9A-F]+$/.test(tok)) ||
    (tok.length >= 6 &&
      tok.length <= 8 &&
      (tok.startsWith('MS4') || tok.startsWith('4300')) &&
      (tok.match(/\d/g) ?? []).length >= 4)
  ) {
    return { kind: 'bmw_prog', key: tok };
  }
  if (tok.length === 8 && (tok.startsWith('A2Z') || tok.startsWith('A2W')) && /\d/.test(tok)) {
    return { kind: 'subaru_denso', key: tok };
  }
  return null;
}

export function compareIdentityDetailedLocal(
  rom: Uint8Array,
  filename: string,
  title: string
): IdentityVerification {
  const romTokens = extractRomIdentityTokensLocal(rom);
  const defTokens = extractDefinitionIdentityTokensLocal(filename, title);
  const romList = romTokens.map((t) => t.token);
  const defList = defTokens.map((t) => t.token);

  if (romTokens.length === 0 || defTokens.length === 0) {
    return {
      status: 'unknown',
      matched_token: null,
      rom_tokens: romList,
      definition_tokens: defList,
      conflict_detail: null,
      reason: 'ROM or definition did not expose comparable ECU part tokens',
    };
  }

  for (const r of romTokens) {
    for (const d of defTokens) {
      const hit = tokensConfirmMatch(r, d);
      if (hit) {
        return {
          status: 'confirmed',
          matched_token: hit,
          rom_tokens: romList,
          definition_tokens: defList,
          conflict_detail: null,
          reason: `Confirmed ECU/variant token match (${hit})`,
        };
      }
    }
  }

  const romStruct = romTokens
    .map((t) => classifyStructuredOemId(t.token))
    .filter((v): v is StructuredOemId => v !== null);
  const defStruct = defTokens
    .map((t) => classifyStructuredOemId(t.token))
    .filter((v): v is StructuredOemId => v !== null);

  if (romStruct.length === 0 || defStruct.length === 0) {
    return {
      status: 'unknown',
      matched_token: null,
      rom_tokens: romList,
      definition_tokens: defList,
      conflict_detail: null,
      reason: 'Definition or ROM uses non-OEM descriptive labels; identity unverified',
    };
  }

  const hondaCrossScheme =
    romStruct.some(
      (r) =>
        r.kind === 'honda_internal' &&
        defStruct.some((d) => d.kind === 'honda_38770' && d.model === r.model)
    ) &&
    !romStruct.some((r) => r.kind === 'honda_38770') &&
    !defStruct.some((d) => d.kind === 'honda_internal');

  if (hondaCrossScheme) {
    return {
      status: 'family_match_unverified',
      matched_token: null,
      rom_tokens: romList,
      definition_tokens: defList,
      conflict_detail: null,
      reason:
        'Honda model family matches internal ROM code, awaiting content/axis verification for exact variant',
    };
  }

  const detail = `ROM [${romStruct.map((s) => s.key).join(', ')}] conflicts with definition [${defStruct.map((s) => s.key).join(', ')}]`;
  return {
    status: 'conflict',
    matched_token: null,
    rom_tokens: romList,
    definition_tokens: defList,
    conflict_detail: detail,
    reason: detail,
  };
}
