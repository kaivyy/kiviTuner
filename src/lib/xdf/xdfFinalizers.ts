import type {
  Definitions,
  MathVarDef,
  PatchEntryDef,
  ScopedEquation,
  ValueLookupEntry,
  ValueLookupTableDef,
} from '../../types/kivi.ts';
import {
  applyBaseOffset,
  applyBaseOffsetCheckedTs,
  finalizeAxis,
  MAX_TABLE_CELLS,
  parseTypeFlags,
  resolveJoinedCategory,
  type AxisDraft,
} from './xdfHelpers.ts';

export type TableDraft = {
  uniqueId: string;
  flags: number;
  baseFlags: number;
  visLevel: number;
  title: string;
  category: string;
  catMems: Array<{ level: number; name: string }>;
  description: string;
  equation: string;
  axes: Record<string, AxisDraft>;
  cellEquations: ScopedEquation[];
  mathVars: MathVarDef[];
  daLinkId: string;
  lookupRefId: string | null;
  inlineLookup: ValueLookupTableDef | null;
  disableArbitraryInput: boolean;
};

export type FuncDraft = {
  uniqueId: string;
  baseFlags: number;
  visLevel: number;
  title: string;
  description: string;
  category: string;
  catMems: Array<{ level: number; name: string }>;
  axes: Record<string, AxisDraft>;
};

export type ConstDraft = {
  uniqueId: string;
  itemFlags: number;
  baseFlags: number;
  visLevel: number;
  title: string;
  description: string;
  category: string;
  catMems: Array<{ level: number; name: string }>;
  address: number;
  bits: number;
  flags: number;
  equation: string;
  unit: string;
  decimals: number;
  fineStep: number | null;
  coarseStep: number | null;
  dataType: number | null;
  unitType: number | null;
  daLinkId: string;
  lookupRefId: string | null;
  inlineLookup: ValueLookupTableDef | null;
  disableArbitraryInput: boolean;
  outputType: number;
  minVal: number | null;
  maxVal: number | null;
  mathVars: MathVarDef[];
};

export type FlagDraft = {
  uniqueId: string;
  baseFlags: number;
  visLevel: number;
  title: string;
  category: string;
  catMems: Array<{ level: number; name: string }>;
  address: number;
  bits: number;
  flags: number;
  mask: number;
};

export type PatchDraft = {
  id: string;
  flags: number;
  baseFlags: number;
  visLevel: number;
  title: string;
  category: string;
  catMems: Array<{ level: number; name: string }>;
  description: string;
  entries: PatchEntryDef[];
};

export type ChecksumRegionDraft = {
  startAddress: number;
  endAddress: number;
  storeAddress: number;
  dataBits: number;
  sumBits: number;
  littleEndian: boolean;
  calculationMethod: string;
  invalidWidth?: string | null;
};

export type ChecksumDraft = {
  id: string;
  title: string;
  pluginModuleId: string | null;
  filename: string | null;
  regions: ChecksumRegionDraft[];
  activeRegion: ChecksumRegionDraft | null;
};

export type LookupDraft = {
  id: string;
  title: string;
  flags: number;
  entries: ValueLookupEntry[];
};

export type SyncGroupDraft = {
  name: string;
  description: string;
  flags: number;
  memberIds: string[];
};

export type MergeDraft = {
  file: string;
  guid: string;
  maps: Array<{ kind: number; from: string; to: string }>;
};

export function pushFinalizedFunction(
  defs: Definitions,
  currentFunc: FuncDraft,
  baseOffset: number,
  baseSubtract: number
): void {
  const id = currentFunc.uniqueId || `func_${(defs.functions?.length ?? 0) + 1}`;
  defs.functions?.push({
    id,
    unique_id: id,
    name: currentFunc.title.trim() || `Function_${id}`,
    category: resolveJoinedCategory(currentFunc.catMems, currentFunc.category),
    x_axis: currentFunc.axes.x
      ? finalizeAxis(currentFunc.axes.x, Math.max(1, currentFunc.axes.x.cols, currentFunc.axes.x.rows), baseOffset, baseSubtract)
      : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 }, source: 'external', provenance: 'missing' },
    y_axis: currentFunc.axes.y
      ? finalizeAxis(currentFunc.axes.y, Math.max(1, currentFunc.axes.y.rows, currentFunc.axes.y.cols), baseOffset, baseSubtract)
      : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 }, source: 'external', provenance: 'missing' },
    base_flags: currentFunc.baseFlags,
    description: currentFunc.description.trim(),
    read_only: (currentFunc.baseFlags & 0x02) !== 0,
    vis_level: currentFunc.visLevel,
  });
}

