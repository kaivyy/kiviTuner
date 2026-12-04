import type {
  AxisDef,
  Definitions,
  MapDef,
  SyncGroupDef,
  ValueLookupTableDef,
} from '../../types/kivi.ts';
import { evalEquation } from '../equationEval.ts';
import {
  checkedAxisElementByteOffset,
  readRawValue,
} from '../matrixRom.ts';
import {
  effectiveAxisProvenance,
  MAX_AXIS_POINTS,
  MAX_LINK_DEPTH,
  normalizeUniqueId,
} from './xdfHelpers.ts';

function chooseFunctionLinkAxis(f: Definitions['functions'] extends Array<infer T> | undefined ? NonNullable<T> : never): AxisDef {
  const y = f.y_axis;
  const yPresent =
    y.length > 0 ||
    y.address > 0 ||
    (y.labels?.length ?? 0) > 0 ||
    (y.values?.length ?? 0) > 0 ||
    (y.provenance !== undefined && y.provenance !== 'missing') ||
    (y.state_reason !== null && y.state_reason !== undefined) ||
    y.source === 'linked_function' ||
    y.source === 'linked_table';
  const base = yPresent ? y : f.x_axis;
  const cloned: AxisDef = {
    ...base,
    labels: base.labels ? [...base.labels] : base.labels,
    values: base.values ? [...base.values] : base.values,
    raw_values: base.raw_values ? [...base.raw_values] : base.raw_values,
    math_vars: base.math_vars ? [...base.math_vars] : base.math_vars,
    scaling: { ...base.scaling },
  };
  if (f.read_only) cloned.read_only = true;
  return cloned;
}

type LinkEdge = { isTable: boolean; id: string };

function detectLinkedCycleTs(
  startUid: string | null | undefined,
  startIsTable: boolean,
  initialTarget: string,
  initialTargetIsTable: boolean,
  tableEdges: Map<string, { addr: number; edge: LinkEdge | null }>,
  funcEdges: Map<string, LinkEdge | null>
): string | null {
  const visited = new Set<string>();
  if (startUid) {
    visited.add(`${startIsTable ? 'tbl' : 'fn'}:${startUid}`);
  }
  let curIsTable = initialTargetIsTable;
  let curId = initialTarget;
  for (let i = 0; i <= MAX_LINK_DEPTH; i++) {
    const key = `${curIsTable ? 'tbl' : 'fn'}:${curId}`;
    if (visited.has(key)) return curId;
    visited.add(key);
    let next: LinkEdge | null = null;
    if (curIsTable) {
      const entry = tableEdges.get(curId);
      if (entry && entry.addr <= 0) next = entry.edge;
    } else {
      next = funcEdges.get(curId) ?? null;
    }
    if (!next) return null;
    curIsTable = next.isTable;
    curId = next.id;
  }
  return curId;
}

