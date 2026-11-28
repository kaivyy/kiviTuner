import type {
  AxisDef,
  ConstantDef,
  DType,
  Endian,
  FlagDef,
  FunctionDef,
  MapDef,
  MathVarDef,
  ScopedEquation,
} from '../types/kivi.ts';
import { tryEvalEquation } from './equationEval.ts';
import { axisElementByteOffset, dtypeByteSize, readRawValue } from './matrixRom.ts';

export type { ConstantDef, FlagDef };

export const MAX_TABLE_CELLS = 65536;
export const MAX_AXIS_POINTS = 4096;
export const MAX_LINK_DEPTH = 4;

export interface PatchEntryDef {
  name: string;
  address: number;
  patch_data: number[];
  base_data: number[];
}

export interface PatchDef {
  id: string;
  name: string;
  category: string;
  description: string;
  entries: PatchEntryDef[];
}

export interface XdfChecksumDef {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  data_bits: number;
  sum_bits: number;
  little_endian: boolean;
  calculation_method: string;
}

export interface Definitions {
  maps: MapDef[];
  constants: ConstantDef[];
  flags: FlagDef[];
  patches: PatchDef[];
  checksums: XdfChecksumDef[];
  functions: FunctionDef[];
}

export interface XdfWorkspacePayload {
  maps: MapDef[];
  patches: PatchDef[];
  checksums: XdfChecksumDef[];
  functions: FunctionDef[];
}

