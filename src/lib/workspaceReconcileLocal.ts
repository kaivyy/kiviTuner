import { classifyMapSource } from '../components/editor/mapTreeModel.ts';
import { cellByteOffset } from './matrixRom.ts';
import { effectiveAxisProvenance } from './xdf/xdfHelpers.ts';
import type {
  AxisDef,
  DType,
  Endian,
  MapConflictRecord,
  MapDef,
  MapFieldDiff,
  MapSourceRecord,
} from '../types/kivi.ts';

export interface ReconcileSourceMetaInput {
  sourceId?: string;
  sourceName?: string;
  sourceFormat?: string;
  authoritative?: boolean;
}

export interface LocalReconcileResult {
  maps: MapDef[];
  resolvedIncoming: MapDef[];
  mergedCount: number;
  addedCount: number;
  conflictCount: number;
}

interface ResolvedSourceMeta {
  sourceId: string;
  sourceName: string;
  sourceFormat: string;
  authoritative: boolean;
}

const NON_AUTH_FORMATS = new Set([
  'blind_v3',
  'blind_v2',
  'blind_scan',
  'blind_draft',
  'zero_xdf',
  'diff_inferred',
]);

function dtypeByteSize(dtype: DType): number {
  if (dtype === 'u8' || dtype === 'i8') return 1;
  if (dtype === 'u16' || dtype === 'i16') return 2;
  return 4;
}

export function tableByteSpan(map: Pick<
  MapDef,
  'address' | 'rows' | 'cols' | 'dtype' | 'column_major' | 'major_stride_bits' | 'minor_stride_bits'
>): [number, number] {
  const elemBytes = Math.max(1, dtypeByteSize(map.dtype));
  const rows = Math.max(1, map.rows || 1);
  const cols = Math.max(1, map.cols || 1);
  if (!(map.major_stride_bits ?? 0) && !(map.minor_stride_bits ?? 0)) {
    const total = rows * cols * elemBytes;
    return [map.address, map.address + total];
  }
  const mapLike = map as MapDef;
  const corners: Array<[number, number]> = [
    [0, 0],
    [0, cols - 1],
    [rows - 1, 0],
    [rows - 1, cols - 1],
  ];
  let minOff = Number.POSITIVE_INFINITY;
  let maxEnd = 0;
  for (const [r, c] of corners) {
    const off = Math.max(0, cellByteOffset(mapLike, r, c, elemBytes));
    minOff = Math.min(minOff, off);
    maxEnd = Math.max(maxEnd, off + elemBytes);
  }
  if (!Number.isFinite(minOff) || maxEnd <= minOff) {
    return [map.address, map.address + elemBytes];
  }
  return [minOff, maxEnd];
}

const SPATIAL_BUCKET_BYTES = 4096;
const MAX_BUCKETS_PER_MAP = 256;

class SpatialMapIndex {
  private buckets = new Map<string, number[]>();
  private wideByKind = new Map<string, number[]>();

  insert(idx: number, kind: string, span: [number, number]): void {
    const startB = Math.floor(Math.max(0, span[0]) / SPATIAL_BUCKET_BYTES);
    const endB = Math.floor(Math.max(span[0], span[1] - 1) / SPATIAL_BUCKET_BYTES);
    if (endB - startB > MAX_BUCKETS_PER_MAP) {
      const list = this.wideByKind.get(kind);
      if (list) list.push(idx);
      else this.wideByKind.set(kind, [idx]);
      return;
    }
    for (let b = startB; b <= endB; b++) {
      const key = `${kind}:${b}`;
      const list = this.buckets.get(key);
      if (list) list.push(idx);
      else this.buckets.set(key, [idx]);
    }
  }