function resolveSingleLinkedAxisTs(
  axis: AxisDef,
  ownerUid: string | null | undefined,
  ownerIsTable: boolean,
  fallbackLen: number,
  tableLookup: Map<string, MapDef>,
  funcLookup: Map<string, AxisDef>,
  tableEdges: Map<string, { addr: number; edge: LinkEdge | null }>,
  funcEdges: Map<string, LinkEdge | null>
): boolean {
  if (axis.source === 'linked_table') {
    const linkId = axis.link_obj_id?.trim() ?? '';
    if (!linkId) {
      const changed = axis.provenance !== 'missing' || axis.address !== 0;
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'missing';
      axis.provenance_unverified = false;
      axis.state_reason = 'linked axis missing linkobjid';
      return changed;
    }
    const cyc = detectLinkedCycleTs(ownerUid, ownerIsTable, linkId, true, tableEdges, funcEdges);
    if (cyc) {
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'unsupported';
      axis.provenance_unverified = false;
      axis.state_reason = `circular linked table reference detected at '${cyc}'`;
      return true;
    }
    const target = tableLookup.get(linkId);
    if (!target) {
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'missing';
      axis.provenance_unverified = false;
      axis.state_reason = `unresolved linked table '${linkId}'`;
      return true;
    }
    const targetLen = Math.min(MAX_AXIS_POINTS, Math.max(target.rows, target.cols));
    const nextLen =
      axis.length > 1
        ? Math.min(MAX_AXIS_POINTS, axis.length)
        : targetLen > 0
          ? targetLen
          : Math.min(MAX_AXIS_POINTS, Math.max(1, fallbackLen));
    const targetVals = target.x_axis?.values ?? [];
    const targetLbls = target.x_axis?.labels ?? [];
    const hasStaticVals =
      !target.x_axis?.labels_from_rom && (targetVals.length > 0 || targetLbls.length > 0);
    const nextProv: AxisDef['provenance'] =
      target.address > 0 ? 'rom_backed' : hasStaticVals ? 'fixed' : 'virtual';
    const nextUnverified = nextProv === 'rom_backed' && Boolean(axis.provenance_unverified);
    const nextRo = Boolean(axis.read_only || target.read_only);
    const changed =
      axis.address !== target.address ||
      axis.length !== nextLen ||
      axis.provenance !== nextProv ||
      Boolean(axis.provenance_unverified) !== nextUnverified ||
      Boolean(axis.read_only) !== nextRo;
    axis.address = target.address;
    axis.length = nextLen;
    axis.dtype = target.dtype;
    axis.endian = target.endian;
    axis.major_stride_bits = target.major_stride_bits ?? 0;
    axis.minor_stride_bits = target.minor_stride_bits ?? 0;
    axis.scaling = { ...target.scaling };
    axis.read_only = nextRo;
    axis.raw_values = [];
    axis.conversion_error = null;
    axis.labels_from_rom = false;
    axis.provenance = nextProv;
    axis.provenance_unverified = nextUnverified;
    if (target.address > 0) {
      axis.state_reason = null;
    } else if (hasStaticVals) {
      if (!axis.values || axis.values.length === 0) axis.values = [...targetVals];
      if (!axis.labels || axis.labels.length === 0) axis.labels = [...targetLbls];
      axis.state_reason = null;
    } else {
      axis.values = [];
      axis.labels = [];
      axis.state_reason = `linked table '${linkId}' has no ROM address`;
    }
    return changed;
  }

  if (axis.source === 'linked_function') {
    const linkId = axis.link_obj_id?.trim() ?? '';
    if (!linkId) {
      const changed = axis.provenance !== 'missing' || axis.address !== 0;
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'missing';
      axis.provenance_unverified = false;
      axis.state_reason = 'linked axis missing linkobjid';
      return changed;
    }
    const cyc = detectLinkedCycleTs(ownerUid, ownerIsTable, linkId, false, tableEdges, funcEdges);
    if (cyc) {
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'unsupported';
      axis.provenance_unverified = false;
      axis.state_reason = `circular linked function reference detected at '${cyc}'`;
      return true;
    }
    const fAx = funcLookup.get(linkId);
    if (!fAx) {
      axis.source = 'external';
      axis.address = 0;
      axis.values = [];
      axis.labels = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.labels_from_rom = false;
      axis.provenance = 'missing';
      axis.provenance_unverified = false;
      axis.state_reason = `unresolved linked function '${linkId}'`;
      return true;
    }

    if (axis.labels_from_rom) {
      axis.labels = [];
      axis.values = [];
    }
    const targetProv = effectiveAxisProvenance(fAx);
    const nextLen = Math.min(
      MAX_AXIS_POINTS,
      axis.length > 1 ? axis.length : Math.max(1, fAx.length, fallbackLen)
    );
    const nextRo = Boolean(axis.read_only || fAx.read_only);
    let nextAddr = 0;
    let nextProv: NonNullable<AxisDef['provenance']> = targetProv;
    let nextReason: string | null = fAx.state_reason ?? null;

    if (targetProv === 'rom_backed' && fAx.address > 0) {
      nextAddr = fAx.address;
      nextProv = 'rom_backed';
      nextReason = fAx.state_reason ?? null;
    } else if (targetProv === 'fixed') {
      if (!fAx.labels_from_rom && fAx.labels && fAx.labels.length > 0 && (!axis.labels || axis.labels.length === 0)) {
        axis.labels = [...fAx.labels];
      }
      if (!fAx.labels_from_rom && fAx.values && fAx.values.length > 0 && (!axis.values || axis.values.length === 0)) {
        axis.values = [...fAx.values];
      }
      nextAddr = 0;
      nextProv = 'fixed';
      nextReason = fAx.state_reason ?? null;
    } else if (targetProv === 'inferred') {
      if (!fAx.labels_from_rom && fAx.labels && fAx.labels.length > 0 && (!axis.labels || axis.labels.length === 0)) {
        axis.labels = [...fAx.labels];
      }
      if (!fAx.labels_from_rom && fAx.values && fAx.values.length > 0 && (!axis.values || axis.values.length === 0)) {
        axis.values = [...fAx.values];
      }
      nextAddr = fAx.address;
      nextProv = 'inferred';
      nextReason =
        fAx.state_reason ??
        'Heuristically inferred linked function axis; verify against ECU definition';
    } else if (targetProv === 'unsupported') {
      axis.labels = [];
      axis.values = [];
      nextAddr = 0;
      nextProv = 'unsupported';
      nextReason =
        fAx.state_reason ?? `linked function '${linkId}' has unsupported axis representation`;
    } else if (targetProv === 'virtual') {
      axis.values = [];
      if (!fAx.labels_from_rom && fAx.labels && fAx.labels.length > 0 && (!axis.labels || axis.labels.length === 0)) {
        axis.labels = [...fAx.labels];
      }
      nextAddr = 0;
      nextProv = 'virtual';
      nextReason = fAx.state_reason ?? `linked function '${linkId}' is a virtual index axis`;
    } else {
      axis.labels = [];
      axis.values = [];
      nextAddr = 0;
      nextProv = 'missing';
      nextReason =
        fAx.state_reason ??
        `linked function '${linkId}' has no valid ROM address or fixed breakpoints`;
    }
    if (fAx.labels_from_rom && nextProv !== 'rom_backed' && nextProv !== 'inferred') {
      axis.labels = [];
      axis.values = [];
    }

    const nextUnverified =
      nextProv === 'rom_backed' &&
      (Boolean(axis.provenance_unverified) || Boolean(fAx.provenance_unverified));
    const changed =
      axis.address !== nextAddr ||
      axis.length !== nextLen ||
      axis.provenance !== nextProv ||
      Boolean(axis.provenance_unverified) !== nextUnverified ||
      Boolean(axis.read_only) !== nextRo ||
      (axis.state_reason ?? null) !== nextReason;

    axis.address = nextAddr;
    axis.length = nextLen;
    axis.dtype = fAx.dtype;
    axis.endian = fAx.endian;
    axis.major_stride_bits = fAx.major_stride_bits ?? 0;
    axis.minor_stride_bits = fAx.minor_stride_bits ?? 0;
    axis.scaling = { ...fAx.scaling };
    axis.read_only = nextRo;
    if ((!axis.math_vars || axis.math_vars.length === 0) && fAx.math_vars && fAx.math_vars.length > 0) {
      axis.math_vars = [...fAx.math_vars];
    }
    axis.raw_values = [];
    axis.conversion_error = fAx.conversion_error ?? null;
    axis.labels_from_rom = false;
    axis.provenance = nextProv;
    axis.provenance_unverified = nextUnverified;
    axis.state_reason = nextReason;
    return changed;
  }

  return false;
}