function parseIntXdf(s: string): number | null {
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

function parseUsizeXdf(s: string): number | null {
  const v = parseIntXdf(s);
  return v === null ? null : Math.max(0, Math.trunc(v));
}

function parseFloatOpt(s: string): number | null {
  const trimmed = s.trim();
  if (!trimmed) return null;
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

function normalizeUniqueId(s: string): string {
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

function decodeXmlEntities(str: string): string {
  return str
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&')
    .replace(/&#(\d+);/g, (_, d) => String.fromCharCode(Number.parseInt(d, 10)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCharCode(Number.parseInt(h, 16)));
}

function parseAttributes(attrText: string): Record<string, string> {
  const attrs: Record<string, string> = {};
  const re = /([a-zA-Z0-9_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(attrText)) !== null) {
    attrs[m[1].toUpperCase()] = decodeXmlEntities(m[2] ?? m[3] ?? '');
  }
  return attrs;
}

function parseTypeFlags(flags: number, bits: number): {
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

function applyBaseOffset(addr: number, offset: number, subtract: number): number {
  const v = subtract !== 0 ? addr - offset : addr + offset;
  return Math.max(0, Math.trunc(v));
}

function decodeHexBytes(hexStr: string): number[] {
  const clean = hexStr.replace(/[^0-9a-fA-F]/g, '');
  const out: number[] = [];
  for (let i = 0; i + 1 < clean.length; i += 2) {
    out.push(Number.parseInt(clean.slice(i, i + 2), 16));
  }
  return out;
}

function normalizeChecksumBits(raw: number): number {
  if (raw === 1 || raw === 2 || raw === 4) return raw * 8;
  if (raw === 8 || raw === 16 || raw === 32 || raw === 64) return raw;
  return 8;
}

function extractAxisBreakpoints(
  labels: Array<{ idx: number; val: string }>,
  indexcount: number | null
): number[] {
  if (indexcount === null || indexcount < 2 || indexcount > MAX_AXIS_POINTS) return [];
  if (labels.length !== indexcount) return [];
  const ordered: Array<number | null> = new Array(indexcount).fill(null);
  for (const { idx, val } of labels) {
    if (idx < 0 || idx >= indexcount || ordered[idx] !== null) return [];
    const parsed = Number(val.trim());
    if (!Number.isFinite(parsed)) return [];
    ordered[idx] = parsed;
  }
  if (ordered.some((v) => v === null)) return [];
  const values = ordered as number[];
  for (let i = 1; i < values.length; i++) {
    if (values[i] <= values[i - 1]) return [];
  }
  return values;
}

function buildLiteralAxisLabels(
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

function resolveJoinedCategory(catMems: Array<{ level: number; name: string }>, fallback: string): string {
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

interface AxisDraft {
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
}

function createAxisDraft(id: string): AxisDraft {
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
  };
}

function finalizeAxis(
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

  let source: AxisDef['source'] = 'external';
  if (axis.embedType === 1) source = 'internal_pure';
  else if (axis.embedType === 2) source = 'linked_function';
  else if (axis.embedType === 3) source = 'linked_table';
  else if (axis.labels.length === 0 && axis.addressExplicit) source = 'internal_pure';

  const address =
    axis.hasEmbeddedData && axis.addressExplicit
      ? applyBaseOffset(axis.address, baseOffset, baseSubtract)
      : axis.address;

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
    values: extractAxisBreakpoints(axis.labels, axis.indexcount),
    source,
    link_obj_id: axis.linkObjId || null,
    major_stride_bits: axis.majorStrideBits === axis.bits ? 0 : axis.majorStrideBits,
    minor_stride_bits: axis.minorStrideBits === axis.bits ? 0 : axis.minorStrideBits,
    labels: buildLiteralAxisLabels(axis.labels, length),
    output_type: axis.outputType,
    min_val: axis.minVal,
    max_val: axis.maxVal,
    use_low_range: false,
    use_high_range: false,
    da_link_id: axis.daLinkId || null,
  };
}

export function checkEncryptedXdfBytes(bytes: Uint8Array): void {
  if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
  }
}

export function parseXdfBytesFull(bytes: Uint8Array): Definitions {
  checkEncryptedXdfBytes(bytes);
  const text = new TextDecoder('utf-8', { fatal: false }).decode(bytes);
  return parseXdfFull(text);
}

export function parseXdfFull(xmlContent: string): Definitions {
  const clean = xmlContent.replace(/^\uFEFF/, '');
  const firstCode = clean.trimStart().charCodeAt(0);
  if (clean.charCodeAt(0) === 0x05 || firstCode === 0x05) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
  }

  const headerCategories = new Map<number, string>();
  const defs: Definitions = {
    maps: [],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
    functions: [],
  };

  let baseOffset = 0;
  let baseSubtract = 0;

  type TableDraft = {
    uniqueId: string;
    flags: number;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    description: string;
    equation: string;
    axes: Record<string, AxisDraft>;
    cellEquations: ScopedEquation[];
    mathVars: MathVarDef[];
    daLinkId: string;
  };
  type FuncDraft = {
    uniqueId: string;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    axes: Record<string, AxisDraft>;
  };
  type ConstDraft = {
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    address: number;
    bits: number;
    flags: number;
    equation: string;
    unit: string;
    decimals: number;
  };
  type FlagDraft = {
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    address: number;
    bits: number;
    flags: number;
    mask: number;
  };
  type PatchDraft = {
    id: string;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    description: string;
    entries: PatchEntryDef[];
  };
  type ChecksumDraft = {
    id: string;
    title: string;
    startAddress: number;
    endAddress: number;
    storeAddress: number;
    dataBits: number;
    sumBits: number;
    littleEndian: boolean;
    calculationMethod: string;
    inRegion: boolean;
  };

  let currentTable: TableDraft | null = null;
  let currentFunc: FuncDraft | null = null;
  let currentAxis: AxisDraft | null = null;
  let currentConst: ConstDraft | null = null;
  let currentFlag: FlagDraft | null = null;
  let currentPatch: PatchDraft | null = null;
  let currentChecksum: ChecksumDraft | null = null;
  let currentLabel: { idx: number; val: string } | null = null;
  let inTableMath = false;
  let textTarget: string | null = null;

  const pushCategoryMem = (isMem: boolean, attrs: Record<string, string>) => {
    const level = isMem ? (parseUsizeXdf(attrs.INDEX ?? '0') ?? 0) : 0;
    const rawCat = isMem
      ? parseUsizeXdf(attrs.CATEGORY ?? attrs.INDEX ?? '')
      : parseUsizeXdf(attrs.INDEX ?? attrs.CATEGORY ?? '');
    if (rawCat === null) return;
    const lookupIdx = isMem
      ? !headerCategories.has(0) && headerCategories.has(rawCat)
        ? rawCat
        : rawCat > 0
          ? rawCat - 1
          : 0
      : rawCat;
    const catName = headerCategories.get(lookupIdx);
    if (!catName) return;
    if (currentTable) currentTable.catMems.push({ level, name: catName });
    else if (currentFunc) currentFunc.catMems.push({ level, name: catName });
    else if (currentConst) currentConst.catMems.push({ level, name: catName });
    else if (currentFlag) currentFlag.catMems.push({ level, name: catName });
    else if (currentPatch) currentPatch.catMems.push({ level, name: catName });
  };

  const handleEmbedded = (attrs: Record<string, string>) => {
    const addressExplicit = attrs.MMEDADDRESS !== undefined;
    const address = parseUsizeXdf(attrs.MMEDADDRESS ?? '0') ?? 0;
    const rowsExplicit = attrs.MMEDROWCOUNT !== undefined;
    const colsExplicit = attrs.MMEDCOLCOUNT !== undefined;
    const rows = parseUsizeXdf(attrs.MMEDROWCOUNT ?? '1') ?? 1;
    const cols = parseUsizeXdf(attrs.MMEDCOLCOUNT ?? '1') ?? 1;
    const bits = parseUsizeXdf(attrs.MMEDELEMENTSIZEBITS ?? '8') ?? 8;
    const flags = parseUsizeXdf(attrs.MMEDTYPEFLAGS ?? '0') ?? 0;
    const majorStrideBits = parseIntXdf(attrs.MMEDMAJORSTRIDEBITS ?? '0') ?? 0;
    const minorStrideBits = parseIntXdf(attrs.MMEDMINORSTRIDEBITS ?? '0') ?? 0;

    if (currentAxis) {
      currentAxis.address = address;
      currentAxis.addressExplicit = addressExplicit;
      currentAxis.rows = rows;
      currentAxis.cols = cols;
      currentAxis.rowsExplicit = rowsExplicit;
      currentAxis.colsExplicit = colsExplicit;
      currentAxis.bits = bits;
      currentAxis.flags = flags;
      currentAxis.majorStrideBits = majorStrideBits;
      currentAxis.minorStrideBits = minorStrideBits;
      currentAxis.hasEmbeddedData = true;
    } else if (currentConst) {
      currentConst.address = address;
      currentConst.bits = bits;
      currentConst.flags = flags;
    } else if (currentFlag) {
      currentFlag.address = address;
      currentFlag.bits = bits;
      currentFlag.flags = flags;
      if (attrs.MASK !== undefined) {
        currentFlag.mask = parseUsizeXdf(attrs.MASK) ?? 1;
      }
    }
  };

  const handleMath = (attrs: Record<string, string>) => {
    const equation = (attrs.EQUATION ?? '').trim();
    if (!equation) return;
    const rowOpt = attrs.ROW !== undefined ? parseUsizeXdf(attrs.ROW) : null;
    const colOpt = attrs.COL !== undefined ? parseUsizeXdf(attrs.COL) : null;
    if ((rowOpt !== null || colOpt !== null) && currentTable) {
      currentTable.cellEquations.push({
        row: rowOpt !== null ? Math.max(0, rowOpt - 1) : null,
        col: colOpt !== null ? Math.max(0, colOpt - 1) : null,
        equation,
      });
      return;
    }
    if (currentAxis) currentAxis.equation = equation;
    else if (currentConst) currentConst.equation = equation;
    else if (currentTable) currentTable.equation = equation;
  };

  const handleVar = (attrs: Record<string, string>) => {
    if (!inTableMath || !currentTable) return;
    const id = (attrs.ID ?? '').trim().toUpperCase();
    if (!id || id === 'X') return;
    const kind = (attrs.TYPE ?? 'this').trim().toLowerCase();
    const rawAddr = attrs.ADDRESS ?? attrs.MMEDADDRESS;
    const address =
      rawAddr !== undefined
        ? applyBaseOffset(parseUsizeXdf(rawAddr) ?? 0, baseOffset, baseSubtract)
        : null;
    const sizeBits = Math.max(8, Math.min(32, parseUsizeXdf(attrs.SIZEINBITS ?? attrs.MMEDELEMENTSIZEBITS ?? '8') ?? 8));
    const flags = parseUsizeXdf(attrs.FLAGS ?? attrs.MMEDTYPEFLAGS ?? '0') ?? 0;
    const linkNorm = normalizeUniqueId(attrs.LINKOBJID ?? attrs.LINKID ?? '');
    if (!currentTable.mathVars.some((v) => v.id === id)) {
      currentTable.mathVars.push({
        id,
        kind,
        address,
        size_bits: sizeBits,
        flags,
        link_id: linkNorm || null,
      });
    }
  };

  const handleText = (rawText: string) => {
    const text = decodeXmlEntities(rawText).trim();
    if (currentLabel) {
      if (!currentLabel.val && text) currentLabel.val = text;
      return;
    }
    if (!textTarget || !text) return;
    switch (textTarget) {
      case 'BASEOFFSET': {
        const v = parseIntXdf(text);
        if (v !== null) baseOffset = v;
        break;
      }
      case 'TITLE':
        if (currentTable) currentTable.title += text;
        else if (currentFunc) currentFunc.title += text;
        else if (currentConst) currentConst.title += text;
        else if (currentFlag) currentFlag.title += text;
        else if (currentPatch) currentPatch.title += text;
        else if (currentChecksum) currentChecksum.title += text;
        break;
      case 'CATEGORY':
        if (currentTable) currentTable.category = text;
        else if (currentFunc) currentFunc.category = text;
        else if (currentConst) currentConst.category = text;
        else if (currentFlag) currentFlag.category = text;
        else if (currentPatch) currentPatch.category = text;
        break;
      case 'DESCRIPTION':
        if (currentPatch) currentPatch.description += text;
        else if (currentTable) currentTable.description += text;
        break;
      case 'UNITS':
        if (currentAxis) currentAxis.unit += text;
        else if (currentConst) currentConst.unit += text;
        break;
      case 'DECIMALPL': {
        const d = Math.min(10, parseUsizeXdf(text) ?? 2);
        if (currentAxis) currentAxis.decimals = d;
        else if (currentConst) currentConst.decimals = d;
        break;
      }
      case 'INDEXCOUNT':
        if (currentAxis) {
          const cnt = Math.min(MAX_AXIS_POINTS, parseUsizeXdf(text) ?? 1);
          currentAxis.indexcount = cnt;
          if (currentAxis.cols <= 1 && currentAxis.rows <= 1) currentAxis.cols = cnt;
        }
        break;
      case 'OUTPUTTYPE':
        if (currentAxis) currentAxis.outputType = Math.min(255, parseUsizeXdf(text) ?? 1);
        break;
      case 'MIN':
        if (currentAxis) currentAxis.minVal = parseFloatOpt(text);
        break;
      case 'MAX':
        if (currentAxis) currentAxis.maxVal = parseFloatOpt(text);
        break;
      case 'MASK':
        if (currentFlag) currentFlag.mask = parseUsizeXdf(text) ?? 1;
        break;
      case 'DATASTART':
        if (currentChecksum) currentChecksum.startAddress = parseUsizeXdf(text) ?? 0;
        break;
      case 'DATAEND':
        if (currentChecksum) currentChecksum.endAddress = parseUsizeXdf(text) ?? 0;
        break;
      case 'STOREADDRESS':
        if (currentChecksum) currentChecksum.storeAddress = parseUsizeXdf(text) ?? 0;
        break;
      case 'DATASIZE':
        if (currentChecksum) currentChecksum.dataBits = normalizeChecksumBits(parseUsizeXdf(text) ?? 8);
        break;
      case 'SUMSIZE':
        if (currentChecksum) currentChecksum.sumBits = normalizeChecksumBits(parseUsizeXdf(text) ?? 16);
        break;
      case 'CHECKSUMFLAGS':
        if (currentChecksum && ((parseIntXdf(text) ?? 0) & 0x02) !== 0) {
          currentChecksum.littleEndian = true;
        }
        break;
      case 'CALCMETHOD':
        if (currentChecksum) currentChecksum.calculationMethod = text;
        break;
    }
  };

  let i = 0;
  const n = clean.length;
  while (i < n) {
    const lt = clean.indexOf('<', i);
    if (lt < 0) {
      if (i < n) handleText(clean.slice(i));
      break;
    }
    if (lt > i) {
      handleText(clean.slice(i, lt));
    }
    if (clean.startsWith('<!--', lt)) {
      const end = clean.indexOf('-->', lt + 4);
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (clean.startsWith('<![CDATA[', lt)) {
      const end = clean.indexOf(']]>', lt + 9);
      const body = end < 0 ? clean.slice(lt + 9) : clean.slice(lt + 9, end);
      handleText(body);
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (clean.startsWith('<?', lt) || clean.startsWith('<!', lt)) {
      const gt = clean.indexOf('>', lt + 2);
      i = gt < 0 ? n : gt + 1;
      continue;
    }

    const gt = clean.indexOf('>', lt + 1);
    if (gt < 0) break;
    const rawTag = clean.slice(lt + 1, gt).trim();
    i = gt + 1;
    if (!rawTag) continue;

    const isEnd = rawTag.startsWith('/');
    const selfClosing = !isEnd && rawTag.endsWith('/');
    const body = (isEnd ? rawTag.slice(1) : selfClosing ? rawTag.slice(0, -1) : rawTag).trim();
    const spaceIdx = body.search(/\s/);
    const tag = (spaceIdx < 0 ? body : body.slice(0, spaceIdx)).toUpperCase();
    const attrs = spaceIdx < 0 || isEnd ? {} : parseAttributes(body.slice(spaceIdx + 1));

    const processStart = () => {
      switch (tag) {
        case 'BASEOFFSET': {
          if (attrs.OFFSET !== undefined) baseOffset = parseIntXdf(attrs.OFFSET) ?? 0;
          else if (!selfClosing) textTarget = 'BASEOFFSET';
          if (attrs.SUBTRACT !== undefined) baseSubtract = parseIntXdf(attrs.SUBTRACT) ?? 0;
          break;
        }
        case 'CATEGORY': {
          const idxOpt = attrs.INDEX !== undefined ? parseUsizeXdf(attrs.INDEX) : null;
          if (idxOpt !== null && attrs.NAME !== undefined) {
            headerCategories.set(idxOpt, attrs.NAME);
          } else if (!selfClosing) {
            textTarget = 'CATEGORY';
          }
          break;
        }
        case 'CATEGORYINDEX':
        case 'CATEGORYMEM':
          pushCategoryMem(tag === 'CATEGORYMEM', attrs);
          break;
        case 'XDFTABLE':
          currentTable = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            title: '',
            category: '',
            catMems: [],
            description: '',
            equation: 'X',
            axes: {},
            cellEquations: [],
            mathVars: [],
            daLinkId: '',
          };
          break;
        case 'XDFFUNCTION':
          currentFunc = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            title: '',
            category: '',
            catMems: [],
            axes: {},
          };
          break;
        case 'XDFAXIS':
          currentAxis = createAxisDraft((attrs.ID ?? '').trim().toLowerCase());
          break;
        case 'EMBEDINFO':
          if (currentAxis) {
            if (attrs.TYPE !== undefined) currentAxis.embedType = parseUsizeXdf(attrs.TYPE);
            if (attrs.LINKOBJID !== undefined) currentAxis.linkObjId = normalizeUniqueId(attrs.LINKOBJID);
          }
          break;
        case 'DALINK': {
          const rawDa =
            attrs.OBJID ?? attrs.LINKOBJID ?? attrs.ID ?? '';
          const normDa = rawDa.trim()
            ? normalizeUniqueId(rawDa.trim())
            : (attrs.INDEX ?? '').trim();
          if (normDa) {
            if (currentAxis) currentAxis.daLinkId = normDa;
            else if (currentTable) currentTable.daLinkId = normDa;
          }
          break;
        }
        case 'EMBEDDEDDATA':
          handleEmbedded(attrs);
          break;
        case 'LABEL':
          if (currentAxis) {
            const lbl = {
              idx: parseUsizeXdf(attrs.INDEX ?? '0') ?? 0,
              val: attrs.VALUE ?? '',
            };
            if (selfClosing) currentAxis.labels.push(lbl);
            else currentLabel = lbl;
          }
          break;
        case 'MATH':
          if (!selfClosing && (currentTable || currentAxis)) inTableMath = true;
          handleMath(attrs);
          break;
        case 'VAR':
          handleVar(attrs);
          break;
        case 'XDFCONSTANT':
          currentConst = {
            title: '',
            category: '',
            catMems: [],
            address: 0,
            bits: 8,
            flags: 0,
            equation: 'X',
            unit: '',
            decimals: 2,
          };
          break;
        case 'XDFFLAG':
          currentFlag = {
            title: '',
            category: '',
            catMems: [],
            address: 0,
            bits: 8,
            flags: 0,
            mask: 1,
          };
          break;
        case 'XDFPATCH':
          currentPatch = {
            id: attrs.UNIQUEID ?? '',
            title: '',
            category: '',
            catMems: [],
            description: '',
            entries: [],
          };
          break;
        case 'XDFPATCHENTRY':
          if (currentPatch) {
            const addr = parseUsizeXdf(attrs.ADDRESS ?? attrs.MMEDADDRESS ?? '0') ?? 0;
            const patchData = decodeHexBytes(attrs.PATCHDATA ?? '');
            const baseData = decodeHexBytes(attrs.BASEDATA ?? '');
            if (attrs.ADDRESS !== undefined || attrs.MMEDADDRESS !== undefined || patchData.length > 0) {
              currentPatch.entries.push({
                name: (attrs.NAME ?? '').trim() || `Entry ${currentPatch.entries.length + 1}`,
                address: addr,
                patch_data: patchData,
                base_data: baseData,
              });
            }
          }
          break;
        case 'XDFCHECKSUM':
          currentChecksum = {
            id: attrs.UNIQUEID ?? '',
            title: '',
            startAddress: 0,
            endAddress: 0,
            storeAddress: 0,
            dataBits: 8,
            sumBits: 16,
            littleEndian: false,
            calculationMethod: '',
            inRegion: false,
          };
          break;
        case 'REGION':
          if (currentChecksum) {
            currentChecksum.inRegion = !selfClosing;
            if (attrs.DATASTART ?? attrs.STARTADDRESS) {
              currentChecksum.startAddress = parseUsizeXdf(attrs.DATASTART ?? attrs.STARTADDRESS ?? '0') ?? 0;
            }
            if (attrs.DATAEND ?? attrs.ENDADDRESS) {
              currentChecksum.endAddress = parseUsizeXdf(attrs.DATAEND ?? attrs.ENDADDRESS ?? '0') ?? 0;
            }
            if (attrs.STOREADDRESS) {
              currentChecksum.storeAddress = parseUsizeXdf(attrs.STOREADDRESS) ?? 0;
            }
            if (attrs.DATASIZE) {
              currentChecksum.dataBits = normalizeChecksumBits(parseUsizeXdf(attrs.DATASIZE) ?? 8);
            }
            if (attrs.SUMSIZE) {
              currentChecksum.sumBits = normalizeChecksumBits(parseUsizeXdf(attrs.SUMSIZE) ?? 16);
            }
            if (attrs.CALCULATIONMETHOD) currentChecksum.calculationMethod = attrs.CALCULATIONMETHOD.trim();
            const fAttr = attrs.MMEDTYPEFLAGS ?? attrs.FLAGS;
            if (fAttr !== undefined && ((parseUsizeXdf(fAttr) ?? 0) & 0x02) !== 0) {
              currentChecksum.littleEndian = true;
            }
          }
          break;
        case 'TITLE': if (!selfClosing) textTarget = 'TITLE'; break;
        case 'DESCRIPTION': if (!selfClosing) textTarget = 'DESCRIPTION'; break;
        case 'UNITS': if (!selfClosing) textTarget = 'UNITS'; break;
        case 'DECIMALPL': if (!selfClosing) textTarget = 'DECIMALPL'; break;
        case 'INDEXCOUNT': if (!selfClosing) textTarget = 'INDEXCOUNT'; break;
        case 'OUTPUTTYPE': if (!selfClosing) textTarget = 'OUTPUTTYPE'; break;
        case 'MIN':
        case 'RANGELOW': if (!selfClosing) textTarget = 'MIN'; break;
        case 'MAX':
        case 'RANGEHIGH': if (!selfClosing) textTarget = 'MAX'; break;
        case 'MASK': if (!selfClosing) textTarget = 'MASK'; break;
        case 'DATASTART':
        case 'STARTADDRESS': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'DATASTART'; break;
        case 'DATAEND':
        case 'ENDADDRESS': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'DATAEND'; break;
        case 'STOREADDRESS': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'STOREADDRESS'; break;
        case 'DATASIZE': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'DATASIZE'; break;
        case 'SUMSIZE': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'SUMSIZE'; break;
        case 'FLAGS':
        case 'MMEDTYPEFLAGS': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'CHECKSUMFLAGS'; break;
        case 'CALCULATIONMETHOD': if (!selfClosing && currentChecksum?.inRegion) textTarget = 'CALCMETHOD'; break;
      }
    };

    const processEnd = () => {
      if (
        tag === 'BASEOFFSET' || tag === 'TITLE' || tag === 'CATEGORY' || tag === 'DESCRIPTION' ||
        tag === 'UNITS' || tag === 'DECIMALPL' || tag === 'INDEXCOUNT' || tag === 'OUTPUTTYPE' ||
        tag === 'MIN' || tag === 'RANGELOW' || tag === 'MAX' || tag === 'RANGEHIGH' ||
        tag === 'MASK' || tag === 'DATASTART' || tag === 'STARTADDRESS' || tag === 'DATAEND' ||
        tag === 'ENDADDRESS' || tag === 'STOREADDRESS' || tag === 'DATASIZE' ||
        tag === 'SUMSIZE' || tag === 'FLAGS' || tag === 'MMEDTYPEFLAGS' || tag === 'CALCULATIONMETHOD'
      ) {
        textTarget = null;
      } else if (tag === 'LABEL') {
        if (currentLabel && currentAxis) currentAxis.labels.push(currentLabel);
        currentLabel = null;
      } else if (tag === 'MATH') {
        inTableMath = false;
      } else if (tag === 'XDFAXIS') {
        if (currentAxis) {
          if (currentTable) currentTable.axes[currentAxis.id] = currentAxis;
          else if (currentFunc) currentFunc.axes[currentAxis.id] = currentAxis;
        }
        currentAxis = null;
      } else if (tag === 'XDFFUNCTION' && currentFunc) {
        const id = currentFunc.uniqueId || `func_${defs.functions.length + 1}`;
        const xDraft = currentFunc.axes.x;
        const yDraft = currentFunc.axes.y;
        defs.functions.push({
          id,
          unique_id: id,
          name: currentFunc.title.trim() || `Function_${id}`,
          category: resolveJoinedCategory(currentFunc.catMems, currentFunc.category),
          x_axis: xDraft
            ? finalizeAxis(xDraft, Math.max(1, xDraft.cols, xDraft.rows), baseOffset, baseSubtract)
            : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 } },
          y_axis: yDraft
            ? finalizeAxis(yDraft, Math.max(1, yDraft.rows, yDraft.cols), baseOffset, baseSubtract)
            : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 } },
        });
        currentFunc = null;
      } else if (tag === 'XDFTABLE' && currentTable) {
        const z = currentTable.axes.z;
        if (z && (z.hasEmbeddedData || z.address !== 0)) {
          const { dtype, endian, columnMajor } = parseTypeFlags(z.flags, z.bits);
          const xRaw = currentTable.axes.x;
          const yRaw = currentTable.axes.y;
          const yLen = yRaw
            ? (yRaw.indexcount ??
              (yRaw.rows > 1 ? yRaw.rows : yRaw.cols > 1 ? yRaw.cols : yRaw.labels.length > 0 ? yRaw.labels.length : null))
            : null;
          const xLen = xRaw
            ? (xRaw.indexcount ??
              (xRaw.cols > 1 ? xRaw.cols : xRaw.rows > 1 ? xRaw.rows : xRaw.labels.length > 0 ? xRaw.labels.length : null))
            : null;
          let rows = Math.max(1, z.rowsExplicit ? z.rows : (z.indexcount ?? yLen ?? z.rows));
          let cols = Math.max(1, z.colsExplicit ? z.cols : (z.indexcount ?? xLen ?? z.cols));
          if (rows * cols > MAX_TABLE_CELLS) {
            rows = Math.min(rows, MAX_TABLE_CELLS);
            cols = Math.max(1, Math.floor(MAX_TABLE_CELLS / rows));
          }
          const addr = applyBaseOffset(z.address, baseOffset, baseSubtract);
          const shouldEmit = (ax?: AxisDraft) =>
            Boolean(ax && (ax.hasEmbeddedData || ax.labels.length > 0 || ax.linkObjId || ax.daLinkId || (ax.embedType !== null && [1, 2, 3].includes(ax.embedType))));
          const useLowRange = (currentTable.flags & 0x10) !== 0;
          const useHighRange = (currentTable.flags & 0x20) !== 0;

          const baseId = `map_${addr.toString(16)}`;
          const uniqueId = currentTable.uniqueId || null;
          const collided = defs.maps.some((m) => m.id === baseId);
          const id = collided ? `${baseId}_${uniqueId ?? defs.maps.length + 1}` : baseId;

          defs.maps.push({
            id,
            name: currentTable.title.trim() || `Table_0x${z.address.toString(16).toUpperCase()}`,
            category: resolveJoinedCategory(currentTable.catMems, currentTable.category),
            address: addr,
            rows,
            cols,
            dtype,
            endian,
            column_major: columnMajor,
            major_stride_bits: z.majorStrideBits === z.bits ? 0 : z.majorStrideBits,
            minor_stride_bits: z.minorStrideBits === z.bits ? 0 : z.minorStrideBits,
            scaling: {
              equation: z.equation || currentTable.equation,
              unit: z.unit,
              decimals: z.decimals,
            },
            x_axis: shouldEmit(xRaw) && xRaw ? finalizeAxis(xRaw, cols, baseOffset, baseSubtract) : null,
            y_axis: shouldEmit(yRaw) && yRaw ? finalizeAxis(yRaw, rows, baseOffset, baseSubtract) : null,
            description: currentTable.description.trim(),
            unique_id: currentTable.uniqueId || null,
            kind: 'table',
            bit_mask: null,
            output_type: z.outputType,
            min_val: z.minVal,
            max_val: z.maxVal,
            use_low_range: useLowRange,
            use_high_range: useHighRange,
            cell_equations: currentTable.cellEquations,
            math_vars: currentTable.mathVars,
            da_link_id: currentTable.daLinkId || null,
            origin: 'definition',
          });
        }
        currentTable = null;
      } else if (tag === 'XDFCONSTANT' && currentConst) {
        const { dtype, endian } = parseTypeFlags(currentConst.flags, currentConst.bits);
        const addr = applyBaseOffset(currentConst.address, baseOffset, baseSubtract);
        defs.constants.push({
          id: `const_${addr.toString(16)}`,
          name: currentConst.title.trim() || `Constant_0x${currentConst.address.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(currentConst.catMems, currentConst.category),
          address: addr,
          dtype,
          endian,
          scaling: {
            equation: currentConst.equation,
            unit: currentConst.unit,
            decimals: currentConst.decimals,
          },
        });
        currentConst = null;
      } else if (tag === 'XDFFLAG' && currentFlag) {
        const { dtype, endian } = parseTypeFlags(currentFlag.flags, currentFlag.bits);
        const addr = applyBaseOffset(currentFlag.address, baseOffset, baseSubtract);
        defs.flags.push({
          id: `flag_${addr.toString(16)}_${currentFlag.mask.toString(16)}`,
          name: currentFlag.title.trim() || `Flag_0x${currentFlag.address.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(currentFlag.catMems, currentFlag.category),
          address: addr,
          dtype,
          mask: currentFlag.mask,
          endian,
        });
        currentFlag = null;
      } else if (tag === 'REGION' && currentChecksum) {
        currentChecksum.inRegion = false;
      } else if (tag === 'XDFPATCH' && currentPatch) {
        const id = currentPatch.id.trim() || `patch_${defs.patches.length + 1}`;
        defs.patches.push({
          id,
          name: currentPatch.title.trim() || `Patch_${id}`,
          category: resolveJoinedCategory(currentPatch.catMems, currentPatch.category),
          description: currentPatch.description.trim(),
          entries: currentPatch.entries.map((e) => ({
            ...e,
            address: applyBaseOffset(e.address, baseOffset, baseSubtract),
          })),
        });
        currentPatch = null;
      } else if (tag === 'XDFCHECKSUM' && currentChecksum) {
        const id = currentChecksum.id.trim() || `checksum_${defs.checksums.length + 1}`;
        defs.checksums.push({
          id,
          name: currentChecksum.title.trim() || `Checksum_${id}`,
          start_address: applyBaseOffset(currentChecksum.startAddress, baseOffset, baseSubtract),
          end_address: applyBaseOffset(currentChecksum.endAddress, baseOffset, baseSubtract),
          store_address: applyBaseOffset(currentChecksum.storeAddress, baseOffset, baseSubtract),
          data_bits: currentChecksum.dataBits || 8,
          sum_bits: currentChecksum.sumBits || 16,
          little_endian: currentChecksum.littleEndian,
          calculation_method: currentChecksum.calculationMethod,
        });
        currentChecksum = null;
      }
    };

    if (!isEnd) processStart();
    if (isEnd || selfClosing) processEnd();
  }

  resolveLinkedAxes(defs);
  return defs;
}