  query(kind: string, span: [number, number]): number[] {
    const startB = Math.floor(Math.max(0, span[0]) / SPATIAL_BUCKET_BYTES);
    const endB = Math.floor(Math.max(span[0], span[1] - 1) / SPATIAL_BUCKET_BYTES);
    const seen = new Set<number>();
    if (endB - startB > MAX_BUCKETS_PER_MAP) {
      const prefix = `${kind}:`;
      for (const [k, ids] of this.buckets) {
        if (k.startsWith(prefix)) {
          for (const id of ids) seen.add(id);
        }
      }
    } else {
      for (let b = startB; b <= endB; b++) {
        const ids = this.buckets.get(`${kind}:${b}`);
        if (ids) {
          for (const id of ids) seen.add(id);
        }
      }
    }
    const wide = this.wideByKind.get(kind);
    if (wide) {
      for (const id of wide) seen.add(id);
    }
    return Array.from(seen).sort((a, b) => a - b);
  }
}

function endianLabel(endian: Endian): string {
  return endian === 'little' ? 'LE' : 'BE';
}

function effectiveProvenance(ax: AxisDef): string {
  if (ax.provenance) return effectiveAxisProvenance(ax);
  if (ax.source === 'external' || ax.source === 'linked_table' || ax.source === 'linked_function') {
    return ax.address > 0 ? 'rom_backed' : 'missing';
  }
  return ax.address > 0 ? 'rom_backed' : 'fixed';
}

function isWeakProvenance(prov: string): boolean {
  return prov === 'missing' || prov === 'virtual' || prov === 'inferred' || prov === 'unsupported';
}

function shouldUpgradeAxis(existing: AxisDef | null | undefined, incoming: AxisDef | null | undefined): boolean {
  if (!incoming) return false;
  const incP = effectiveProvenance(incoming);
  if (!existing) return true;
  const exP = effectiveProvenance(existing);
  return (exP === 'missing' || exP === 'virtual' || exP === 'inferred') && (incP === 'rom_backed' || incP === 'fixed');
}

function orthogonalFlagBitmasks(a: MapDef, b: MapDef): boolean {
  if ((a.kind ?? 'table') === 'flag' && (b.kind ?? 'table') === 'flag') {
    const m1 = a.bit_mask ?? null;
    const m2 = b.bit_mask ?? null;
    if (m1 !== null && m2 !== null && m1 !== 0 && m2 !== 0 && (m1 & m2) === 0) {
      return true;
    }
  }
  return false;
}

function axisSummary(ax: AxisDef | null | undefined): string | null {
  if (!ax) return null;
  const prov = effectiveProvenance(ax);
  const tag =
    prov === 'rom_backed'
      ? 'ROM'
      : prov === 'fixed'
        ? 'Fixed'
        : prov === 'virtual'
          ? 'Virtual'
          : prov === 'inferred'
            ? 'Inferred'
            : prov === 'missing'
              ? 'Missing'
              : 'Unsupported';
  return `${tag}@0x${ax.address.toString(16).toUpperCase()}[${ax.length}]:${(ax.scaling?.unit ?? '').trim()}`;
}

function axesCompatible(a: AxisDef | null | undefined, b: AxisDef | null | undefined): boolean {
  if (!a || !b) return true;
  if (a.length !== b.length && a.length > 0 && b.length > 0) return false;
  const p1 = effectiveProvenance(a);
  const p2 = effectiveProvenance(b);
  if (isWeakProvenance(p1) || isWeakProvenance(p2)) {
    return true;
  }
  if (p1 === 'rom_backed' && p2 === 'rom_backed') {
    return a.address === b.address;
  }
  if (
    a.values &&
    b.values &&
    a.values.length > 0 &&
    a.values.length === b.values.length
  ) {
    let maxDelta = 0;
    for (let i = 0; i < a.values.length; i++) {
      maxDelta = Math.max(maxDelta, Math.abs(a.values[i] - b.values[i]));
    }
    if (maxDelta > 1e-3) return false;
  }
  return true;
}

