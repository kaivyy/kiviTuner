import type {
  AxisDef,
  AxisProvenance,
  DType,
  Endian,
  MapDef,
  PatchEntryOp,
  SignatureMatchResult,
  SyncGroupDef,
  ValueLookupTableDef,
  XdfChecksumDef,
  XdfHeaderMeta,
  XdfIncludeDef,
  XdfIncludeOverrideDef,
  XdfMergeDef,
  FunctionDef,
  MathVarDef,
  PatchDef,
} from '../../types/kivi.ts';
import type {
  DefinitionCompatibilityReport,
  WorkspaceMapConfirmationSummary,
} from '../confidenceProvenanceContract.ts';
import type { DetailedContentVerdict } from '../pairVerifyLocal.ts';
import type { IdentityVerification } from '../romIdentityLocal.ts';

export const MAX_TABLE_CELLS = 65536;
export const MAX_AXIS_POINTS = 4096;
export const MAX_LINK_DEPTH = 4;

export interface XdfWorkspacePayload {
  maps: MapDef[];
  patches: PatchDef[];
  checksums: XdfChecksumDef[];
  functions: FunctionDef[];
  header?: XdfHeaderMeta;
  lookup_tables?: ValueLookupTableDef[];
  sync_groups?: SyncGroupDef[];
  includes?: XdfIncludeDef[];
  include_overrides?: XdfIncludeOverrideDef[];
  merges?: XdfMergeDef[];
  signature_match?: SignatureMatchResult | null;
  verification?: DetailedContentVerdict | null;
  identity_verification?: IdentityVerification | null;
  compatibility_report?: DefinitionCompatibilityReport | null;
  map_confirmations?: WorkspaceMapConfirmationSummary | null;
}

export function parsePatchOp(raw?: string): PatchEntryOp {
  const s = (raw ?? '').trim().toUpperCase();
  if (s === '2' || s === 'LOR' || s === 'OR') return 'lor';
  if (s === '3' || s === 'LAND' || s === 'AND') return 'land';
  if (s === '4' || s === 'LXOR' || s === 'XOR') return 'lxor';
  if (s === '5' || s === 'LCLR' || s === 'CLR' || s === 'CLEAR') return 'lclr';
  return 'overwrite';
}

export function parseIntXdf(s: string): number | null {
  const trimmed = s.trim();
  if (!trimmed) return null;
  const neg = trimmed.startsWith('-');
  const body = (neg ? trimmed.slice(1) : trimmed).trim();
  if (!body) return null;
  let val: number;
  if (body.startsWith('0x') || body.startsWith('0X')) {
    val = Number.parseInt(body.slice(2), 16);
  } else if (body.startsWith('$')) {
    val = Number.parseInt(body.slice(1), 16);
  } else if (/^\d+$/.test(body)) {
    val = Number.parseInt(body, 10);
  } else if (/^[0-9a-fA-F]+$/.test(body)) {
    val = Number.parseInt(body, 16);
  } else {
    return null;
  }
  if (!Number.isFinite(val)) return null;
  return neg ? -val : val;
}

export function parseUsizeXdf(s: string): number | null {
  const v = parseIntXdf(s);
  return v === null ? null : Math.max(0, Math.trunc(v));
}

export function parseFloatOpt(s: string): number | null {
  const trimmed = s.trim();
  if (!trimmed) return null;
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

export function normalizeUniqueId(s: string): string {
  const trimmed = s.trim();
  if (!trimmed) return '';
  if (trimmed.startsWith('0x') || trimmed.startsWith('0X')) {
    const n = Number.parseInt(trimmed.slice(2), 16);
    if (Number.isFinite(n)) return `0x${n.toString(16)}`;
  }
  if (/^\d+$/.test(trimmed)) {
    const n = Number.parseInt(trimmed, 10);
    if (Number.isFinite(n)) return `0x${n.toString(16)}`;
  }
  if (/^[0-9a-fA-F]+$/.test(trimmed)) {
    const n = Number.parseInt(trimmed, 16);
    if (Number.isFinite(n)) return `0x${n.toString(16)}`;
  }
  return trimmed.toLowerCase();
}

const XML_NAMED_ENTITIES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
};

