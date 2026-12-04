import type { AxisDef, AxisSource, Definitions, MapDef } from '../../types/kivi.ts';
import {
  applyBaseOffset,
  applyBaseOffsetCheckedTs,
  MAX_AXIS_POINTS,
  MAX_TABLE_CELLS,
  normalizeChecksumBits,
  normalizeChecksumExactBits,
  normalizeUniqueId,
  parseIntXdf,
  parseTypeFlags,
  parseUsizeXdf,
  resolveJoinedCategory,
} from './xdfHelpers.ts';
import { resolveLinkedAxes } from './xdfHydrate.ts';

type SectionKind = 'header' | 'table' | 'constant' | 'flag' | 'checksum';

interface LegacyAxisSpec {
  addressRaw: number;
  length: number;
  bits: number;
  tableFlags: number;
  addrStep: number;
  equation: string;
  unit: string;
  decimals: number;
  outputType: number;
  minVal: number | null;
  maxVal: number | null;
  labelsRaw: string;
  linkId: string;
}

interface LegacyTableState {
  uniqueId: string;
  catIds: [number | null, number | null, number | null];
  title: string;
  description: string;
  address: number;
  hasAddress: boolean;
  bits: number;
  flags: number;
  baseFlags: number;
  visLevel: number;
  equation: string;
  outputType: number;
  decimals: number;
  minVal: number | null;
  maxVal: number | null;
  rows: number;
  cols: number;
  popByCol: boolean;
  xUnits: string;
  yUnits: string;
  zUnits: string;
  xLabels: string;
  yLabels: string;
  xEq: string;
  yEq: string;
  xOutType: number;
  yOutType: number;
  xDecimals: number;
  yDecimals: number;
  xAddress: number;
  xDataBits: number;
  xAddrStep: number;
  xMin: number | null;
  xMax: number | null;
  xLinkId: string;
  yAddress: number;
  yDataBits: number;
  yAddrStep: number;
  yMin: number | null;
  yMax: number | null;
  yLinkId: string;
}

interface LegacyConstantState {
  uniqueId: string;
  baseFlags: number;
  visLevel: number;
  title: string;
  description: string;
  unit: string;
  bits: number;
  address: number;
  flags: number;
  equation: string;
  outputType: number;
  decimals: number;
  minVal: number | null;
  maxVal: number | null;
  catIds: [number | null, number | null, number | null];
}

interface LegacyFlagState {
  uniqueId: string;
  baseFlags: number;
  visLevel: number;
  title: string;
  bits: number;
  address: number;
  flags: number;
  mask: number;
  setMask: number | null;
  bitNum: number | null;
  catIds: [number | null, number | null, number | null];
}

interface LegacyChecksumState {
  id: string;
  title: string;
  startAddress: number;
  endAddress: number;
  storeAddress: number;
  dataBits: number;
  sumBits: number;
  littleEndian: boolean;
  calculationMethod: string;
}

function createLegacyTableState(): LegacyTableState {
  return {
    uniqueId: '',
    catIds: [null, null, null],
    title: '',
    description: '',
    address: 0,
    hasAddress: false,
    bits: 8,
    flags: 0,
    baseFlags: 0,
    visLevel: 0,
    equation: '',
    outputType: 1,
    decimals: 2,
    minVal: null,
    maxVal: null,
    rows: 1,
    cols: 1,
    popByCol: false,
    xUnits: '',
    yUnits: '',
    zUnits: '',
    xLabels: '',
    yLabels: '',
    xEq: '',
    yEq: '',
    xOutType: 1,
    yOutType: 1,
    xDecimals: 2,
    yDecimals: 2,
    xAddress: 0,
    xDataBits: 0,
    xAddrStep: 0,
    xMin: null,
    xMax: null,
    xLinkId: '',
    yAddress: 0,
    yDataBits: 0,
    yAddrStep: 0,
    yMin: null,
    yMax: null,
    yLinkId: '',
  };
}

function hasClosingQuote(s: string): boolean {
  return s.length >= 2 && s.startsWith('"') && s.endsWith('"');
}