function axesExplicitlyConflict(
  a: AxisDef | null | undefined,
  b: AxisDef | null | undefined
): boolean {
  if (!a || !b) return false;
  if (a.length !== b.length && a.length > 0 && b.length > 0) return true;
  const p1 = effectiveProvenance(a);
  const p2 = effectiveProvenance(b);
  if (isWeakProvenance(p1) || isWeakProvenance(p2)) {
    return false;
  }
  if (p1 === 'rom_backed' && p2 === 'rom_backed' && a.address !== b.address) {
    return true;
  }
  if (
    (p1 === 'rom_backed' && p2 === 'fixed' && a.address > 0) ||
    (p2 === 'rom_backed' && p1 === 'fixed' && b.address > 0)
  ) {
    return true;
  }
  if (
    a.values &&
    b.values &&
    a.values.length > 0 &&
    a.values.length === b.values.length
  ) {
    let maxDelta = 0;
    for (let i = 0; i < a.values.length; i++) {
      maxDelta = Math.max(maxDelta, Math.abs(a.values[i] - b.values[i]));
    }
    if (maxDelta > 1e-2) return true;
  }
  return false;
}

export function mapsStructurallyCompatible(a: MapDef, b: MapDef): boolean {
  return (
    (a.kind ?? 'table') === (b.kind ?? 'table') &&
    a.address === b.address &&
    Math.max(1, a.rows || 1) === Math.max(1, b.rows || 1) &&
    Math.max(1, a.cols || 1) === Math.max(1, b.cols || 1) &&
    a.dtype === b.dtype &&
    a.endian === b.endian &&
    Boolean(a.column_major) === Boolean(b.column_major) &&
    (a.major_stride_bits ?? 0) === (b.major_stride_bits ?? 0) &&
    (a.minor_stride_bits ?? 0) === (b.minor_stride_bits ?? 0) &&
    (a.bit_mask ?? null) === (b.bit_mask ?? null) &&
    axesCompatible(a.x_axis, b.x_axis) &&
    axesCompatible(a.y_axis, b.y_axis)
  );
}

function scalingConflictsBetweenAuthoritative(a: MapDef, b: MapDef): boolean {
  const eq1 = (a.scaling?.equation ?? '').trim();
  const eq2 = (b.scaling?.equation ?? '').trim();
  const u1 = (a.scaling?.unit ?? '').trim();
  const u2 = (b.scaling?.unit ?? '').trim();
  const eqDiff = Boolean(eq1 && eq2 && eq1 !== eq2);
  const unitDiff = Boolean(u1 && u2 && u1 !== u2);
  return eqDiff || unitDiff;
}

function computeFieldDiffs(a: MapDef, b: MapDef): MapFieldDiff[] {
  const diffs: MapFieldDiff[] = [];
  if (a.address !== b.address) {
    diffs.push({
      field: 'address',
      active_value: `0x${a.address.toString(16).toUpperCase()}`,
      other_value: `0x${b.address.toString(16).toUpperCase()}`,
    });
  }
  const r1 = Math.max(1, a.rows || 1);
  const c1 = Math.max(1, a.cols || 1);
  const r2 = Math.max(1, b.rows || 1);
  const c2 = Math.max(1, b.cols || 1);
  if (r1 !== r2 || c1 !== c2) {
    diffs.push({
      field: 'dimensions',
      active_value: `${r1}x${c1}`,
      other_value: `${r2}x${c2}`,
    });
  }
  if (a.dtype !== b.dtype) {
    diffs.push({
      field: 'dtype',
      active_value: a.dtype.toUpperCase(),
      other_value: b.dtype.toUpperCase(),
    });
  }
  if (a.endian !== b.endian) {
    diffs.push({
      field: 'endian',
      active_value: endianLabel(a.endian),
      other_value: endianLabel(b.endian),
    });
  }
  if (Boolean(a.column_major) !== Boolean(b.column_major)) {
    diffs.push({
      field: 'orientation',
      active_value: a.column_major ? 'column_major' : 'row_major',
      other_value: b.column_major ? 'column_major' : 'row_major',
    });
  }
  if (
    (a.major_stride_bits ?? 0) !== (b.major_stride_bits ?? 0) ||
    (a.minor_stride_bits ?? 0) !== (b.minor_stride_bits ?? 0)
  ) {
    diffs.push({
      field: 'strides',
      active_value: `${a.major_stride_bits ?? 0}/${a.minor_stride_bits ?? 0}`,
      other_value: `${b.major_stride_bits ?? 0}/${b.minor_stride_bits ?? 0}`,
    });
  }
  if ((a.bit_mask ?? null) !== (b.bit_mask ?? null)) {
    diffs.push({
      field: 'bit_mask',
      active_value:
        a.bit_mask !== null && a.bit_mask !== undefined ? `0x${a.bit_mask.toString(16).toUpperCase()}` : 'none',
      other_value:
        b.bit_mask !== null && b.bit_mask !== undefined ? `0x${b.bit_mask.toString(16).toUpperCase()}` : 'none',
    });
  }
  const axX1 = axisSummary(a.x_axis) ?? 'none';
  const axX2 = axisSummary(b.x_axis) ?? 'none';
  if (axX1 !== axX2) {
    diffs.push({ field: 'x_axis', active_value: axX1, other_value: axX2 });
  }
  const axY1 = axisSummary(a.y_axis) ?? 'none';
  const axY2 = axisSummary(b.y_axis) ?? 'none';
  if (axY1 !== axY2) {
    diffs.push({ field: 'y_axis', active_value: axY1, other_value: axY2 });
  }
  if ((a.scaling?.equation ?? '').trim() !== (b.scaling?.equation ?? '').trim()) {
    diffs.push({
      field: 'equation',
      active_value: a.scaling?.equation ?? '',
      other_value: b.scaling?.equation ?? '',
    });
  }
  if ((a.scaling?.unit ?? '').trim() !== (b.scaling?.unit ?? '').trim()) {
    diffs.push({
      field: 'unit',
      active_value: a.scaling?.unit ?? '',
      other_value: b.scaling?.unit ?? '',
    });
  }
  return diffs;
}