export function resolveLinkedAxes(defs: Definitions): void {
  const tableEdges = new Map<string, { addr: number; edge: LinkEdge | null }>();
  for (const m of defs.maps) {
    if (!m.unique_id) continue;
    const ax = m.x_axis;
    const edge: LinkEdge | null =
      ax?.source === 'linked_table' && ax.link_obj_id
        ? { isTable: true, id: ax.link_obj_id }
        : ax?.source === 'linked_function' && ax.link_obj_id
          ? { isTable: false, id: ax.link_obj_id }
          : null;
    tableEdges.set(m.unique_id, { addr: m.address, edge });
  }
  const funcEdges = new Map<string, LinkEdge | null>();
  for (const f of defs.functions ?? []) {
    if (!f.unique_id) continue;
    const chosen = chooseFunctionLinkAxis(f);
    const edge: LinkEdge | null =
      chosen.source === 'linked_table' && chosen.link_obj_id
        ? { isTable: true, id: chosen.link_obj_id }
        : chosen.source === 'linked_function' && chosen.link_obj_id
          ? { isTable: false, id: chosen.link_obj_id }
          : null;
    funcEdges.set(f.unique_id, edge);
  }

  for (let pass = 0; pass < MAX_LINK_DEPTH; pass++) {
    const tableLookup = new Map<string, MapDef>();
    for (const m of defs.maps) {
      if (m.unique_id) tableLookup.set(m.unique_id, m);
    }
    const funcLookup = new Map<string, AxisDef>();
    for (const f of defs.functions ?? []) {
      funcLookup.set(f.unique_id, chooseFunctionLinkAxis(f));
    }

    let changed = false;
    for (const f of defs.functions ?? []) {
      if (f.x_axis.source === 'linked_table' || f.x_axis.source === 'linked_function') {
        if (
          resolveSingleLinkedAxisTs(
            f.x_axis,
            f.unique_id,
            false,
            Math.max(1, f.x_axis.length),
            tableLookup,
            funcLookup,
            tableEdges,
            funcEdges
          )
        ) {
          changed = true;
        }
      }
      if (f.y_axis.source === 'linked_table' || f.y_axis.source === 'linked_function') {
        if (
          resolveSingleLinkedAxisTs(
            f.y_axis,
            f.unique_id,
            false,
            Math.max(1, f.y_axis.length),
            tableLookup,
            funcLookup,
            tableEdges,
            funcEdges
          )
        ) {
          changed = true;
        }
      }
    }

    const refreshedFuncLookup = new Map<string, AxisDef>();
    for (const f of defs.functions ?? []) {
      refreshedFuncLookup.set(f.unique_id, chooseFunctionLinkAxis(f));
    }

    for (const m of defs.maps) {
      if (m.x_axis) {
        if (
          resolveSingleLinkedAxisTs(
            m.x_axis,
            m.unique_id,
            true,
            m.cols,
            tableLookup,
            refreshedFuncLookup,
            tableEdges,
            funcEdges
          )
        ) {
          changed = true;
        }
      }
      if (m.y_axis) {
        if (
          resolveSingleLinkedAxisTs(
            m.y_axis,
            m.unique_id,
            true,
            m.rows,
            tableLookup,
            refreshedFuncLookup,
            tableEdges,
            funcEdges
          )
        ) {
          changed = true;
        }
      }
    }
    if (!changed) break;
  }
}