function unquoteVal(raw: string): string {
  const trimmed = raw.trim();
  const inner =
    trimmed.startsWith('"') && trimmed.endsWith('"') && trimmed.length >= 2
      ? trimmed.slice(1, -1)
      : trimmed;
  const decoded = inner.replace(/\\r\\n/g, '\n').replace(/\\n/g, '\n');
  return decoded.toLowerCase() === '(null)' ? '' : decoded;
}

function cleanEquation(raw: string): string {
  const noQuote = unquoteVal(raw);
  const beforeTh = (noQuote.split(',TH|')[0] ?? noQuote).trim();
  if (!beforeTh || beforeTh.toLowerCase() === '(null)') return 'X';
  return beforeTh;
}

function parseFiniteFloat(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, n));
}

function normalizeAxisBits(raw: number): number {
  if (raw === 1 || raw === 8) return 8;
  if (raw === 2 || raw === 16) return 16;
  if (raw === 4 || raw === 32) return 32;
  return 8;
}

function splitKvLine(line: string): [string, string] | null {
  const eqPos = line.indexOf('=');
  if (eqPos < 0) return null;
  const lhs = line.slice(0, eqPos).trim();
  const val = line.slice(eqPos + 1).trim();
  const parts = lhs.split(/\s+/);
  const key = parts[parts.length - 1] ?? '';
  return key ? [key, val] : null;
}

function parseCatSlot(
  key: string,
  rawVal: string,
  catIds: [number | null, number | null, number | null]
): boolean {
  const upper = key.toUpperCase();
  if (upper === 'CAT0ID') {
    const v = parseUsizeXdf(rawVal);
    catIds[0] = v !== null && v < 0xff ? v : null;
    return true;
  }
  if (upper === 'CAT1ID') {
    const v = parseUsizeXdf(rawVal);
    catIds[1] = v !== null && v < 0xff ? v : null;
    return true;
  }
  if (upper === 'CAT2ID') {
    const v = parseUsizeXdf(rawVal);
    catIds[2] = v !== null && v < 0xff ? v : null;
    return true;
  }
  return false;
}

function collectCatMems(
  catIds: [number | null, number | null, number | null],
  categories: Map<number, string>
): Array<{ level: number; name: string }> {
  const mems: Array<{ level: number; name: string }> = [];
  catIds.forEach((catVal, lvl) => {
    if (catVal === null) return;
    const lookupIdx =
      !categories.has(0) && categories.has(catVal)
        ? catVal
        : catVal > 0
          ? catVal - 1
          : 0;
    const name = categories.get(lookupIdx);
    if (name) mems.push({ level: lvl, name });
  });
  return mems;
}

function buildLegacyAxis(
  spec: LegacyAxisSpec,
  baseOffset: number,
  baseSubtract: number
): AxisDef | null {
  const parsedLabels = spec.labelsRaw.split(',').map((s) => {
    const t = s.trim();
    return t.toLowerCase() === '(null)' ? '' : t;
  });
  const hasLabels = parsedLabels.some((s) => s.length > 0);
  const hasAddr = spec.addressRaw > 0;
  const hasLink = spec.linkId.length > 0;
  if (!hasAddr && !hasLabels && !hasLink) return null;

  const { dtype, endian } = parseTypeFlags(spec.tableFlags, Math.max(8, spec.bits));
  let values: number[] = [];
  if (!hasAddr && hasLabels) {
    const nonEmpty = parsedLabels.filter((s) => s.length > 0);
    if (nonEmpty.length > 0) {
      const nums: number[] = [];
      let allFinite = true;
      for (const s of nonEmpty) {
        const v = Number(s);
        if (!Number.isFinite(v)) {
          allFinite = false;
          break;
        }
        nums.push(v);
      }
      if (allFinite) values = nums;
    }
  }

  let source: AxisSource;
  let provenance: AxisDef['provenance'];
  let stateReason: string | null = null;
  if (hasAddr) {
    source = 'internal_pure';
    provenance = 'rom_backed';
  } else if (hasLink) {
    source = 'linked_table';
    provenance = 'rom_backed';
  } else if (hasLabels) {
    source = 'external';
    provenance = 'fixed';
    if (values.length === 0) {
      stateReason = 'fixed non-numeric or partial legacy XDF axis labels';
    }
  } else {
    source = 'external';
    provenance = spec.length > 1 ? 'virtual' : 'missing';
    stateReason = 'legacy XDF axis has no ROM address or fixed labels';
  }

  return {
    address: hasAddr ? applyBaseOffset(spec.addressRaw, baseOffset, baseSubtract) : 0,
    length: clamp(spec.length, 1, MAX_AXIS_POINTS),
    dtype,
    endian,
    scaling: {
      equation: spec.equation || 'X',
      unit: spec.unit,
      decimals: spec.decimals,
    },
    values,
    source,
    link_obj_id: spec.linkId || null,
    major_stride_bits: spec.addrStep * 8,
    minor_stride_bits: 0,
    labels: hasLabels ? parsedLabels : [],
    output_type: spec.outputType,
    min_val: spec.minVal,
    max_val: spec.maxVal,
    provenance,
    provenance_unverified: provenance === 'rom_backed',
    state_reason: stateReason,
  };
}