function resolveDefaultSourceForMap(map: MapDef): ResolvedSourceMeta {
  switch (map.origin) {
    case 'blind_v3':
      return {
        sourceId: 'blind_v3',
        sourceName: 'Blind Auto V3',
        sourceFormat: 'blind_v3',
        authoritative: false,
      };
    case 'blind_draft':
      return {
        sourceId: 'blind_draft',
        sourceName: 'Blind V3 Draft',
        sourceFormat: 'blind_draft',
        authoritative: false,
      };
    case 'blind_scan':
      return {
        sourceId: 'blind_scan',
        sourceName: 'Blind Scan',
        sourceFormat: 'blind_scan',
        authoritative: false,
      };
    case 'zero_xdf':
      return {
        sourceId: 'blind_scan',
        sourceName: 'Zero-XDF Scan',
        sourceFormat: 'zero_xdf',
        authoritative: false,
      };
    case 'diff_inferred':
      return {
        sourceId: 'diff_inferred',
        sourceName: 'Diff Inferred',
        sourceFormat: 'diff_inferred',
        authoritative: false,
      };
    case 'custom':
      return {
        sourceId: 'custom',
        sourceName: 'Custom Map',
        sourceFormat: 'custom',
        authoritative: true,
      };
    case 'definition':
      return {
        sourceId: 'definition:workbench',
        sourceName: 'Imported Definition',
        sourceFormat: 'definition',
        authoritative: true,
      };
    default: {
      const cls = classifyMapSource(map);
      if (cls === 'blind_scan') {
        return {
          sourceId: 'blind_scan',
          sourceName: 'Blind Scan',
          sourceFormat: 'blind_scan',
          authoritative: false,
        };
      }
      if (cls === 'custom') {
        return {
          sourceId: 'custom',
          sourceName: 'Custom Map',
          sourceFormat: 'custom',
          authoritative: true,
        };
      }
      return {
        sourceId: 'definition:workbench',
        sourceName: 'Definition',
        sourceFormat: 'definition',
        authoritative: true,
      };
    }
  }
}