function resolveLinkedAxes(defs: Definitions): void {
  const tableLookup = new Map<string, MapDef>();
  for (const m of defs.maps) {
    if (m.unique_id) tableLookup.set(m.unique_id, m);
  }
  const funcLookup = new Map<string, AxisDef>();
  for (const f of defs.functions) {
    const chosen = f.y_axis.address > 0 || (f.y_axis.labels?.length ?? 0) > 0 ? f.y_axis : f.x_axis;
    funcLookup.set(f.unique_id, chosen);
  }

  for (let pass = 0; pass < MAX_LINK_DEPTH; pass++) {
    let changed = false;
    for (const m of defs.maps) {
      const slots: Array<[AxisDef | null | undefined, number]> = [
        [m.x_axis, m.cols],
        [m.y_axis, m.rows],
      ];
      for (const [axis, fallbackLen] of slots) {
        if (!axis) continue;
        if (axis.source === 'linked_table') {
          const target = axis.link_obj_id ? tableLookup.get(axis.link_obj_id) : undefined;
          if (!target) {
            axis.source = 'external';
            continue;
          }
          const targetLen = Math.min(MAX_AXIS_POINTS, Math.max(target.rows, target.cols));
          const nextLen =
            axis.length > 1
              ? Math.min(MAX_AXIS_POINTS, axis.length)
              : targetLen > 0
                ? targetLen
                : Math.min(MAX_AXIS_POINTS, Math.max(1, fallbackLen));
          if (axis.address !== target.address || axis.length !== nextLen) changed = true;
          axis.address = target.address;
          axis.length = nextLen;
          axis.dtype = target.dtype;
          axis.endian = target.endian;
          axis.major_stride_bits = target.major_stride_bits ?? 0;
          axis.minor_stride_bits = target.minor_stride_bits ?? 0;
          axis.scaling = { ...target.scaling };
        } else if (axis.source === 'linked_function') {
          const fAx = axis.link_obj_id ? funcLookup.get(axis.link_obj_id) : undefined;
          if (!fAx) {
            axis.source = 'external';
            continue;
          }
          const nextLen = Math.min(
            MAX_AXIS_POINTS,
            axis.length > 1 ? axis.length : Math.max(1, fAx.length, fallbackLen)
          );
          if (axis.address !== fAx.address || axis.length !== nextLen) changed = true;
          axis.address = fAx.address;
          axis.length = nextLen;
          axis.dtype = fAx.dtype;
          axis.endian = fAx.endian;
          axis.major_stride_bits = fAx.major_stride_bits ?? 0;
          axis.minor_stride_bits = fAx.minor_stride_bits ?? 0;
          axis.scaling = { ...fAx.scaling };
          if (fAx.labels && fAx.labels.length > 0 && (!axis.labels || axis.labels.length === 0)) {
            axis.labels = [...fAx.labels];
          }
          if (fAx.values && fAx.values.length > 0 && (!axis.values || axis.values.length === 0)) {
            axis.values = [...fAx.values];
          }
        }
      }
    }
    if (!changed) break;
  }
}