function formatAxisLabel(val: number, decimals: number): string {
  const dec = Math.max(0, Math.min(6, decimals ?? 0));
  const factor = Math.pow(10, dec);
  const r = Math.round(val * factor) / factor;
  return (Math.abs(r) < 1e-12 ? 0 : r).toFixed(dec);
}

function clearStaleRomLabels(axis: AxisDef): void {
  if (axis.labels_from_rom) {
    axis.labels = [];
    axis.labels_from_rom = false;
  } else if (
    axis.provenance === 'rom_backed' ||
    axis.provenance === 'missing' ||
    axis.provenance === 'unsupported'
  ) {
    axis.labels = [];
  }
}

function hydrateSingleAxis(axis: AxisDef, rom: Uint8Array): void {
  const rawProvenance = axis.provenance;
  const provenance = effectiveAxisProvenance(axis);
  axis.provenance = provenance;

  if (axis.address <= 0 && rawProvenance === 'rom_backed') {
    axis.raw_values = [];
    axis.conversion_error = null;
    axis.provenance_unverified = false;
    if (provenance === 'fixed' && !axis.labels_from_rom) {
      axis.state_reason =
        'ROM-backed axis at offset 0x00 is blocked; preserving definition values (ROM byte 0x00 access disabled)';
      if ((!axis.labels || axis.labels.length === 0) && axis.values && axis.values.length > 0) {
        axis.labels = axis.values.map((v) => formatAxisLabel(v, axis.scaling.decimals));
      }
    } else {
      axis.values = [];
      axis.provenance = 'missing';
      clearStaleRomLabels(axis);
      axis.state_reason = 'unresolved ROM-backed axis at offset 0x00 (ROM byte 0x00 access blocked)';
    }
    return;
  }

  if (provenance !== 'rom_backed') {
    axis.provenance_unverified = false;
    if (axis.labels_from_rom) {
      axis.values = [];
      axis.raw_values = [];
      axis.labels = [];
      axis.labels_from_rom = false;
      axis.conversion_error = null;
      if (provenance === 'missing' && (!axis.state_reason || !axis.state_reason.trim())) {
        axis.state_reason = 'axis has missing provenance (stale ROM labels cleared)';
      }
    }
    if (
      provenance === 'fixed' &&
      (!axis.labels || axis.labels.length === 0) &&
      axis.values &&
      axis.values.length > 0
    ) {
      axis.labels = axis.values.map((v) => formatAxisLabel(v, axis.scaling.decimals));
    }
    return;
  }
  if (axis.address <= 0) {
    axis.values = [];
    axis.raw_values = [];
    axis.conversion_error = null;
    axis.provenance = 'missing';
    axis.provenance_unverified = false;
    clearStaleRomLabels(axis);
    axis.state_reason = 'unresolved ROM-backed axis at offset 0x00 (ROM byte 0x00 access blocked)';
    return;
  }

  if (!axis.length || axis.length <= 0 || axis.length > MAX_AXIS_POINTS) {
    axis.values = [];
    axis.raw_values = [];
    axis.conversion_error = null;
    if (!axis.length || axis.length <= 0) {
      axis.provenance = 'missing';
      clearStaleRomLabels(axis);
      axis.state_reason = 'ROM-backed axis has length 0';
    } else {
      axis.provenance = 'unsupported';
      clearStaleRomLabels(axis);
      axis.state_reason = `axis length ${axis.length} exceeds MAX_AXIS_POINTS (${MAX_AXIS_POINTS})`;
    }
    return;
  }

  const rawVals: number[] = [];

  for (let i = 0; i < axis.length; i++) {
    const off = checkedAxisElementByteOffset(axis, i, rom.length);
    const raw =
      off !== null ? readRawValue(rom, off, axis.dtype, axis.endian) : Number.NaN;
    if (!Number.isFinite(raw)) {
      axis.values = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      clearStaleRomLabels(axis);
      axis.state_reason =
        off === null
          ? `axis breakpoint[${i}] exceeds ROM bounds (${rom.length} B) or has invalid stride`
          : `axis breakpoint[${i}] at 0x${off.toString(16).toUpperCase()} exceeds ROM bounds (${rom.length} B) or is non-finite`;
      return;
    }
    rawVals.push(raw);
  }

  // Preserve raw ROM breakpoints independently from scaling evaluation.
  axis.raw_values = rawVals;

  const eq = axis.scaling.equation.trim();
  const scaledVals: number[] = [];
  for (let i = 0; i < rawVals.length; i++) {
    const raw = rawVals[i];
    try {
      const scaled = !eq || eq === 'X' || eq === 'x' ? raw : evalEquation(eq, raw);
      if (!Number.isFinite(scaled)) {
        const err = `scaling '${axis.scaling.equation}' produced non-finite value at index ${i} (raw=${raw})`;
        axis.values = [];
        clearStaleRomLabels(axis);
        axis.conversion_error = err;
        axis.state_reason = err;
        return;
      }
      scaledVals.push(scaled);
    } catch (e) {
      const detail = e instanceof Error ? e.message : String(e);
      const err = `scaling '${axis.scaling.equation}' failed at index ${i}: ${detail}`;
      axis.values = [];
      clearStaleRomLabels(axis);
      axis.conversion_error = err;
      axis.state_reason = err;
      return;
    }
  }

  axis.conversion_error = null;
  axis.state_reason = null;
  axis.labels = scaledVals.map((v) => formatAxisLabel(v, axis.scaling.decimals));
  axis.labels_from_rom = true;
  // Preserve physical breakpoints unconditionally (1-point, constant, decreasing, repeated, or non-monotonic).
  axis.values = scaledVals;
}