function resolveMetaForIncoming(
  map: MapDef,
  override?: ReconcileSourceMetaInput
): ResolvedSourceMeta {
  const existingFirst = map.source_records?.[0];
  const base = existingFirst
    ? {
        sourceId: existingFirst.source_id,
        sourceName: existingFirst.source_name,
        sourceFormat: existingFirst.source_format,
        authoritative: !NON_AUTH_FORMATS.has(existingFirst.source_format) && map.origin !== 'blind_draft',
      }
    : resolveDefaultSourceForMap(map);
  return {
    sourceId: override?.sourceId?.trim() || base.sourceId,
    sourceName: override?.sourceName?.trim() || base.sourceName,
    sourceFormat: override?.sourceFormat?.trim() || base.sourceFormat,
    authoritative:
      override?.authoritative !== undefined ? override.authoritative : base.authoritative,
  };
}

function isSourceRecordAuthoritative(rec: MapSourceRecord): boolean {
  return !NON_AUTH_FORMATS.has(rec.source_format);
}

function isMapAuthoritative(map: MapDef): boolean {
  const recs = map.source_records ?? [];
  const active = recs.filter((r) => r.is_active);
  if (active.length > 0) {
    return active.some((r) =>
      r.source_format === 'kivi_json'
        ? map.origin !== 'blind_draft'
        : isSourceRecordAuthoritative(r)
    );
  }
  return (
    map.origin !== 'blind_v3' &&
    map.origin !== 'blind_draft' &&
    map.origin !== 'blind_scan' &&
    map.origin !== 'zero_xdf' &&
    map.origin !== 'diff_inferred' &&
    classifyMapSource(map) !== 'blind_scan'
  );
}

function buildSourceRecord(
  map: MapDef,
  meta: ResolvedSourceMeta,
  isActive: boolean
): MapSourceRecord {
  return {
    source_id: meta.sourceId,
    source_name: meta.sourceName,
    source_format: meta.sourceFormat,
    imported_at_ms: Date.now(),
    original_id: map.id,
    original_name: map.name,
    category: map.category,
    address: map.address,
    rows: Math.max(1, map.rows || 1),
    cols: Math.max(1, map.cols || 1),
    dtype: map.dtype,
    endian: map.endian,
    column_major: Boolean(map.column_major),
    major_stride_bits: map.major_stride_bits ?? 0,
    minor_stride_bits: map.minor_stride_bits ?? 0,
    equation: map.scaling?.equation ?? 'X',
    unit: map.scaling?.unit ?? '',
    x_axis_summary: axisSummary(map.x_axis),
    y_axis_summary: axisSummary(map.y_axis),
    is_active: isActive,
  };
}

function computeLocalCanonicalKey(map: MapDef): string {
  const kindTag = map.kind ?? 'table';
  const addrHex = Math.max(0, Math.trunc(map.address)).toString(16).padStart(6, '0');
  const endTag = map.endian === 'little' ? 'le' : 'be';
  const cm = map.column_major ? '_cm' : '';
  const mask =
    map.bit_mask !== null && map.bit_mask !== undefined ? `:m${map.bit_mask.toString(16)}` : '';
  const maj = map.major_stride_bits ? `_ms${map.major_stride_bits}` : '';
  const minr = map.minor_stride_bits ? `_ns${map.minor_stride_bits}` : '';
  return `local:${kindTag}:${addrHex}:${Math.max(1, map.rows || 1)}x${Math.max(1, map.cols || 1)}:${map.dtype}:${endTag}${cm}${maj}${minr}${mask}`;
}

function ensureUniqueMapId(
  candidate: string,
  usedIds: Set<string>,
  sourceId: string
): string {
  if (!usedIds.has(candidate)) {
    usedIds.add(candidate);
    return candidate;
  }
  const shortSrc = sourceId.replace(/[^a-zA-Z0-9]/g, '_').slice(0, 12) || 'src';
  const base = `${candidate}__${shortSrc}`;
  if (!usedIds.has(base)) {
    usedIds.add(base);
    return base;
  }
  let idx = 2;
  while (usedIds.has(`${base}_${idx}`)) idx += 1;
  const next = `${base}_${idx}`;
  usedIds.add(next);
  return next;
}