function hydrateSingleAxis(axis: AxisDef, rom: Uint8Array): void {
  const romBacked =
    axis.source === 'internal_pure' ||
    axis.source === 'linked_function' ||
    axis.source === 'linked_table' ||
    (axis.source === 'external' && axis.address > 0);
  if (!romBacked) {
    return;
  }
  if (!axis.length || axis.length <= 0 || axis.length > MAX_AXIS_POINTS) return;
  const elemBytes = dtypeByteSize(axis.dtype);
  const scaledVals: number[] = [];

  for (let i = 0; i < axis.length; i++) {
    const off = axisElementByteOffset(axis, i);
    if (off < 0 || off + elemBytes > rom.length) return;
    const raw = readRawValue(rom, off, axis.dtype, axis.endian);
    const eq = axis.scaling.equation.trim();
    const scaled = !eq || eq === 'X' || eq === 'x' ? raw : tryEvalEquation(eq, raw);
    if (scaled === null || !Number.isFinite(scaled)) return;
    scaledVals.push(scaled);
  }

  const dec = Math.max(0, Math.min(6, axis.scaling.decimals ?? 0));
  axis.labels = scaledVals.map((v) => {
    const factor = Math.pow(10, dec);
    const r = Math.round(v * factor) / factor;
    return (Math.abs(r) < 1e-12 ? 0 : r).toFixed(dec);
  });

  const strictlyInc =
    scaledVals.length >= 2 && scaledVals.every((v, idx) => idx === 0 || v > scaledVals[idx - 1]);
  const strictlyDec =
    scaledVals.length >= 2 && scaledVals.every((v, idx) => idx === 0 || v < scaledVals[idx - 1]);
  if (strictlyInc || strictlyDec) {
    axis.values = scaledVals;
  } else {
    axis.values = [];
  }
}

