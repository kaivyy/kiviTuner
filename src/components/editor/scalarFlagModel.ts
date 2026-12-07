import type { DType, MapDef } from '../../types/kivi.ts';

export interface BitFlagItem {
  bit: number;
  mask: number;
  maskHex: string;
  enabled: boolean;
}

export interface RawValueFormats {
  hex: string;
  dec: string;
  bin: string;
}

/**
 * Returns `true` when `mapDef` represents a 1x1 Scalar or Bitmask Flag parameter rather than a 1D curve or 2D calibration table.
 */
export function isScalarOrFlagMap(mapDef: MapDef | null | undefined): boolean {
  return Boolean(mapDef && mapDef.rows === 1 && mapDef.cols === 1);
}

/**
 * Returns `true` when a 1x1 parameter is configured as a bitmask switch/flag.
 */
export function isBitmaskFlagMap(mapDef: MapDef | null | undefined): boolean {
  if (!isScalarOrFlagMap(mapDef) || !mapDef) return false;
  if (mapDef.kind === 'flag' || (mapDef.bit_mask !== null && mapDef.bit_mask !== undefined)) {
    return true;
  }
  const unit = (mapDef.scaling.unit || '').trim().toLowerCase();
  const cat = (mapDef.category || '').toLowerCase();
  const eq = (mapDef.scaling.equation || '').toLowerCase();
  if (unit.includes('bitmask') || unit.includes('flag') || eq.includes('&')) {
    return true;
  }
  // Do not treat 1x1 scalars carrying continuous engineering units inside mixed folders
  // such as "Limiters & Flags" as bitmask flags without an explicit bit_mask or kind.
  const continuousUnits = new Set([
    'rpm', 'ms', 'us', 'deg', '°', 'kpa', 'bar', 'psi', 'nm', '%', 'v', 'mv',
    'afr', 'lambda', 'c', 'f', '°c', '°f', 'km/h', 'mph', 'g/s', 'mg/stk', 'hz', 'a',
  ]);
  if (unit && continuousUnits.has(unit)) {
    return false;
  }
  return cat.includes('flag') || cat.includes('switch');
}

/** Returns integer bit width (`8`, `16`, or `32`) for `dtype`. */
export function dtypeBitWidth(dtype: DType): 8 | 16 | 32 {
  if (dtype === 'u8' || dtype === 'i8') return 8;
  if (dtype === 'u16' || dtype === 'i16') return 16;
  return 32;
}

/**
 * Decodes an integer scalar into MSB-first bit entries (`Bit N..0`) for 8-, 16-, or 32-bit bitmasks.
 */
export function decodeBitmask(value: number, bitWidth: 8 | 16 | 32 = 8): BitFlagItem[] {
  const intBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  const hexPad = bitWidth / 4;
  const items: BitFlagItem[] = [];
  for (let bit = bitWidth - 1; bit >= 0; bit--) {
    const bitMask = 1n << BigInt(bit);
    const numMask = Number(bitMask);
    items.push({
      bit,
      mask: numMask,
      maskHex: `0x${numMask.toString(16).toUpperCase().padStart(hexPad, '0')}`,
      enabled: (intBig & bitMask) !== 0n,
    });
  }
  return items;
}

/** Converts an unsigned bit pattern (`0..2^width-1`) into the signed/unsigned raw number for `dtype`. */
export function unsignedBitsToDtypeRaw(value: number | bigint, dtype: DType): number {
  if (dtype === 'f32') {
    return typeof value === 'bigint' ? Number(value) : Number(value);
  }
  const bits = dtypeBitWidth(dtype);
  const rawBig =
    typeof value === 'bigint'
      ? value
      : BigInt(Number.isFinite(value) ? Math.trunc(value) : 0);
  if (dtype === 'i8' || dtype === 'i16' || dtype === 'i32') {
    return Number(BigInt.asIntN(bits, rawBig));
  }
  return Number(BigInt.asUintN(bits, rawBig));
}