function finalizeLegacyTable(
  t: LegacyTableState,
  categories: Map<number, string>,
  baseOffset: number,
  baseSubtract: number
): MapDef | null {
  if (!t.hasAddress || (t.address === 0 && t.xAddress === 0 && t.yAddress === 0)) {
    return null;
  }
  const { dtype, endian, columnMajor: colMajorFlag } = parseTypeFlags(t.flags, Math.max(8, t.bits));
  const columnMajor = colMajorFlag || t.popByCol;
  const address = t.address > 0 ? applyBaseOffset(t.address, baseOffset, baseSubtract) : 0;
  let rows = Math.max(1, t.rows);
  let cols = Math.max(1, t.cols);
  if (rows * cols > MAX_TABLE_CELLS) {
    rows = Math.min(rows, MAX_TABLE_CELLS);
    cols = Math.max(1, Math.floor(MAX_TABLE_CELLS / Math.max(1, rows)));
  }
  const catMems = collectCatMems(t.catIds, categories);
  const name = t.title.trim() || `Table_0x${address.toString(16).toUpperCase()}`;

  const xAxis = buildLegacyAxis(
    {
      addressRaw: t.xAddress,
      length: cols,
      bits: Math.max(8, t.xDataBits),
      tableFlags: t.flags,
      addrStep: t.xAddrStep,
      equation: t.xEq,
      unit: t.xUnits,
      decimals: t.xDecimals,
      outputType: t.xOutType,
      minVal: t.xMin,
      maxVal: t.xMax,
      labelsRaw: t.xLabels,
      linkId: t.xLinkId,
    },
    baseOffset,
    baseSubtract
  );
  const yAxis = buildLegacyAxis(
    {
      addressRaw: t.yAddress,
      length: rows,
      bits: Math.max(8, t.yDataBits),
      tableFlags: t.flags,
      addrStep: t.yAddrStep,
      equation: t.yEq,
      unit: t.yUnits,
      decimals: t.yDecimals,
      outputType: t.yOutType,
      minVal: t.yMin,
      maxVal: t.yMax,
      labelsRaw: t.yLabels,
      linkId: t.yLinkId,
    },
    baseOffset,
    baseSubtract
  );

  return {
    id: `map_${address.toString(16)}`,
    name,
    category: resolveJoinedCategory(catMems, ''),
    address,
    rows,
    cols,
    dtype,
    endian,
    column_major: columnMajor,
    scaling: {
      equation: t.equation || 'X',
      unit: t.zUnits,
      decimals: t.decimals,
    },
    x_axis: xAxis,
    y_axis: yAxis,
    description: t.description.trim(),
    unique_id: t.uniqueId || null,
    kind: 'table',
    output_type: t.outputType,
    min_val: t.minVal,
    max_val: t.maxVal,
    use_low_range: (t.flags & 0x10) !== 0,
    use_high_range: (t.flags & 0x20) !== 0,
    origin: 'definition',
    base_flags: t.baseFlags,
    read_only: (t.baseFlags & 0x02) !== 0,
    vis_level: t.visLevel,
  };
}

export function isLegacyXdfV111(trimmed: string): boolean {
  if (trimmed.startsWith('<')) return false;
  return (
    trimmed.startsWith('XDF\n') ||
    trimmed.startsWith('XDF\r\n') ||
    trimmed.includes('%%HEADER%%')
  );
}