function cloneMapDef(map: MapDef): MapDef {
  return {
    ...map,
    source_records: map.source_records ? map.source_records.map((s) => ({ ...s })) : [],
    conflict_records: map.conflict_records
      ? map.conflict_records.map((c) => ({
          ...c,
          field_diffs: c.field_diffs ? c.field_diffs.map((d) => ({ ...d })) : undefined,
        }))
      : [],
    verification_stamp: map.verification_stamp
      ? {
          ...map.verification_stamp,
          stale_reasons: [...(map.verification_stamp.stale_reasons ?? [])],
          invalidated_dimensions: [
            ...(map.verification_stamp.invalidated_dimensions ?? []),
          ],
        }
      : map.verification_stamp,
  };
}

function normalizeNameStem(name: string): string {
  let s = name.trim();
  const atIdx = s.indexOf('@0x');
  if (atIdx >= 0) s = s.slice(0, atIdx);
  while (true) {
    const openIdx = s.lastIndexOf('(');
    if (openIdx < 0) break;
    const tail = s.slice(openIdx);
    if (tail.includes('0x') || (tail.endsWith(')') && tail.includes('x'))) {
      s = s.slice(0, openIdx);
    } else {
      break;
    }
  }
  const stem = s
    .toLowerCase()
    .replace(/0x[0-9a-f]+/g, ' ')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
  if (
    !stem ||
    stem === 'unknown' ||
    stem === 'scalar' ||
    stem === 'flag' ||
    stem === 'map' ||
    stem === 'table' ||
    stem === 'curve'
  ) {
    return '';
  }
  return stem;
}

/**
 * Incrementally reconciles `incoming` maps into `existing` workspace maps using
 * canonical layout compatibility, source provenance merging, and symmetric conflict tracking.
 */
