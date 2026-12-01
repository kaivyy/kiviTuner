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

export function decodeXmlEntities(str: string): string {
  return str
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&')
    .replace(/&#(\d+);/g, (_, d) => String.fromCharCode(Number.parseInt(d, 10)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCharCode(Number.parseInt(h, 16)));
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

export function normalizeChecksumBits(raw: number): number {
  if (raw === 1 || raw === 2 || raw === 4) return raw * 8;
  if (raw === 8 || raw === 16 || raw === 32 || raw === 64) return raw;
  return 8;
}

export function effectiveAxisProvenance(axis: AxisDef | null | undefined): AxisProvenance {
  if (!axis) return 'missing';
  if (axis.provenance && axis.provenance !== 'missing') {
    return axis.provenance;
  }
  if (axis.address > 0) return 'rom_backed';
  if ((axis.labels && axis.labels.length > 0) || (axis.values && axis.values.length > 0)) {
    return 'fixed';
  }
  if (
    axis.source === 'internal_pure' ||
    axis.source === 'linked_function' ||
    axis.source === 'linked_table'
  ) {
    return 'rom_backed';
  }
  return 'missing';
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
}

export function createAxisDraft(id: string): AxisDraft {
  return {
    id,
    address: 0,
    addressExplicit: false,
    rows: 1,
    cols: 1,
    rowsExplicit: false,
    colsExplicit: false,
    bits: 8,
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
  const romBackedDirect =
    !linkedFn &&
    !linkedTbl &&
    ((axis.hasEmbeddedData && shiftedAddress > 0) ||
      (axis.embedType === 1 && axis.addressExplicit && !hasLabels));

  let source: AxisDef['source'] = 'external';
  let provenance: AxisProvenance = 'missing';
  let address = 0;
  let stateReason: string | null = null;

  if (linkedFn) {
    source = 'linked_function';
    provenance = 'rom_backed';
    address = shiftedAddress;
  } else if (linkedTbl) {
    source = 'linked_table';
    provenance = 'rom_backed';
    address = shiftedAddress;
  } else if (romBackedDirect) {
    source = 'internal_pure';
    provenance = 'rom_backed';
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
    raw_values: [],
    state_reason: stateReason,
    conversion_error: null,
  };
}

export function checkEncryptedXdfBytes(bytes: Uint8Array): void {
  if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
  }
}