export function pushFinalizedTable(
  defs: Definitions,
  currentTable: TableDraft,
  baseOffset: number,
  baseSubtract: number
): void {
  const z = currentTable.axes.z;
  if (!z || (!z.hasEmbeddedData && z.address === 0)) return;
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
    Boolean(
      ax &&
        (ax.hasEmbeddedData ||
          ax.labels.length > 0 ||
          ax.linkObjId ||
          ax.daLinkId ||
          (ax.embedType !== null && [1, 2, 3].includes(ax.embedType)) ||
          ax.kiviProvenance.kind !== 'absent')
    );
  const useLowRange = (currentTable.flags & 0x10) !== 0;
  const useHighRange = (currentTable.flags & 0x20) !== 0;
  const baseId = `map_${addr.toString(16)}`;
  const uniqueId = currentTable.uniqueId || null;
  const collided = defs.maps.some((m) => m.id === baseId);
  const id = collided ? `${baseId}_${uniqueId ?? defs.maps.length + 1}` : baseId;
  const readOnly = (currentTable.baseFlags & 0x02) !== 0 || (z.baseFlags & 0x02) !== 0;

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
    base_flags: currentTable.baseFlags,
    read_only: readOnly,
    vis_level: currentTable.visLevel || z.visLevel,
    fine_step: z.fineStep,
    coarse_step: z.coarseStep,
    data_type: z.dataType,
    unit_type: z.unitType,
    lookup_ref_id: currentTable.lookupRefId,
    inline_lookup: currentTable.inlineLookup,
    disable_arbitrary_input: currentTable.disableArbitraryInput,
  });
}

export function pushFinalizedConst(
  defs: Definitions,
  currentConst: ConstDraft,
  baseOffset: number,
  baseSubtract: number
): void {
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
    unique_id: currentConst.uniqueId || null,
    description: currentConst.description.trim(),
    base_flags: currentConst.baseFlags,
    read_only: (currentConst.baseFlags & 0x02) !== 0,
    vis_level: currentConst.visLevel,
    fine_step: currentConst.fineStep,
    coarse_step: currentConst.coarseStep,
    data_type: currentConst.dataType,
    unit_type: currentConst.unitType,
    da_link_id: currentConst.daLinkId || null,
    lookup_ref_id: currentConst.lookupRefId,
    inline_lookup: currentConst.inlineLookup,
    disable_arbitrary_input: currentConst.disableArbitraryInput,
    output_type: currentConst.outputType,
    min_val: currentConst.minVal,
    max_val: currentConst.maxVal,
    use_low_range: (currentConst.itemFlags & 0x10) !== 0,
    use_high_range: (currentConst.itemFlags & 0x20) !== 0,
    math_vars: currentConst.mathVars,
  });
}

export function pushFinalizedFlag(
  defs: Definitions,
  currentFlag: FlagDraft,
  baseOffset: number,
  baseSubtract: number
): void {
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
    unique_id: currentFlag.uniqueId || null,
    base_flags: currentFlag.baseFlags,
    read_only: (currentFlag.baseFlags & 0x02) !== 0,
    vis_level: currentFlag.visLevel,
  });
}

export function pushFinalizedPatch(
  defs: Definitions,
  currentPatch: PatchDraft,
  baseOffset: number,
  baseSubtract: number
): void {
  const id = currentPatch.id.trim() || `patch_${(defs.patches?.length ?? 0) + 1}`;
  defs.patches?.push({
    id,
    name: currentPatch.title.trim() || `Patch_${id}`,
    category: resolveJoinedCategory(currentPatch.catMems, currentPatch.category),
    description: currentPatch.description.trim(),
    entries: currentPatch.entries.map((e) => ({
      ...e,
      address: applyBaseOffset(e.address, baseOffset, baseSubtract),
    })),
    flags: currentPatch.flags,
    base_flags: currentPatch.baseFlags,
    read_only: (currentPatch.baseFlags & 0x02) !== 0,
    vis_level: currentPatch.visLevel,
    is_default_signature: (currentPatch.flags & 0x01) !== 0,
  });
}

export function pushFinalizedChecksum(
  defs: Definitions,
  currentChecksum: ChecksumDraft,
  baseOffset: number,
  baseSubtract: number
): void {
  const baseId = currentChecksum.id.trim() || `checksum_${(defs.checksums?.length ?? 0) + 1}`;
  const baseTitle = currentChecksum.title.trim() || `Checksum_${baseId}`;
  const sub = baseSubtract !== 0;
  const regions =
    currentChecksum.regions.length > 0
      ? currentChecksum.regions
      : [
          {
            startAddress: 0,
            endAddress: 0,
            storeAddress: 0,
            dataBits: 8,
            sumBits: 16,
            littleEndian: false,
            calculationMethod: '',
          },
        ];
  regions.forEach((reg, idx) => {
    if (reg.invalidWidth) {
      throw new Error(`Invalid XDF metadata: ${reg.invalidWidth}`);
    }
    const regionId = regions.length > 1 ? `${baseId}#${idx + 1}` : baseId;
    const regionName = regions.length > 1 ? `${baseTitle} (Region ${idx + 1})` : baseTitle;
    defs.checksums?.push({
      id: regionId,
      name: regionName,
      start_address: applyBaseOffsetCheckedTs(reg.startAddress, baseOffset, sub),
      end_address: applyBaseOffsetCheckedTs(reg.endAddress, baseOffset, sub),
      store_address: applyBaseOffsetCheckedTs(reg.storeAddress, baseOffset, sub),
      data_bits: reg.dataBits || 8,
      sum_bits: reg.sumBits || 16,
      little_endian: reg.littleEndian,
      calculation_method: reg.calculationMethod,
      plugin_module_id: currentChecksum.pluginModuleId,
      filename: currentChecksum.filename,
    });
  });
}