export function hydrateMapsAxesFromRom(maps: MapDef[], rom: Uint8Array): MapDef[] {
  return maps.map((m) => {
    const clone: MapDef = {
      ...m,
      x_axis: m.x_axis ? { ...m.x_axis, scaling: { ...m.x_axis.scaling } } : m.x_axis,
      y_axis: m.y_axis ? { ...m.y_axis, scaling: { ...m.y_axis.scaling } } : m.y_axis,
    };
    if (clone.x_axis) hydrateSingleAxis(clone.x_axis, rom);
    if (clone.y_axis) hydrateSingleAxis(clone.y_axis, rom);
    return clone;
  });
}

export function definitionsToWorkspaceMaps(defs: Definitions): MapDef[] {
  const tables: MapDef[] = defs.maps.map((m) => ({
    ...m,
    kind: 'table',
    origin: m.origin ?? 'definition',
  }));
  const constants: MapDef[] = defs.constants.map((c) => ({
    id: c.id,
    name: c.name,
    category: c.category,
    origin: 'definition',
    address: c.address,
    rows: 1,
    cols: 1,
    dtype: c.dtype,
    endian: c.endian,
    column_major: false,
    major_stride_bits: 0,
    minor_stride_bits: 0,
    scaling: c.scaling,
    x_axis: null,
    y_axis: null,
    kind: 'constant',
  }));
  const flags: MapDef[] = defs.flags.map((f) => ({
    id: f.id,
    name: f.name,
    category: f.category,
    origin: 'definition',
    address: f.address,
    rows: 1,
    cols: 1,
    dtype: f.dtype,
    endian: f.endian ?? 'little',
    column_major: false,
    major_stride_bits: 0,
    minor_stride_bits: 0,
    scaling: { equation: 'X', unit: '', decimals: 0 },
    x_axis: null,
    y_axis: null,
    kind: 'flag',
    bit_mask: f.mask,
  }));
  return [...tables, ...constants, ...flags];
}