/** Toggles bit `bitIndex` on `value` within an unsigned 8-, 16-, or 32-bit bitmask. */
export function toggleBitValue(value: number, bitIndex: number, bitWidth: 8 | 16 | 32 = 8): number {
  const baseBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  if (!Number.isInteger(bitIndex) || bitIndex < 0 || bitIndex >= bitWidth) {
    return Number(baseBig);
  }
  return Number(BigInt.asUintN(bitWidth, baseBig ^ (1n << BigInt(bitIndex))));
}

/** Toggles a multi-bit or single-bit mask on `value` preserving all outside bits. */
export function toggleMaskBits(value: number, mask: number, bitWidth: 8 | 16 | 32 = 8): number {
  const baseBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  const maskBig = BigInt.asUintN(bitWidth, BigInt(Math.trunc(mask) >>> 0));
  if (maskBig === 0n) return Number(baseBig);
  const allSet = (baseBig & maskBig) === maskBig;
  const nextBig = allSet ? baseBig & ~maskBig : baseBig | maskBig;
  return Number(BigInt.asUintN(bitWidth, nextBig));
}

/**
 * Parses a numeric scalar or lookup entry value supporting decimal floats and `0x`/`-0x` hex literals.
 */
export function parseFlexibleNumericInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^-?0x[0-9a-f]+$/i.test(trimmed)) {
    const neg = trimmed.startsWith('-');
    const hex = trimmed.replace(/^-?0x/i, '');
    const mag = Number.parseInt(hex, 16);
    if (!Number.isFinite(mag)) return null;
    return neg ? -mag : mag;
  }
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

/**
 * Returns whether manual scalar/flag bitmask buttons may mutate the ROM parameter.
 * When `disableArbitraryInput` (`0x04`) is paired with a `VALUELOOKUP` table, direct
 * unvalidated bit toggling is locked to prevent non-enumerated values.
 */
export function canMutateScalarOrFlagBits(options: {
  readOnly: boolean;
  disableArbitraryInput: boolean;
  hasLookup: boolean;
}): boolean {
  if (options.readOnly) return false;
  if (options.disableArbitraryInput && options.hasLookup) return false;
  return true;
}

/** Formats a numeric value across synchronized Hex, Decimal, and Binary representations. */
export function formatRawRepresentations(value: number, dtype: DType): RawValueFormats {
  if (!Number.isFinite(value)) {
    return { hex: '--', dec: '--', bin: '--' };
  }
  const bits = dtypeBitWidth(dtype);
  const hexDigits = bits / 4;
  if (dtype === 'f32') {
    const buf = new ArrayBuffer(4);
    const dv = new DataView(buf);
    dv.setFloat32(0, value, false);
    const u32 = dv.getUint32(0, false);
    return {
      hex: `0x${u32.toString(16).toUpperCase().padStart(8, '0')}`,
      dec: value.toFixed(4),
      bin: u32.toString(2).padStart(32, '0'),
    };
  }
  const unsigned = BigInt.asUintN(bits, BigInt(Math.trunc(value)));
  return {
    hex: `0x${unsigned.toString(16).toUpperCase().padStart(hexDigits, '0')}`,
    dec: String(Math.round(value)),
    bin: unsigned.toString(2).padStart(bits === 32 ? 16 : bits, '0'),
  };
}

const DEFAULT_SCALAR_WRITE_ERROR = 'Failed to apply scalar change. ROM was not modified.';
const INTERNAL_PANIC_SCALAR_ERROR =
  'Internal backend error prevented scalar update. ROM was not modified.';
const KNOWN_POSIX_ROOTS =
  'root|home|Users|tmp|var|etc|usr|opt|mnt|srv|Volumes|private|app|workspace|data|media|run|proc|sys|dev|Library|Applications|System';
const KNOWN_FILE_EXTS =
  'bin|rom|xdf|a2l|dam|kp|kp2|ols|olsx|hex|s19|srec|mot|vbf|sgo|rs|ts|tsx|js|jsx|mjs|cjs|json|toml|xml|ini|csv|md|log|txt|kiviproj|exe|dll|so|dylib|elf|bak|ori|mod|tmp';