export function decodeXmlEntities(str: string): string {
  return str.replace(
    /&#x([0-9a-fA-F]+);|&#([0-9]+);|&(amp|lt|gt|quot|apos);/g,
    (match, hex: string | undefined, dec: string | undefined, named: string | undefined) => {
      if (hex !== undefined) {
        const cp = Number.parseInt(hex, 16);
        return Number.isFinite(cp) && cp >= 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : match;
      }
      if (dec !== undefined) {
        const cp = Number.parseInt(dec, 10);
        return Number.isFinite(cp) && cp >= 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : match;
      }
      return named ? (XML_NAMED_ENTITIES[named] ?? match) : match;
    }
  );
}

export interface StrictXmlAttributesResult {
  attrs: Record<string, string>;
  duplicateKeys: string[];
  malformedReason: string | null;
}

const isXmlSpace = (ch: string): boolean =>
  ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r';

const isXmlNameStart = (ch: string): boolean =>
  (ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z') || ch === '_' || ch === ':';

const isXmlNameChar = (ch: string): boolean =>
  isXmlNameStart(ch) || (ch >= '0' && ch <= '9') || ch === '-' || ch === '.';

export function parseStrictXmlAttributes(attrText: string): StrictXmlAttributesResult {
  const attrs: Record<string, string> = {};
  const duplicateKeys: string[] = [];
  let malformedReason: string | null = null;
  let pos = 0;
  const len = attrText.length;

  while (pos < len) {
    while (pos < len && isXmlSpace(attrText[pos])) pos += 1;
    if (pos >= len) break;

    if (!isXmlNameStart(attrText[pos])) {
      malformedReason = `unexpected character '${attrText[pos]}' in attribute name`;
      break;
    }
    const nameStart = pos;
    pos += 1;
    while (pos < len && isXmlNameChar(attrText[pos])) pos += 1;
    const rawKey = attrText.slice(nameStart, pos);

    while (pos < len && isXmlSpace(attrText[pos])) pos += 1;
    if (pos >= len || attrText[pos] !== '=') {
      malformedReason = `attribute '${rawKey}' must be followed by '='`;
      break;
    }
    pos += 1;

    while (pos < len && isXmlSpace(attrText[pos])) pos += 1;
    if (pos >= len || (attrText[pos] !== '"' && attrText[pos] !== "'")) {
      malformedReason = `attribute '${rawKey}' value must be enclosed in quotes`;
      break;
    }
    const quote = attrText[pos];
    pos += 1;
    const valStart = pos;
    const closeIdx = attrText.indexOf(quote, valStart);
    if (closeIdx < 0) {
      malformedReason = `attribute '${rawKey}' is missing closing quote`;
      break;
    }
    const rawVal = attrText.slice(valStart, closeIdx);
    pos = closeIdx + 1;

    if (pos < len && !isXmlSpace(attrText[pos])) {
      malformedReason = `missing whitespace after attribute '${rawKey}'`;
      break;
    }

    const upperKey = rawKey.toUpperCase();
    if (Object.prototype.hasOwnProperty.call(attrs, upperKey)) {
      if (!duplicateKeys.includes(upperKey)) {
        duplicateKeys.push(upperKey);
      }
      if (malformedReason === null) {
        malformedReason = `duplicate attribute '${rawKey}' in kiviTuner metadata element`;
      }
    }
    attrs[upperKey] = decodeXmlEntities(rawVal);
  }

  return { attrs, duplicateKeys, malformedReason };
}

export function parseAttributes(attrText: string): Record<string, string> {
  const attrs: Record<string, string> = {};
  const re = /([a-zA-Z0-9_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(attrText)) !== null) {
    attrs[m[1].toUpperCase()] = decodeXmlEntities(m[2] ?? m[3] ?? '');
  }
  return attrs;
}

export function parseTypeFlags(flags: number, bits: number): {
  dtype: DType;
  endian: Endian;
  columnMajor: boolean;
} {
  const signed = (flags & 0x01) !== 0;
  const littleEndian = (flags & 0x02) !== 0;
  const columnMajor = (flags & 0x04) !== 0;
  const isFloat = (flags & 0x10000) !== 0;
  const endian: Endian = littleEndian ? 'little' : 'big';

  let dtype: DType;
  if (isFloat && bits === 32) {
    dtype = 'f32';
  } else if (bits === 16) {
    dtype = signed ? 'i16' : 'u16';
  } else if (bits === 32) {
    dtype = signed ? 'i32' : 'u32';
  } else {
    dtype = signed ? 'i8' : 'u8';
  }

  return { dtype, endian, columnMajor };
}

export function applyBaseOffset(addr: number, offset: number, subtract: number): number {
  const v = subtract !== 0 ? addr - offset : addr + offset;
  return Math.max(0, Math.trunc(v));
}

export function applyBaseOffsetCheckedTs(
  addr: number,
  offset: number,
  subtract: boolean
): number {
  if (offset === 0) return addr;
  const adjusted = subtract ? addr - offset : addr + offset;
  if (!Number.isSafeInteger(adjusted) || adjusted < 0) {
    throw new Error(
      `BASEOFFSET ${adjusted < 0 ? 'underflow' : 'overflow'}: address 0x${addr.toString(16).toUpperCase()} with ${subtract ? '-' : '+'}${offset} yields ${adjusted}`
    );
  }
  return adjusted;
}

export function decodeHexBytes(hexStr: string): number[] {
  const clean = hexStr.replace(/[^0-9a-fA-F]/g, '');
  const out: number[] = [];
  for (let i = 0; i + 1 < clean.length; i += 2) {
    out.push(Number.parseInt(clean.slice(i, i + 2), 16));
  }
  return out;
}

export function normalizeChecksumExactBits(raw: number): number | null {
  if (raw === 8 || raw === 16 || raw === 32 || raw === 64) return raw;
  return null;
}

export function normalizeChecksumByteOrBitSizeStrict(raw: number): number | null {
  if (raw === 1) return 8;
  if (raw === 2) return 16;
  if (raw === 4) return 32;
  if (raw === 8 || raw === 16 || raw === 32 || raw === 64) return raw;
  return null;
}

export function normalizeChecksumBits(raw: number): number {
  return normalizeChecksumByteOrBitSizeStrict(raw) ?? 8;
}

export function effectiveAxisProvenance(axis: AxisDef | null | undefined): AxisProvenance {
  if (!axis || !axis.provenance) return 'missing';
  if (axis.provenance === 'rom_backed' && axis.address <= 0) {
    return !axis.labels_from_rom &&
      ((axis.labels && axis.labels.length > 0) || (axis.values && axis.values.length > 0))
      ? 'fixed'
      : 'missing';
  }
  if (axis.provenance === 'fixed' && axis.labels_from_rom) {
    return 'missing';
  }
  return axis.provenance;
}

export function extractAxisBreakpoints(
  labels: Array<{ idx: number; val: string }>,
  indexcount: number | null
): number[] {
  if (indexcount === null || indexcount < 1 || indexcount > MAX_AXIS_POINTS) return [];
  if (labels.length !== indexcount) return [];
  const ordered: Array<number | null> = new Array(indexcount).fill(null);
  for (const { idx, val } of labels) {
    if (idx < 0 || idx >= indexcount || ordered[idx] !== null) return [];
    const trimmed = val.trim();
    if (!trimmed) return [];
    const parsed = Number(trimmed);
    if (!Number.isFinite(parsed)) return [];
    ordered[idx] = parsed;
  }
  if (ordered.some((v) => v === null)) return [];
  return ordered as number[];
}

export function buildLiteralAxisLabels(
  labels: Array<{ idx: number; val: string }>,
  len: number
): string[] {
  if (labels.length === 0) return [];
  const maxIdx = labels.reduce((m, l) => Math.max(m, l.idx), 0);
  const targetLen = Math.min(MAX_AXIS_POINTS, Math.max(len, maxIdx + 1));
  const out = new Array<string>(targetLen).fill('');
  for (const { idx, val } of labels) {
    if (idx >= 0 && idx < targetLen) out[idx] = val.trim();
  }
  while (out.length > Math.max(len, 1) && out[out.length - 1] === '') {
    out.pop();
  }
  return out.some((s) => s !== '') ? out : [];
}

export function resolveJoinedCategory(catMems: Array<{ level: number; name: string }>, fallback: string): string {
  if (catMems.length > 0) {
    const sorted = [...catMems].sort((a, b) => a.level - b.level);
    const parts: string[] = [];
    for (const item of sorted) {
      const clean = item.name.trim();
      if (clean && !parts.includes(clean)) parts.push(clean);
    }
    if (parts.length > 0) return parts.join(' / ');
  }
  return fallback.trim() || 'Other';
}

export type ParsedProvenanceMeta =
  | { kind: 'absent' }
  | { kind: 'valid'; provenance: AxisProvenance; unverified: boolean }
  | { kind: 'invalid'; reason: string };

function parseProvenanceToken(raw: string): AxisProvenance | null {
  switch (raw.trim().toLowerCase()) {
    case 'rom_backed':
      return 'rom_backed';
    case 'fixed':
      return 'fixed';
    case 'virtual':
      return 'virtual';
    case 'inferred':
      return 'inferred';
    case 'missing':
      return 'missing';
    case 'unsupported':
      return 'unsupported';
    default:
      return null;
  }
}

export function recordAxisKiviMeta(
  axis: AxisDraft,
  attrs: Record<string, string>,
  rawAttrText?: string
): void {
  if (axis.id === 'z') return;
  if (axis.kiviProvenance.kind === 'invalid') {
    return;
  }

  let effectiveAttrs = attrs;
  if (rawAttrText !== undefined) {
    const strict = parseStrictXmlAttributes(rawAttrText);
    if (strict.duplicateKeys.length > 0) {
      const dupKey = strict.duplicateKeys[0];
      axis.kiviProvenance = {
        kind: 'invalid',
        reason:
          dupKey === 'PROVENANCE'
            ? 'duplicate provenance attribute in kiviTuner metadata element'
            : `duplicate attribute '${dupKey.toLowerCase()}' in kiviTuner metadata element`,
      };
      return;
    }
    if (strict.malformedReason !== null) {
      axis.kiviProvenance = {
        kind: 'invalid',
        reason: `malformed kiviTuner provenance metadata attributes: ${strict.malformedReason}`,
      };
      return;
    }
    effectiveAttrs = strict.attrs;
  }

  const rawVal = effectiveAttrs.PROVENANCE;
  const trimmed = rawVal !== undefined ? rawVal.trim() : '';
  const rawVerified = effectiveAttrs.VERIFIED;
  let verifiedResult: { ok: true; unverified: boolean } | { ok: false; reason: string };
  if (rawVerified === undefined) {
    verifiedResult = { ok: true, unverified: false };
  } else {
    const vNorm = rawVerified.trim().toLowerCase();
    if (vNorm === 'true') {
      verifiedResult = { ok: true, unverified: false };
    } else if (vNorm === 'false') {
      verifiedResult = { ok: true, unverified: true };
    } else {
      verifiedResult = {
        ok: false,
        reason: `unknown kiviTuner axis verified flag '${rawVerified.trim()}'`,
      };
    }
  }
  const nextResult:
    | { ok: true; provenance: AxisProvenance; unverified: boolean }
    | { ok: false; reason: string } =
    trimmed.length === 0
      ? {
          ok: false,
          reason: 'malformed kiviTuner provenance metadata: missing provenance attribute',
        }
      : !verifiedResult.ok
        ? { ok: false, reason: verifiedResult.reason }
        : (() => {
            const parsed = parseProvenanceToken(trimmed);
            return parsed !== null
              ? { ok: true, provenance: parsed, unverified: verifiedResult.unverified }
              : { ok: false, reason: `unknown kiviTuner axis provenance '${trimmed}'` };
          })();

  if (!nextResult.ok) {
    axis.kiviProvenance = { kind: 'invalid', reason: nextResult.reason };
    return;
  }
  if (axis.kiviProvenance.kind === 'absent') {
    axis.kiviProvenance = {
      kind: 'valid',
      provenance: nextResult.provenance,
      unverified: nextResult.unverified,
    };
    return;
  }
  if (axis.kiviProvenance.provenance !== nextResult.provenance) {
    axis.kiviProvenance = {
      kind: 'invalid',
      reason: `conflicting duplicate kiviTuner axis provenance metadata (${axis.kiviProvenance.provenance} vs ${nextResult.provenance})`,
    };
    return;
  }
  axis.kiviProvenance = {
    kind: 'invalid',
    reason: `duplicate kiviTuner axis provenance metadata (${axis.kiviProvenance.provenance})`,
  };
}

export interface AxisDraft {
  id: string;
  address: number;
  addressExplicit: boolean;
  rows: number;
  cols: number;
  rowsExplicit: boolean;
  colsExplicit: boolean;
  bits: number;
  flags: number;
  majorStrideBits: number;
  minorStrideBits: number;
  equation: string;
  unit: string;
  decimals: number;
  hasEmbeddedData: boolean;
  labels: Array<{ idx: number; val: string }>;
  indexcount: number | null;
  embedType: number | null;
  linkObjId: string;
  daLinkId: string;
  outputType: number;
  minVal: number | null;
  maxVal: number | null;
  baseFlags: number;
  visLevel: number;
  fineStep: number | null;
  coarseStep: number | null;
  dataType: number | null;
  unitType: number | null;
  mathVars: MathVarDef[];
  kiviProvenance: ParsedProvenanceMeta;
}

export function createAxisDraft(id: string, defaultBits = 8): AxisDraft {
  return {
    id,
    address: 0,
    addressExplicit: false,
    rows: 1,
    cols: 1,
    rowsExplicit: false,
    colsExplicit: false,
    bits: defaultBits,
    flags: 0,
    majorStrideBits: 0,
    minorStrideBits: 0,
    equation: 'X',
    unit: '',
    decimals: 2,
    hasEmbeddedData: false,
    labels: [],
    indexcount: null,
    embedType: null,
    linkObjId: '',
    daLinkId: '',
    outputType: 1,
    minVal: null,
    maxVal: null,
    baseFlags: 0,
    visLevel: 0,
    fineStep: null,
    coarseStep: null,
    dataType: null,
    unitType: null,
    mathVars: [],
    kiviProvenance: { kind: 'absent' },
  };
}

export function finalizeAxis(
  axis: AxisDraft,
  fallbackLen: number,
  baseOffset: number,
  baseSubtract: number
): AxisDef {
  const { dtype, endian } = parseTypeFlags(axis.flags, axis.bits);
  const rawLen =
    axis.cols > 1
      ? axis.cols
      : axis.rows > 1
        ? axis.rows
        : axis.indexcount !== null
          ? Math.max(1, axis.indexcount)
          : Math.max(1, fallbackLen);
  const length = Math.min(MAX_AXIS_POINTS, rawLen);

  const shiftedAddress =
    axis.hasEmbeddedData && axis.addressExplicit
      ? applyBaseOffset(axis.address, baseOffset, baseSubtract)
      : axis.address;

  const literalLabels = buildLiteralAxisLabels(axis.labels, length);
  const values = extractAxisBreakpoints(axis.labels, axis.indexcount);
  const hasLabels = literalLabels.length > 0 || values.length > 0;

  const linkedFn = axis.embedType === 2 && Boolean(axis.linkObjId);
  const linkedTbl = axis.embedType === 3 && Boolean(axis.linkObjId);
  const romBackedDirect = !linkedFn && !linkedTbl && axis.hasEmbeddedData && shiftedAddress > 0;

  let source: AxisDef['source'] = 'external';
  let provenance: AxisProvenance = 'missing';
  let provenanceUnverified = false;
  let address = 0;
  let stateReason: string | null = null;

  const meta = axis.kiviProvenance;
  if (meta.kind === 'absent') {
    if (linkedFn) {
      source = 'linked_function';
      provenance = 'rom_backed';
      provenanceUnverified = true;
      address = shiftedAddress;
    } else if (linkedTbl) {
      source = 'linked_table';
      provenance = 'rom_backed';
      provenanceUnverified = true;
      address = shiftedAddress;
    } else if (romBackedDirect) {
      source = 'internal_pure';
      provenance = 'rom_backed';
      provenanceUnverified = true;
      address = shiftedAddress;
    } else if (hasLabels) {
      source = 'external';
      provenance = 'fixed';
      if (values.length === 0 && literalLabels.length > 0) {
        stateReason = 'fixed non-numeric or uncounted XDF axis labels';
      }
    } else if ((axis.embedType === 2 || axis.embedType === 3) && !axis.linkObjId) {
      source = 'external';
      provenance = 'missing';
      stateReason = 'linked axis missing linkobjid';
    } else if (length > 1 || axis.hasEmbeddedData) {
      source = 'external';
      provenance = length > 1 ? 'virtual' : 'missing';
      stateReason =
        length > 1
          ? 'virtual index axis (no ROM breakpoint address)'
          : 'axis has no ROM breakpoint address or fixed labels';
    } else {
      source = 'external';
      provenance = 'missing';
      stateReason = 'axis has no breakpoint definition';
    }
  } else if (meta.kind === 'invalid') {
    source = 'external';
    provenance = 'unsupported';
    address = 0;
    stateReason = meta.reason;
  } else if (meta.provenance === 'inferred') {
    source = 'external';
    provenance = 'inferred';
    address = axis.hasEmbeddedData && axis.addressExplicit ? shiftedAddress : 0;
    stateReason = 'Heuristically inferred axis from blind scan; verify against ECU definition';
  } else if (meta.provenance === 'rom_backed') {
    if (linkedFn) {
      source = 'linked_function';
      provenance = 'rom_backed';
      provenanceUnverified = meta.unverified;
      address = shiftedAddress;
    } else if (linkedTbl) {
      source = 'linked_table';
      provenance = 'rom_backed';
      provenanceUnverified = meta.unverified;
      address = shiftedAddress;
    } else if (romBackedDirect) {
      source = 'internal_pure';
      provenance = 'rom_backed';
      provenanceUnverified = meta.unverified;
      address = shiftedAddress;
    } else if (hasLabels) {
      source = 'external';
      provenance = 'fixed';
      address = 0;
      stateReason =
        'XDF metadata marked rom_backed without a valid non-zero ROM address; preserving fixed labels (ROM access blocked)';
    } else {
      source = 'external';
      provenance = 'missing';
      address = 0;
      stateReason =
        'XDF metadata marked rom_backed without a valid non-zero ROM address (ROM access blocked)';
    }
  } else if (meta.provenance === 'fixed') {
    source = 'external';
    provenance = 'fixed';
    address = 0;
    if (values.length === 0 && literalLabels.length > 0) {
      stateReason = 'fixed non-numeric or uncounted XDF axis labels';
    }
  } else if (meta.provenance === 'virtual') {
    source = 'external';
    provenance = 'virtual';
    address = 0;
    stateReason = 'virtual index axis (no ROM breakpoint address)';
  } else if (meta.provenance === 'missing') {
    source = 'external';
    provenance = 'missing';
    address = 0;
    stateReason =
      (axis.embedType === 2 || axis.embedType === 3) && !axis.linkObjId
        ? 'linked axis missing linkobjid'
        : 'axis has no ROM breakpoint address or fixed labels';
  } else {
    source = 'external';
    provenance = 'unsupported';
    address = 0;
    stateReason = 'unsupported axis representation';
  }

  return {
    address,
    length,
    dtype,
    endian,
    scaling: {
      equation: axis.equation,
      unit: axis.unit,
      decimals: axis.decimals,
    },
    values,
    source,
    link_obj_id: axis.linkObjId || null,
    major_stride_bits: axis.majorStrideBits === axis.bits ? 0 : axis.majorStrideBits,
    minor_stride_bits: axis.minorStrideBits === axis.bits ? 0 : axis.minorStrideBits,
    labels: literalLabels,
    output_type: axis.outputType,
    min_val: axis.minVal,
    max_val: axis.maxVal,
    use_low_range: false,
    use_high_range: false,
    da_link_id: axis.daLinkId || null,
    base_flags: axis.baseFlags,
    read_only: (axis.baseFlags & 0x02) !== 0,
    vis_level: axis.visLevel,
    fine_step: axis.fineStep,
    coarse_step: axis.coarseStep,
    data_type: axis.dataType,
    unit_type: axis.unitType,
    math_vars: axis.mathVars,
    provenance,
    provenance_unverified: provenanceUnverified,
    raw_values: [],
    state_reason: stateReason,
    conversion_error: null,
    labels_from_rom: false,
  };
}

export function checkEncryptedXdfBytes(bytes: Uint8Array): void {
  if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
  }
}

