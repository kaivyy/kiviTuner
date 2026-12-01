import type {
  AxisDef,
  Definitions,
  MapDef,
  SyncGroupDef,
  ValueLookupTableDef,
} from '../../types/kivi.ts';
import { evalEquation } from '../equationEval.ts';
import { axisElementByteOffset, dtypeByteSize, readRawValue } from '../matrixRom.ts';
import {
  effectiveAxisProvenance,
  MAX_AXIS_POINTS,
  MAX_LINK_DEPTH,
  normalizeUniqueId,
} from './xdfHelpers.ts';

export function resolveLinkedAxes(defs: Definitions): void {
  const tableLookup = new Map<string, MapDef>();
  for (const m of defs.maps) {
    if (m.unique_id) tableLookup.set(m.unique_id, m);
  }
  const funcLookup = new Map<string, AxisDef>();
  for (const f of defs.functions ?? []) {
    const chosen =
      f.y_axis.address > 0 ||
      (f.y_axis.labels?.length ?? 0) > 0 ||
      (f.y_axis.values?.length ?? 0) > 0
        ? f.y_axis
        : f.x_axis;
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
            axis.address = 0;
            axis.provenance = 'missing';
            axis.state_reason = axis.link_obj_id
              ? `unresolved linked table '${axis.link_obj_id}'`
              : 'linked axis missing linkobjid';
            continue;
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
          const nextProv =
            target.address > 0
              ? 'rom_backed'
              : targetVals.length > 0 || targetLbls.length > 0
                ? 'fixed'
                : 'virtual';
          if (
            axis.address !== target.address ||
            axis.length !== nextLen ||
            axis.provenance !== nextProv
          ) {
            changed = true;
          }
          axis.address = target.address;
          axis.length = nextLen;
          axis.dtype = target.dtype;
          axis.endian = target.endian;
          axis.major_stride_bits = target.major_stride_bits ?? 0;
          axis.minor_stride_bits = target.minor_stride_bits ?? 0;
          axis.scaling = { ...target.scaling };
          axis.provenance = nextProv;
          if (target.address > 0) {
            axis.state_reason = null;
          } else if (targetVals.length > 0 || targetLbls.length > 0) {
            if (!axis.values || axis.values.length === 0) axis.values = [...targetVals];
            if (!axis.labels || axis.labels.length === 0) axis.labels = [...targetLbls];
            axis.state_reason = null;
          } else {
            axis.state_reason = `linked table '${axis.link_obj_id}' has no ROM address`;
          }
        } else if (axis.source === 'linked_function') {
          const fAx = axis.link_obj_id ? funcLookup.get(axis.link_obj_id) : undefined;
          if (!fAx) {
            axis.source = 'external';
            axis.address = 0;
            axis.provenance = 'missing';
            axis.state_reason = axis.link_obj_id
              ? `unresolved linked function '${axis.link_obj_id}'`
              : 'linked axis missing linkobjid';
            continue;
          }
          const prevAddr = axis.address;
          const prevLen = axis.length;
          const prevProv = axis.provenance;
          const nextLen = Math.min(
            MAX_AXIS_POINTS,
            axis.length > 1 ? axis.length : Math.max(1, fAx.length, fallbackLen)
          );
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
          const nextProv =
            fAx.address > 0
              ? 'rom_backed'
              : (axis.labels?.length ?? 0) > 0 || (axis.values?.length ?? 0) > 0
                ? 'fixed'
                : effectiveAxisProvenance(fAx);
          if (prevAddr !== fAx.address || prevLen !== nextLen || prevProv !== nextProv) {
            changed = true;
          }
          axis.provenance = nextProv;
          axis.state_reason = nextProv === 'rom_backed' ? null : (fAx.state_reason ?? null);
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

function hydrateSingleAxis(axis: AxisDef, rom: Uint8Array): void {
  const provenance = effectiveAxisProvenance(axis);
  axis.provenance = provenance;

  if (provenance !== 'rom_backed') {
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

  if (!axis.length || axis.length <= 0 || axis.length > MAX_AXIS_POINTS) {
    axis.values = [];
    axis.raw_values = [];
    axis.conversion_error = null;
    if (!axis.length || axis.length <= 0) {
      axis.provenance = 'missing';
      axis.state_reason = 'ROM-backed axis has length 0';
    } else {
      axis.provenance = 'unsupported';
      axis.state_reason = `axis length ${axis.length} exceeds MAX_AXIS_POINTS (${MAX_AXIS_POINTS})`;
    }
    return;
  }

  const elemBytes = dtypeByteSize(axis.dtype);
  const rawVals: number[] = [];

  for (let i = 0; i < axis.length; i++) {
    const off = axisElementByteOffset(axis, i);
    const raw =
      off >= 0 && off + elemBytes <= rom.length
        ? readRawValue(rom, off, axis.dtype, axis.endian)
        : Number.NaN;
    if (!Number.isFinite(raw)) {
      axis.values = [];
      axis.raw_values = [];
      axis.conversion_error = null;
      axis.state_reason = `axis breakpoint[${i}] at 0x${Math.max(0, off).toString(16).toUpperCase()} exceeds ROM bounds (${rom.length} B) or is non-finite`;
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
        axis.conversion_error = err;
        axis.state_reason = err;
        return;
      }
      scaledVals.push(scaled);
    } catch (e) {
      const detail = e instanceof Error ? e.message : String(e);
      const err = `scaling '${axis.scaling.equation}' failed at index ${i}: ${detail}`;
      axis.values = [];
      axis.conversion_error = err;
      axis.state_reason = err;
      return;
    }
  }

  axis.conversion_error = null;
  axis.state_reason = null;
  axis.labels = scaledVals.map((v) => formatAxisLabel(v, axis.scaling.decimals));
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