const UNQUOTED_REPO_DIRS = 'src-tauri|crates|node_modules|packages|dist|docs|scripts|tests|build|builds';
const SRC_REPO_SUBDIRS = 'components|stores|hooks|lib|commands|types|testUtils|styles';
const TARGET_ARTIFACT_DIRS = 'debug|release|x86_64|aarch64|wasm|doc|tmp';
const SEP = '(?:\\\\\\\\|[\\\\/])';
const WORD_CHARS = '[A-Za-z0-9._()~@+&%-]';
const EXT_END_BOUNDARY = "(?=[\\s:,)'\"`\\]}]|$)";
const EXT_AFTER_STOPWORDS =
  '(?:at|and|or|to|from|with|for|in|on|by|is|was|via|as|into|onto|of|vs|when|while|because|offset)';
const PROSE_BREAK_WORDS =
  '(?:from|because|while|when|where|cannot|failed|error|denied|blocked|locked|invalid|missing|reading|writing|opening|saving|exceeded|mismatch|offset)';

// Allow folder tokens containing extensions (e.g. "backup.bin files\") when followed by more
// path tokens rather than prose stopwords or a fresh path root.
const FOLDER_WORD = `(?:(?!0x[0-9a-f]+\\b)(?!${PROSE_BREAK_WORDS}\\b)(?:(?![A-Za-z0-9._()~@+&%-]*\\.(?:${KNOWN_FILE_EXTS})${EXT_END_BOUNDARY})${WORD_CHARS}+|${WORD_CHARS}+\\.(?:${KNOWN_FILE_EXTS})(?!\\s+(?:${EXT_AFTER_STOPWORDS}\\b|[A-Za-z]:|[\\\\/]|~))))`;
const SPACED_FOLDER_SEG = `${FOLDER_WORD}(?: ${FOLDER_WORD}){0,12}`;
const NO_EXT_TAIL_WORD = `(?:(?!0x[0-9a-f]+\\b)(?!${PROSE_BREAK_WORDS}\\b)(?![A-Za-z0-9._()~@+&%-]*\\.(?:${KNOWN_FILE_EXTS})${EXT_END_BOUNDARY})${WORD_CHARS}+)`;
const SPACED_FILE_EXT_TAIL = `(?:(?:${NO_EXT_TAIL_WORD} ){1,12}${WORD_CHARS}+\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?)`;
const SPACED_FILE_TAIL = `(?:${SPACED_FILE_EXT_TAIL}|[^\\s:,)'"\`\\]}]+(?::\\d+(?::\\d+)?)?)`;
const SINGLE_OR_SPACED_EXT_TAIL = `(?:${SPACED_FILE_EXT_TAIL}|${WORD_CHARS}+\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?|${WORD_CHARS}*[A-Za-z_.]${WORD_CHARS}*:\\d+(?::\\d+)?)`;

const POSIX_ROOT_RE = new RegExp(`^\\/(?:${KNOWN_POSIX_ROOTS})(?:\\/|$)`, 'i');
const QUOTED_PATH_RE = new RegExp(
  `^(?:file:\\/\\/|\\/\\/[^/\\s]+\\/[^/]|[A-Za-z]:[\\\\/]|(?:\\\\\\\\|\\\\)[A-Za-z0-9._-]+\\\\[^\\\\]|~[\\\\/]|\\.\\.?[\\\\/]|target\\/(?:${TARGET_ARTIFACT_DIRS})\\/|src\\/(?:(?:${SRC_REPO_SUBDIRS})\\/|[^/]*\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?$|[^/]*[A-Za-z_.][^/]*:\\d+(?::\\d+)?$)|(?:${UNQUOTED_REPO_DIRS})[\\\\/](?:[^/\\\\]+[\\\\/]|[^/\\\\]+\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?$|[^/\\\\]*[A-Za-z_.][^/\\\\]*:\\d+(?::\\d+)?$)|(?!(?:target\\/actual|src\\/dest|min\\/max|km\\/h)(?:\\/|$))(?:[^\\r\\n/\\\\]+[\\\\/])+[^\\r\\n/\\\\]*(?:[A-Za-z._-][^\\r\\n/\\\\]*)?(?:\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?|:\\d+(?::\\d+)?)$|\\/(?:(?:${KNOWN_POSIX_ROOTS})(?:\\/|$)|[^/\\s]+\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?$|[^/\\r\\n]+\\/(?:[^/\\r\\n]*\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?$|[^/\\r\\n]+\\/[^/\\r\\n]|[^/\\r\\n]*[A-Za-z_.][^/\\r\\n]*:\\d+(?::\\d+)?$)))`,
  'i'
);