function cloneAxisForHydration(axis: AxisDef | null | undefined): AxisDef | null | undefined {
  if (!axis) return axis;
  return {
    ...axis,
    values: axis.values ? [...axis.values] : undefined,
    raw_values: axis.raw_values ? [...axis.raw_values] : undefined,
    labels: axis.labels ? [...axis.labels] : axis.labels,
    scaling: { ...axis.scaling },
  };
}

export function hydrateMapsAxesFromRom(maps: MapDef[], rom: Uint8Array): MapDef[] {
  return maps.map((m) => {
    const clone: MapDef = {
      ...m,
      x_axis: cloneAxisForHydration(m.x_axis),
      y_axis: cloneAxisForHydration(m.y_axis),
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
    unique_id: c.unique_id ?? null,
    description: c.description,
    base_flags: c.base_flags,
    read_only: c.read_only,
    vis_level: c.vis_level,
    fine_step: c.fine_step ?? null,
    coarse_step: c.coarse_step ?? null,
    data_type: c.data_type ?? null,
    unit_type: c.unit_type ?? null,
    da_link_id: c.da_link_id ?? null,
    lookup_ref_id: c.lookup_ref_id ?? null,
    inline_lookup: c.inline_lookup ?? null,
    disable_arbitrary_input: c.disable_arbitrary_input,
    output_type: c.output_type,
    min_val: c.min_val ?? null,
    max_val: c.max_val ?? null,
    use_low_range: c.use_low_range,
    use_high_range: c.use_high_range,
    math_vars: c.math_vars ?? [],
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
    unique_id: f.unique_id ?? null,
    base_flags: f.base_flags,
    read_only: f.read_only,
    vis_level: f.vis_level,
  }));
  return [...tables, ...constants, ...flags];
}

