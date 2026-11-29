import type {
  AxisDef,
  Definitions,
  MapDef,
  SyncGroupDef,
  ValueLookupTableDef,
} from '../../types/kivi.ts';
import { tryEvalEquation } from '../equationEval.ts';
import { axisElementByteOffset, dtypeByteSize, readRawValue } from '../matrixRom.ts';
import { MAX_AXIS_POINTS, MAX_LINK_DEPTH, normalizeUniqueId } from './xdfHelpers.ts';

export function resolveLinkedAxes(defs: Definitions): void {
  const tableLookup = new Map<string, MapDef>();
  for (const m of defs.maps) {
    if (m.unique_id) tableLookup.set(m.unique_id, m);
  }
  const funcLookup = new Map<string, AxisDef>();
  for (const f of defs.functions ?? []) {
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