const BOUNDARY = "(^|[\\s(\\[{\"'`=:,;@])";
const FILE_URI_UNQUOTED_RE = new RegExp(
  `file:\\/\\/(?:\\/?[A-Za-z]:${SEP}|\\/|[^\\s/:,)'"\`\\]}]+\\/)(?:${SPACED_FOLDER_SEG}${SEP})*${SPACED_FILE_TAIL}`,
  'gi'
);
const WIN_SPACED_UNQUOTED_RE = new RegExp(
  `[A-Za-z]:${SEP}(?:${SPACED_FOLDER_SEG}${SEP})*${SPACED_FILE_TAIL}`,
  'gi'
);
const WIN_UNQUOTED_RE = new RegExp(
  `[A-Za-z]:(?:\\\\\\\\|\\\\|\\/[A-Za-z0-9._~$@-])[^\\s:,)'"\`\\]}]*(?::\\d+(?::\\d+)?)?`,
  'gi'
);
const UNC_UNQUOTED_RE = new RegExp(
  `(?<![A-Za-z]:)\\\\\\\\[A-Za-z0-9._-]+(?:\\\\\\\\|\\\\)(?:${SPACED_FOLDER_SEG}(?:\\\\\\\\|\\\\))*${SPACED_FILE_TAIL}`,
  'gi'
);
const DOUBLE_SLASH_NET_UNQUOTED_RE = new RegExp(
  `${BOUNDARY}(\\/\\/[A-Za-z0-9._-]+\\/(?:${SPACED_FOLDER_SEG}\\/)*${SPACED_FILE_TAIL})`,
  'gi'
);
const HOME_UNQUOTED_RE = new RegExp(
  `${BOUNDARY}(~${SEP}(?:${SPACED_FOLDER_SEG}${SEP})*${SPACED_FILE_TAIL})`,
  'gi'
);
const JSON_ESCAPED_POSIX_RE = new RegExp(
  `${BOUNDARY}\\\\\\/(?:${KNOWN_POSIX_ROOTS})(?:\\\\\\/[^\\s:,)'"\`\\]}]+)+`,
  'gi'
);
const POSIX_SPACED_UNQUOTED_RE = new RegExp(
  `${BOUNDARY}(\\/(?:(?:${KNOWN_POSIX_ROOTS})(?:\\/${SPACED_FOLDER_SEG})*(?:\\/${SPACED_FILE_TAIL}|\\/)|(?:${SPACED_FOLDER_SEG}\\/)+${SINGLE_OR_SPACED_EXT_TAIL}))`,
  'gi'
);
const POSIX_UNQUOTED_RE = new RegExp(
  `${BOUNDARY}(\\/(?:(?:${KNOWN_POSIX_ROOTS})(?:\\/[^\\s:,)'"\`\\]}]+)+|[^\\s/]+\\/(?:[^\\s/]+\\/[^\\s:,)'"\`\\]}]+|[^\\s/]*\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?|[^\\s/]*[A-Za-z_.][^\\s/]*:\\d+(?::\\d+)?)|[A-Za-z0-9._-]+\\.(?:${KNOWN_FILE_EXTS})(?::\\d+(?::\\d+)?)?))`,
  'gi'
);
const REPO_UNQUOTED_RE = new RegExp(
  `${BOUNDARY}(?!(?:target\\/actual|src\\/dest|min\\/max|km\\/h)(?:\\/|[\\s:,)'"\`\\]}]|$))((?:(?:\\.\\.?${SEP})+[^\\s:,)'"\`\\]}]+|target\\/(?:${TARGET_ARTIFACT_DIRS})\\/[^\\s:,)'"\`\\]}]+|src\\/(?:(?:${SRC_REPO_SUBDIRS})\\/(?:[A-Za-z0-9._@+-]+\\/)*[A-Za-z0-9._@+-]*|[A-Za-z0-9._@+-]+(?:\\.(?:${KNOWN_FILE_EXTS})(?::\\d+)*|:[0-9]+(?::[0-9]+)?))|(?:${UNQUOTED_REPO_DIRS})${SEP}(?:(?:${SPACED_FOLDER_SEG}${SEP})*${SINGLE_OR_SPACED_EXT_TAIL}|(?:[A-Za-z0-9._@+-]+${SEP})+[A-Za-z0-9._@+-]*|[A-Za-z0-9._@+-]+(?::\\d+))|(?:${NO_EXT_TAIL_WORD}${SEP})(?:${SPACED_FOLDER_SEG}${SEP})*${SINGLE_OR_SPACED_EXT_TAIL})(?::\\d+)*)`,
  'gi'
);