export function parseLegacyXdfV111(content: string): Definitions {
  const defs: Definitions = {
    maps: [],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
    functions: [],
    header: {
      title: '',
      description: '',
      author: '',
      base_offset: 0,
      base_subtract: false,
    },
    lookup_tables: [],
    sync_groups: [],
    includes: [],
    include_overrides: [],
    merges: [],
  };

  const categories = new Map<number, string>();
  let baseOffset = 0;
  let baseSubtract = 0;

  let section: SectionKind | null = null;
  let tbl: LegacyTableState | null = null;
  let cst: LegacyConstantState | null = null;
  let flg: LegacyFlagState | null = null;
  let chk: LegacyChecksumState | null = null;

  const rawLines = content.split(/\r?\n/);
  for (let i = 0; i < rawLines.length; i++) {
    const trimmed = rawLines[i].trim();
    if (!trimmed) continue;

    if (trimmed === '%%HEADER%%') {
      section = 'header';
      continue;
    }
    if (trimmed === '%%TABLE%%') {
      section = 'table';
      tbl = createLegacyTableState();
      continue;
    }
    if (trimmed === '%%CONSTANT%%') {
      section = 'constant';
      cst = {
        uniqueId: '',
        baseFlags: 0,
        visLevel: 0,
        title: '',
        description: '',
        unit: '',
        bits: 8,
        address: 0,
        flags: 0,
        equation: 'X',
        outputType: 1,
        decimals: 2,
        minVal: null,
        maxVal: null,
        catIds: [null, null, null],
      };
      continue;
    }
    if (trimmed === '%%FLAG%%') {
      section = 'flag';
      flg = {
        uniqueId: '',
        baseFlags: 0,
        visLevel: 0,
        title: '',
        bits: 8,
        address: 0,
        flags: 0,
        mask: 1,
        setMask: null,
        bitNum: null,
        catIds: [null, null, null],
      };
      continue;
    }
    if (trimmed === '%%CHECKSUM%%') {
      section = 'checksum';
      chk = {
        id: '',
        title: '',
        startAddress: 0,
        endAddress: 0,
        storeAddress: 0,
        dataBits: 8,
        sumBits: 16,
        littleEndian: false,
        calculationMethod: '',
      };
      continue;
    }
    if (trimmed === '%%END%%') {
      const doneSection = section;
      section = null;
      if (doneSection === 'header') {
        if (defs.header) {
          defs.header.base_offset = baseOffset;
          defs.header.base_subtract = baseSubtract !== 0;
        }
      } else if (doneSection === 'table' && tbl) {
        const finalized = finalizeLegacyTable(tbl, categories, baseOffset, baseSubtract);
        tbl = null;
        if (finalized) {
          if (defs.maps.some((existing) => existing.id === finalized.id)) {
            const suffix = finalized.unique_id || String(defs.maps.length + 1);
            finalized.id = `${finalized.id}_${suffix}`;
          }
          defs.maps.push(finalized);
        }
      } else if (doneSection === 'constant' && cst) {
        const c = cst;
        cst = null;
        const catMems = collectCatMems(c.catIds, categories);
        const { dtype, endian } = parseTypeFlags(c.flags, Math.max(8, c.bits));
        const addr = applyBaseOffset(c.address, baseOffset, baseSubtract);
        defs.constants.push({
          id: `const_${addr.toString(16)}`,
          name: c.title.trim() || `Constant_0x${addr.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(catMems, ''),
          address: addr,
          dtype,
          endian,
          scaling: {
            equation: c.equation,
            unit: c.unit,
            decimals: c.decimals,
          },
          unique_id: c.uniqueId || null,
          description: c.description.trim(),
          base_flags: c.baseFlags,
          read_only: (c.baseFlags & 0x02) !== 0,
          vis_level: c.visLevel,
          output_type: Math.max(1, c.outputType),
          min_val: c.minVal,
          max_val: c.maxVal,
          use_low_range: (c.flags & 0x10) !== 0,
          use_high_range: (c.flags & 0x20) !== 0,
        });
      } else if (doneSection === 'flag' && flg) {
        const f = flg;
        flg = null;
        const catMems = collectCatMems(f.catIds, categories);
        if (f.setMask !== null && f.setMask !== 0) {
          f.mask = f.setMask;
        } else if (f.bitNum !== null) {
          f.mask = f.bitNum >= 0 && f.bitNum < 32 ? (1 << f.bitNum) >>> 0 : 1;
        }
        const { dtype, endian } = parseTypeFlags(f.flags, Math.max(8, f.bits));
        const addr = applyBaseOffset(f.address, baseOffset, baseSubtract);
        defs.flags.push({
          id: `flag_${addr.toString(16)}_${f.mask.toString(16)}`,
          name: f.title.trim() || `Flag_0x${addr.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(catMems, ''),
          address: addr,
          dtype,
          mask: f.mask,
          endian,
          unique_id: f.uniqueId || null,
          base_flags: f.baseFlags,
          read_only: (f.baseFlags & 0x02) !== 0,
          vis_level: f.visLevel,
        });
      } else if (doneSection === 'checksum' && chk) {
        const c = chk;
        chk = null;
        if (c.startAddress !== 0 || c.endAddress !== 0 || c.storeAddress !== 0) {
          const baseId = c.id.trim() || `checksum_${(defs.checksums?.length ?? 0) + 1}`;
          const name = c.title.trim() || `Checksum_${baseId}`;
          const sub = baseSubtract !== 0;
          defs.checksums?.push({
            id: baseId,
            name,
            start_address: applyBaseOffsetCheckedTs(c.startAddress, baseOffset, sub),
            end_address: applyBaseOffsetCheckedTs(c.endAddress, baseOffset, sub),
            store_address: applyBaseOffsetCheckedTs(c.storeAddress, baseOffset, sub),
            data_bits: c.dataBits || 8,
            sum_bits: c.sumBits || 16,
            little_endian: c.littleEndian,
            calculation_method: c.calculationMethod,
            plugin_module_id: null,
            filename: null,
          });
        }
      }
      continue;
    }

    if (!section) continue;
    const kv = splitKvLine(trimmed);
    if (!kv) continue;
    const [key] = kv;
    let rawVal = kv[1];
    if (rawVal.startsWith('"') && !hasClosingQuote(rawVal)) {
      while (i + 1 < rawLines.length) {
        i += 1;
        rawVal += `\n${rawLines[i]}`;
        if (rawLines[i].trimEnd().endsWith('"')) break;
      }
    }

    const upper = key.toUpperCase();
    if (section === 'header') {
      if (upper === 'FILEVERS') {
        const v = unquoteVal(rawVal);
        if (v && defs.header) defs.header.file_version = v;
      } else if (upper === 'DEFTITLE' && defs.header) {
        defs.header.title = unquoteVal(rawVal);
      } else if (upper === 'DESC' && defs.header) {
        defs.header.description = unquoteVal(rawVal);
      } else if (upper === 'AUTHOR' && defs.header) {
        defs.header.author = unquoteVal(rawVal);
      } else if (upper === 'BASEOFFSET') {
        baseOffset = parseIntXdf(rawVal) ?? 0;
      } else if (upper === 'GENFLAGS') {
        baseSubtract = (parseIntXdf(rawVal) ?? 0) & 0x01;
      } else if (upper.startsWith('CATEGORY')) {
        const idxStr = upper.slice('CATEGORY'.length);
        if (/^\d+$/.test(idxStr)) {
          const idx = Number.parseInt(idxStr, 10);
          const name = unquoteVal(rawVal);
          if (name.trim()) categories.set(idx, name);
        }
      }
    } else if (section === 'table' && tbl) {
      if (parseCatSlot(key, rawVal, tbl.catIds)) continue;
      if (upper === 'UNIQUEID') tbl.uniqueId = normalizeUniqueId(rawVal);
      else if (upper === 'BASEFLAGS') tbl.baseFlags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'VISLEVEL') tbl.visLevel = clamp(parseUsizeXdf(rawVal) ?? 0, 0, 10);
      else if (upper === 'TITLE') tbl.title = unquoteVal(rawVal);
      else if (upper === 'DESC') tbl.description = unquoteVal(rawVal);
      else if (upper === 'ADDRESS') {
        const a = parseUsizeXdf(rawVal);
        if (a !== null) {
          tbl.address = a;
          tbl.hasAddress = true;
        }
      } else if (upper === 'SIZEINBITS' || upper === 'SIZEBITS') {
        const b = parseUsizeXdf(rawVal);
        if (b === 8 || b === 16 || b === 32) tbl.bits = b;
      } else if (upper === 'FLAGS') tbl.flags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'ZEQ' || upper === 'EQUATION') tbl.equation = cleanEquation(rawVal);
      else if (upper === 'OUTTYPE') tbl.outputType = clamp(parseUsizeXdf(rawVal) ?? 1, 1, 4);
      else if (upper === 'DECIMALPL') tbl.decimals = clamp(parseUsizeXdf(rawVal) ?? 2, 0, 6);
      else if (upper === 'RANGELOW') tbl.minVal = parseFiniteFloat(rawVal);
      else if (upper === 'RANGEHIGH') tbl.maxVal = parseFiniteFloat(rawVal);
      else if (upper === 'ROWS') tbl.rows = Math.max(1, parseUsizeXdf(rawVal) ?? 1);
      else if (upper === 'COLS') tbl.cols = Math.max(1, parseUsizeXdf(rawVal) ?? 1);
      else if (upper === 'POPBYCOL') tbl.popByCol = (parseUsizeXdf(rawVal) ?? 0) !== 0;
      else if (upper === 'XUNITS') tbl.xUnits = unquoteVal(rawVal);
      else if (upper === 'YUNITS') tbl.yUnits = unquoteVal(rawVal);
      else if (upper === 'ZUNITS') tbl.zUnits = unquoteVal(rawVal);
      else if (upper === 'XLABELS') tbl.xLabels = rawVal;
      else if (upper === 'YLABELS') tbl.yLabels = rawVal;
      else if (upper === 'XEQ' || upper === 'XLABELEQ') tbl.xEq = cleanEquation(rawVal);
      else if (upper === 'YEQ' || upper === 'YLABELEQ') tbl.yEq = cleanEquation(rawVal);
      else if (upper === 'XOUTTYPE') tbl.xOutType = clamp(parseUsizeXdf(rawVal) ?? 1, 1, 4);
      else if (upper === 'YOUTTYPE') tbl.yOutType = clamp(parseUsizeXdf(rawVal) ?? 1, 1, 4);
      else if (upper === 'XOUTPUTDIG') tbl.xDecimals = clamp(parseUsizeXdf(rawVal) ?? 2, 0, 6);
      else if (upper === 'YOUTPUTDIG') tbl.yDecimals = clamp(parseUsizeXdf(rawVal) ?? 2, 0, 6);
      else if (upper === 'XADDRESS') tbl.xAddress = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'XDATASIZE') tbl.xDataBits = normalizeAxisBits(parseUsizeXdf(rawVal) ?? 1);
      else if (upper === 'XADDRSTEP') tbl.xAddrStep = parseIntXdf(rawVal) ?? 0;
      else if (upper === 'XAXISMIN') tbl.xMin = parseFiniteFloat(rawVal);
      else if (upper === 'XAXISMAX') tbl.xMax = parseFiniteFloat(rawVal);
      else if (upper === 'XLABELLINK') tbl.xLinkId = normalizeUniqueId(rawVal);
      else if (upper === 'YADDRESS') tbl.yAddress = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'YDATASIZE') tbl.yDataBits = normalizeAxisBits(parseUsizeXdf(rawVal) ?? 1);
      else if (upper === 'YADDRSTEP') tbl.yAddrStep = parseIntXdf(rawVal) ?? 0;
      else if (upper === 'YAXISMIN') tbl.yMin = parseFiniteFloat(rawVal);
      else if (upper === 'YAXISMAX') tbl.yMax = parseFiniteFloat(rawVal);
      else if (upper === 'YLABELLINK') tbl.yLinkId = normalizeUniqueId(rawVal);
    } else if (section === 'constant' && cst) {
      if (parseCatSlot(key, rawVal, cst.catIds)) continue;
      if (upper === 'UNIQUEID') cst.uniqueId = normalizeUniqueId(rawVal);
      else if (upper === 'BASEFLAGS') cst.baseFlags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'VISLEVEL') cst.visLevel = clamp(parseUsizeXdf(rawVal) ?? 0, 0, 10);
      else if (upper === 'TITLE') cst.title = unquoteVal(rawVal);
      else if (upper === 'DESC') cst.description = unquoteVal(rawVal);
      else if (upper === 'UNITS') cst.unit = unquoteVal(rawVal);
      else if (upper === 'SIZEINBITS' || upper === 'SIZEBITS') {
        const b = parseUsizeXdf(rawVal);
        if (b === 8 || b === 16 || b === 32) cst.bits = b;
      } else if (upper === 'ADDRESS') cst.address = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'FLAGS') cst.flags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'EQUATION') cst.equation = cleanEquation(rawVal);
      else if (upper === 'OUTTYPE') cst.outputType = clamp(parseUsizeXdf(rawVal) ?? 1, 1, 4);
      else if (upper === 'DECIMALPL') cst.decimals = clamp(parseUsizeXdf(rawVal) ?? 2, 0, 6);
      else if (upper === 'RANGELOW') cst.minVal = parseFiniteFloat(rawVal);
      else if (upper === 'RANGEHIGH') cst.maxVal = parseFiniteFloat(rawVal);
    } else if (section === 'flag' && flg) {
      if (parseCatSlot(key, rawVal, flg.catIds)) continue;
      if (upper === 'UNIQUEID') flg.uniqueId = normalizeUniqueId(rawVal);
      else if (upper === 'BASEFLAGS') flg.baseFlags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'VISLEVEL') flg.visLevel = clamp(parseUsizeXdf(rawVal) ?? 0, 0, 10);
      else if (upper === 'TITLE') flg.title = unquoteVal(rawVal);
      else if (upper === 'SIZEINBITS' || upper === 'SIZEBITS') {
        const b = parseUsizeXdf(rawVal);
        if (b === 8 || b === 16 || b === 32) flg.bits = b;
      } else if (upper === 'ADDRESS') flg.address = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'FLAGS') flg.flags = parseUsizeXdf(rawVal) ?? 0;
      else if (upper === 'BITNUMBER') flg.bitNum = parseUsizeXdf(rawVal);
      else if (upper === 'SETMASK' || upper === 'SETVALUE') {
        const m = parseUsizeXdf(rawVal);
        if (m !== null) flg.setMask = m;
      }
    } else if (section === 'checksum' && chk) {
      if (upper === 'UNIQUEID') chk.id = normalizeUniqueId(rawVal);
      else if (upper === 'TITLE') chk.title = unquoteVal(rawVal);
      else if (upper === 'DATASTART') {
        const a = parseUsizeXdf(rawVal);
        if (a !== null) chk.startAddress = a;
      } else if (upper === 'DATAEND') {
        const a = parseUsizeXdf(rawVal);
        if (a !== null) chk.endAddress = a;
      } else if (upper === 'STOREADDR') {
        const a = parseUsizeXdf(rawVal);
        if (a !== null) chk.storeAddress = a;
      } else if (upper === 'DATASIZEBITS') {
        const v = parseUsizeXdf(rawVal);
        if (v !== null) {
          const exact = normalizeChecksumExactBits(v) ?? (v === 1 || v === 2 || v === 4 ? normalizeChecksumBits(v) : null);
          if (exact === null) throw new Error(`unsupported legacy XDF DataSizeBits '${rawVal}'`);
          chk.dataBits = exact;
        }
      } else if (upper === 'SIZEBITS') {
        const v = parseUsizeXdf(rawVal);
        if (v !== null) {
          const exact = normalizeChecksumExactBits(v) ?? (v === 1 || v === 2 || v === 4 ? normalizeChecksumBits(v) : null);
          if (exact === null) throw new Error(`unsupported legacy XDF SizeBits '${rawVal}'`);
          chk.sumBits = exact;
        }
      } else if (upper === 'CALCMETHOD') {
        const n = parseUsizeXdf(rawVal);
        chk.calculationMethod = n !== null ? String(n) : unquoteVal(rawVal);
      } else if (upper === 'FLAGS') {
        const fl = parseUsizeXdf(rawVal) ?? 0;
        if ((fl & 0x02) !== 0) chk.littleEndian = true;
      }
    }
  }

  resolveLinkedAxes(defs);
  return defs;
}