export function reconcileWorkspaceMapsLocal(
  existing: MapDef[],
  incoming: MapDef[],
  sourceOverride?: ReconcileSourceMetaInput,
  mode: 'merge' | 'merge_incremental' | string = 'merge'
): LocalReconcileResult {
  const result = existing.map((m) => {
    const cloned = cloneMapDef(m);
    if (!cloned.canonical_key) {
      cloned.canonical_key = computeLocalCanonicalKey(cloned);
    }
    if (!cloned.source_records || cloned.source_records.length === 0) {
      const defMeta = resolveDefaultSourceForMap(cloned);
      cloned.source_records = [buildSourceRecord(cloned, defMeta, true)];
    }
    return cloned;
  });

  const usedIds = new Set(result.map((m) => m.id));
  const spatial = new SpatialMapIndex();
  const spans: Array<[number, number]> = result.map((m) => tableByteSpan(m));
  for (let i = 0; i < result.length; i++) {
    spatial.insert(i, result[i].kind ?? 'table', spans[i]);
  }
  const resolvedIncoming: MapDef[] = [];
  let mergedCount = 0;
  let addedCount = 0;

  for (const rawInc of incoming) {
    const inc = cloneMapDef(rawInc);
    const incMeta = resolveMetaForIncoming(inc, sourceOverride);
    const canonicalKey = inc.canonical_key ?? computeLocalCanonicalKey(inc);
    const incSpan = tableByteSpan(inc);
    const incKind = inc.kind ?? 'table';
    const indexIncomingInBatch = !incMeta.authoritative || mode === 'merge_incremental';

    let compatibleIdx: number | null = null;
    const conflictIndices: Array<{
      idx: number;
      relKind: string;
      diffs: MapFieldDiff[];
    }> = [];
    const candidateIndices = spatial.query(incKind, incSpan);

    for (const idx of candidateIndices) {
      const ex = result[idx];
      if (orthogonalFlagBitmasks(ex, inc)) {
        continue;
      }
      const sameSource = (ex.source_records ?? []).some((r) => r.source_id === incMeta.sourceId);
      const exactLayout = mapsStructurallyCompatible(ex, inc);
      const exAuth = isMapAuthoritative(ex);

      if (exactLayout) {
        if (
          !sameSource &&
          exAuth &&
          incMeta.authoritative &&
          scalingConflictsBetweenAuthoritative(ex, inc)
        ) {
          const diffs = computeFieldDiffs(ex, inc);
          conflictIndices.push({
            idx,
            relKind: 'SameMapConflictingScaling',
            diffs,
          });
        } else if (
          !(sameSource && incMeta.authoritative && mode !== 'merge_incremental') &&
          compatibleIdx === null
        ) {
          compatibleIdx = idx;
        }
        continue;
      }

      if (sameSource) {
        continue;
      }

      if (
        (ex.kind ?? 'table') === incKind &&
        ex.address === inc.address &&
        Math.max(1, ex.rows || 1) === Math.max(1, inc.rows || 1) &&
        Math.max(1, ex.cols || 1) === Math.max(1, inc.cols || 1)
      ) {
        const diffs = computeFieldDiffs(ex, inc);
        const relKind =
          axesExplicitlyConflict(ex.x_axis, inc.x_axis) ||
          axesExplicitlyConflict(ex.y_axis, inc.y_axis)
            ? 'SameAddressConflictingAxis'
            : 'SameAddressDifferentLayout';
        conflictIndices.push({ idx, relKind, diffs });
        continue;
      }

      const exSpan = spans[idx];
      if (
        (ex.kind ?? 'table') === incKind &&
        ex.address > 0 &&
        inc.address > 0 &&
        incSpan[1] > incSpan[0] &&
        exSpan[1] > exSpan[0] &&
        incSpan[0] < exSpan[1] &&
        exSpan[0] < incSpan[1]
      ) {
        const overlapLen =
          Math.min(exSpan[1], incSpan[1]) - Math.max(exSpan[0], incSpan[0]);
        const minLen = Math.max(
          1,
          Math.min(exSpan[1] - exSpan[0], incSpan[1] - incSpan[0])
        );
        const stemEx = normalizeNameStem(ex.name);
        const stemInc = normalizeNameStem(inc.name);
        const sameStem = stemEx !== '' && stemEx === stemInc;
        if (overlapLen * 2 >= minLen || sameStem) {
          const diffs = computeFieldDiffs(ex, inc);
          conflictIndices.push({
            idx,
            relKind: 'OverlappingCandidate',
            diffs,
          });
        }
      }
    }

    if (compatibleIdx !== null) {
      const target = result[compatibleIdx];
      const targetAuth = isMapAuthoritative(target);
      const incomingWins = !targetAuth && incMeta.authoritative;

      if (shouldUpgradeAxis(target.x_axis, inc.x_axis)) target.x_axis = inc.x_axis;
      if (shouldUpgradeAxis(target.y_axis, inc.y_axis)) target.y_axis = inc.y_axis;

      if (incomingWins) {
        const savedX = target.x_axis;
        const savedY = target.y_axis;
        const savedSources = (target.source_records ?? []).map((r) => ({
          ...r,
          is_active: false,
        }));
        const savedConflicts = target.conflict_records ?? [];
        const savedStamp = target.verification_stamp;
        const prevHistory = savedStamp?.history ? [...savedStamp.history] : [];
        if (savedStamp && !savedStamp.stale && savedStamp.status) {
          prevHistory.push({
            rom_revision: savedStamp.rom_revision,
            maps_revision: savedStamp.maps_revision,
            status: savedStamp.status,
            reason: savedStamp.reason ?? '',
            verified_at_ms: savedStamp.verified_at_ms,
          });
        }
        const mergedTarget: MapDef = {
          ...inc,
          id: target.id,
          x_axis: shouldUpgradeAxis(inc.x_axis, savedX) ? savedX : (inc.x_axis ?? savedX),
          y_axis: shouldUpgradeAxis(inc.y_axis, savedY) ? savedY : (inc.y_axis ?? savedY),
          canonical_key: canonicalKey,
          source_records: savedSources,
          conflict_records: savedConflicts,
          verification_stamp: savedStamp
            ? {
                ...savedStamp,
                stale: true,
                status: 'stale',
                history: prevHistory.slice(-10),
                stale_reasons: Array.from(
                  new Set([
                    ...(savedStamp.stale_reasons ?? []),
                    'active_source_superseded',
                  ])
                ),
              }
            : savedStamp,
          origin: inc.origin ?? 'definition',
        };
        result[compatibleIdx] = mergedTarget;
      } else if (!target.canonical_key) {
        target.canonical_key = canonicalKey;
      }

      const activeTarget = result[compatibleIdx];
      const recs = [...(activeTarget.source_records ?? [])];
      const existingSrcIdx = recs.findIndex((r) => r.source_id === incMeta.sourceId);
      const newRec = buildSourceRecord(
        inc,
        incMeta,
        incomingWins || (existingSrcIdx >= 0 ? recs[existingSrcIdx].is_active : false)
      );
      if (existingSrcIdx >= 0) {
        const prevSha = recs[existingSrcIdx].source_sha256;
        recs[existingSrcIdx] = {
          ...newRec,
          ...(prevSha ? { source_sha256: prevSha } : {}),
        };
      } else {
        recs.push(newRec);
      }
      recs.sort((a, b) => a.source_id.localeCompare(b.source_id));
      activeTarget.source_records = recs;

      resolvedIncoming.push(activeTarget);
      mergedCount += 1;
      continue;
    }

    inc.canonical_key = canonicalKey;
    inc.id = ensureUniqueMapId(inc.id, usedIds, incMeta.sourceId);
    if (!inc.source_records || inc.source_records.length === 0) {
      inc.source_records = [buildSourceRecord(inc, incMeta, true)];
    } else if (!inc.source_records.some((r) => r.source_id === incMeta.sourceId)) {
      inc.source_records.push(buildSourceRecord(inc, incMeta, false));
    }

    for (const c of conflictIndices) {
      if (c.diffs.length === 0) continue;
      const ex = result[c.idx];
      const exSrc =
        ex.source_records?.find((r) => r.is_active) ?? ex.source_records?.[0];
      const exSid = exSrc?.source_id ?? 'existing';
      const exSname = exSrc?.source_name ?? 'Existing Source';
      const exSfmt = exSrc?.source_format ?? 'definition';
      const cid = `conf_${ex.id}_${inc.id}`;
      const reason = `${c.relKind}: ${c.diffs.length} field(s) differ between '${exSname}' and '${incMeta.sourceName}'`;
      const reverseDiffs: MapFieldDiff[] = c.diffs.map((d) => ({
        field: d.field,
        active_value: d.other_value,
        other_value: d.active_value,
      }));
      const exConflicts = [...(ex.conflict_records ?? [])];
      if (!exConflicts.some((r) => r.other_map_id === inc.id)) {
        const recForEx: MapConflictRecord = {
          conflict_id: cid,
          other_map_id: inc.id,
          other_source_id: incMeta.sourceId,
          other_source_name: incMeta.sourceName,
          other_source_format: incMeta.sourceFormat,
          relationship_kind: c.relKind,
          field_diffs: c.diffs,
          reason,
          resolved: false,
          resolved_source_id: null,
        };
        exConflicts.push(recForEx);
        ex.conflict_records = exConflicts;
      }
      const incConflicts = [...(inc.conflict_records ?? [])];
      incConflicts.push({
        conflict_id: cid,
        other_map_id: ex.id,
        other_source_id: exSid,
        other_source_name: exSname,
        other_source_format: exSfmt,
        relationship_kind: c.relKind,
        field_diffs: reverseDiffs,
        reason,
        resolved: false,
        resolved_source_id: null,
      });
      inc.conflict_records = incConflicts;
    }

    const newIdx = result.length;
    result.push(inc);
    spans.push(incSpan);
    if (indexIncomingInBatch) {
      spatial.insert(newIdx, incKind, incSpan);
    }
    resolvedIncoming.push(inc);
    addedCount += 1;
  }

  const activeConflicts = result.filter((m) =>
    (m.conflict_records ?? []).some((c) => !c.resolved)
  ).length;

  return {
    maps: result,
    resolvedIncoming,
    mergedCount,
    addedCount,
    conflictCount: activeConflicts,
  };
}