export function findSyncGroupPeersTs(
  syncGroups: SyncGroupDef[],
  itemUid: string
): Array<{ groupName: string; peerIds: string[] }> {
  const norm = normalizeUniqueId(itemUid);
  if (!norm) return [];
  const out: Array<{ groupName: string; peerIds: string[] }> = [];
  for (const sg of syncGroups) {
    if (sg.member_ids.some((id) => normalizeUniqueId(id) === norm)) {
      out.push({
        groupName: sg.name,
        peerIds: sg.member_ids.filter((id) => normalizeUniqueId(id) !== norm),
      });
    }
  }
  return out;
}

export function resolveLookupTableForMap(
  map: MapDef | null | undefined,
  workspaceTables: ValueLookupTableDef[]
): ValueLookupTableDef | null {
  if (!map) return null;
  if (map.inline_lookup && map.inline_lookup.entries.length > 0) {
    return map.inline_lookup;
  }
  if (!map.lookup_ref_id) return null;
  const norm = normalizeUniqueId(map.lookup_ref_id);
  return (
    workspaceTables.find(
      (t) => normalizeUniqueId(t.id) === norm || t.id === map.lookup_ref_id
    ) ?? null
  );
}

export function resolveWritableSyncPeers(
  syncGroups: SyncGroupDef[],
  maps: MapDef[],
  currentMapId: string | null | undefined,
  currentUid: string | null | undefined,
  rows: number,
  cols: number
): { count: number; names: string[] } {
  const key = (currentUid || currentMapId || '').trim();
  if (!key || syncGroups.length === 0) return { count: 0, names: [] };
  const groups = findSyncGroupPeersTs(syncGroups, key);
  if (groups.length === 0) return { count: 0, names: [] };

  const byUid = new Map<string, MapDef>();
  for (const m of maps) {
    if (m.unique_id) byUid.set(normalizeUniqueId(m.unique_id), m);
    byUid.set(normalizeUniqueId(m.id), m);
  }
  const seen = new Set<string>();
  const names: string[] = [];
  for (const g of groups) {
    for (const pid of g.peerIds) {
      const peer = byUid.get(normalizeUniqueId(pid));
      if (
        peer &&
        peer.id !== currentMapId &&
        !peer.read_only &&
        peer.kind !== 'flag' &&
        peer.rows === rows &&
        peer.cols === cols &&
        !seen.has(peer.id)
      ) {
        seen.add(peer.id);
      }
    }
    if (!names.includes(g.groupName)) names.push(g.groupName);
  }
  return { count: seen.size, names };
}