function formatStructuredErrorObject(obj: Record<string, unknown>): string | null {
  const keys = ['message', 'detail', 'error', 'reason', 'code'] as const;
  const parts: string[] = [];
  if (typeof obj.code === 'string' && obj.code.trim()) {
    parts.push(obj.code.trim());
  }
  for (const key of keys) {
    if (key === 'code') continue;
    const val = obj[key];
    if (typeof val === 'string' && val.trim() && !parts.includes(val.trim())) {
      parts.push(val.trim());
    }
  }
  if (parts.length > 0) {
    return parts.join(': ');
  }
  const toStr = obj.toString;
  if (typeof toStr === 'function' && toStr !== Object.prototype.toString) {
    const customText = String(toStr.call(obj)).trim();
    if (customText && customText !== '[object Object]') {
      return customText;
    }
  }
  return null;
}

function collectRawErrorSegments(raw: unknown): string[] {
  if (raw === null || raw === undefined) return [];
  const segments: string[] = [];
  const visited = new Set<unknown>();
  let current: unknown = raw;
  for (let depth = 0; depth < 6 && current !== null && current !== undefined; depth += 1) {
    if (typeof current === 'object') {
      if (visited.has(current)) break;
      visited.add(current);
    }
    if (current instanceof Error) {
      if (current.message.trim()) segments.push(current.message);
      current = (current as Error & { cause?: unknown }).cause;
    } else if (typeof current === 'object') {
      const record = current as Record<string, unknown>;
      const extracted = formatStructuredErrorObject(record);
      if (extracted) segments.push(extracted);
      current = 'cause' in record ? record.cause : undefined;
    } else {
      const text = typeof current === 'string' ? current : String(current);
      if (text.trim()) segments.push(text);
      break;
    }
  }
  return segments;
}

function scrubQuotedPaths(input: string): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    const ch = input[i];
    const isContraction =
      ch === "'" &&
      i > 0 &&
      /[A-Za-z0-9]/.test(input[i - 1]) &&
      i + 1 < input.length &&
      /[A-Za-z0-9]/.test(input[i + 1]);
    if (isContraction || (ch !== '"' && ch !== "'" && ch !== '`')) {
      out += ch;
      i += 1;
      continue;
    }
    const quote = ch;
    let j = i + 1;
    let foundClose = false;
    while (j < input.length) {
      const c = input[j];
      if (c === '\\' && j + 1 < input.length) {
        j += 2;
        continue;
      }
      if (c === quote) {
        foundClose = true;
        break;
      }
      if (c === '\r' || c === '\n') {
        break;
      }
      j += 1;
    }
    if (!foundClose) {
      out += ch;
      i += 1;
      continue;
    }
    const rawInner = input.slice(i + 1, j);
    const normalizedInner = rawInner
      .replace(/\\\//g, '/')
      .replace(/\\\\/g, '\\')
      .replace(/\\(["'`])/g, '$1')
      .trim();
    if (QUOTED_PATH_RE.test(normalizedInner) || POSIX_ROOT_RE.test(normalizedInner)) {
      out += `${quote}[path]${quote}`;
    } else {
      out += `${quote}${rawInner}${quote}`;
    }
    i = j + 1;
  }
  return out;
}

function stripStackAndSanitizeSegment(segment: string): { text: string; isPanic: boolean } {
  const lines = segment.split(/\r?\n/);
  const kept: string[] = [];
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (/^\s*(?:stack backtrace:|note:\s*run with\s+`?RUST_BACKTRACE)/i.test(line)) {
      break;
    }
    if (
      i > 0 &&
      /^\s*at\s+(?:async\s+)?(?:\S+\s*\(|file:\/\/|node:|<anonymous>|[^\s:]+:\d+:\d+)/i.test(line)
    ) {
      continue;
    }
    if (/^\s*\d+:\s+0x[0-9a-f]+\s+-/i.test(line)) {
      continue;
    }
    const trimmed = line.trim();
    if (trimmed) kept.push(trimmed);
  }
  const joined = kept.join(' ');
  if (/\bthread\s+'[^']+'\s+panicked\s+at\b/i.test(joined) || /\bpanicked\s+at\b/i.test(joined)) {
    return { text: INTERNAL_PANIC_SCALAR_ERROR, isPanic: true };
  }

  const afterQuoted = scrubQuotedPaths(joined);
  const scrubbed = afterQuoted
    .replace(FILE_URI_UNQUOTED_RE, '[path]')
    .replace(WIN_SPACED_UNQUOTED_RE, '[path]')
    .replace(WIN_UNQUOTED_RE, '[path]')
    .replace(UNC_UNQUOTED_RE, '[path]')
    .replace(DOUBLE_SLASH_NET_UNQUOTED_RE, '$1[path]')
    .replace(HOME_UNQUOTED_RE, '$1[path]')
    .replace(JSON_ESCAPED_POSIX_RE, '$1[path]')
    .replace(POSIX_SPACED_UNQUOTED_RE, '$1[path]')
    .replace(POSIX_UNQUOTED_RE, '$1[path]')
    .replace(REPO_UNQUOTED_RE, '$1[path]')
    .replace(/\s+/g, ' ')
    .trim();

  return { text: scrubbed, isPanic: false };
}

/**
 * Formats a write/revert/axis error for safe UI display with a caller-specified fallback.
 * Strips JS stack frames, Rust panic/backtrace locations, and filesystem paths.
 */
export function formatWriteErrorMessage(
  raw: unknown,
  defaultFallback: string = DEFAULT_SCALAR_WRITE_ERROR
): string {
  const segments = collectRawErrorSegments(raw);
  if (segments.length === 0) {
    return defaultFallback;
  }

  const sanitizedParts: string[] = [];
  for (const seg of segments) {
    const { text, isPanic } = stripStackAndSanitizeSegment(seg);
    if (isPanic) {
      return INTERNAL_PANIC_SCALAR_ERROR;
    }
    if (text && !sanitizedParts.includes(text)) {
      sanitizedParts.push(text);
    }
  }

  const combined = sanitizedParts.join(': ').trim();
  if (!combined) {
    return defaultFallback;
  }
  return combined.length > 220 ? `${combined.slice(0, 217)}...` : combined;
}

/**
 * Formats a scalar/flag write or revert error for safe UI display.
 * Strips JS stack frames, Rust panic/backtrace locations, and filesystem paths.
 */
export function formatScalarWriteErrorMessage(raw: unknown): string {
  return formatWriteErrorMessage(raw, DEFAULT_SCALAR_WRITE_ERROR);
}
