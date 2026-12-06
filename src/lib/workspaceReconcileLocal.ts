import { classifyMapSource } from '../components/editor/mapTreeModel.ts';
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
  const colMajor = Boolean(map.column_major);
  const minorBits = map.minor_stride_bits ?? 0;
  const majorBits = map.major_stride_bits ?? 0;
  const minorStep =
    minorBits !== 0 ? Math.floor(Math.abs(minorBits) / 8) : elemBytes;
  const majorStep =
    majorBits !== 0
      ? Math.floor(Math.abs(majorBits) / 8)
      : (colMajor ? rows : cols) * minorStep;
  const majorCnt = colMajor ? cols : rows;
  const minorCnt = colMajor ? rows : cols;
  const total =
    Math.max(0, majorCnt - 1) * majorStep +
    Math.max(0, minorCnt - 1) * minorStep +
    elemBytes;
  return [map.address, map.address + total];
}

function endianLabel(endian: Endian): string {
  return endian === 'little' ? 'LE' : 'BE';
}

function effectiveProvenance(ax: AxisDef): string {
  if (ax.provenance) return ax.provenance;
  if (ax.source === 'external' || ax.source === 'linked_table' || ax.source === 'linked_function') {
    return ax.address > 0 ? 'rom_backed' : 'missing';
  }
  return 'fixed';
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
        sourceFormat: 'kivi_json',
        authoritative: false,
      };
    case 'blind_scan':
    case 'zero_xdf':
      return {
        sourceId: 'blind_scan',
        sourceName: 'Blind Scan',
        sourceFormat: 'blind_scan',
        authoritative: false,
      };
    case 'custom':
    case 'diff_inferred':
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
  return `local:${kindTag}:${addrHex}:${Math.max(1, map.rows || 1)}x${Math.max(1, map.cols || 1)}:${map.dtype}:${endTag}${cm}`;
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
  return name
    .toLowerCase()
    .replace(/0x[0-9a-f]+/g, ' ')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

/**
 * Incrementally reconciles `incoming` maps into `existing` workspace maps using
 * canonical layout compatibility, source provenance merging, and symmetric conflict tracking.
 */
export function reconcileWorkspaceMapsLocal(
  existing: MapDef[],
  incoming: MapDef[],
  sourceOverride?: ReconcileSourceMetaInput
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
  const resolvedIncoming: MapDef[] = [];
  let mergedCount = 0;
  let addedCount = 0;
  let conflictCount = 0;

  for (const rawInc of incoming) {
    const inc = cloneMapDef(rawInc);
    const incMeta = resolveMetaForIncoming(inc, sourceOverride);
    const canonicalKey = inc.canonical_key ?? computeLocalCanonicalKey(inc);
    const incSpan = tableByteSpan(inc);

    let compatibleIdx: number | null = null;
    const conflictIndices: Array<{
      idx: number;
      relKind: string;
      diffs: MapFieldDiff[];
    }> = [];

    for (let idx = 0; idx < result.length; idx++) {
      const ex = result[idx];
      const exactLayout = mapsStructurallyCompatible(ex, inc);
      const exAuth = isMapAuthoritative(ex);

      if (exactLayout) {
        if (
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
        } else if (compatibleIdx === null) {
          compatibleIdx = idx;
        }
        continue;
      }

      if (
        (ex.kind ?? 'table') === (inc.kind ?? 'table') &&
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

      const exSpan = tableByteSpan(ex);
      if (
        (ex.kind ?? 'table') === (inc.kind ?? 'table') &&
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
        const diffs = computeFieldDiffs(ex, inc);
        const sameStem =
          normalizeNameStem(ex.name) !== '' &&
          normalizeNameStem(ex.name) === normalizeNameStem(inc.name);
        if (overlapLen * 2 >= minLen || sameStem) {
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

      if (!target.x_axis && inc.x_axis) target.x_axis = inc.x_axis;
      if (!target.y_axis && inc.y_axis) target.y_axis = inc.y_axis;

      if (incomingWins) {
        const savedX = target.x_axis;
        const savedY = target.y_axis;
        const savedSources = (target.source_records ?? []).map((r) => ({
          ...r,
          is_active: false,
        }));
        const savedConflicts = target.conflict_records ?? [];
        const savedStamp = target.verification_stamp;
        const mergedTarget: MapDef = {
          ...inc,
          id: target.id,
          x_axis: inc.x_axis ?? savedX,
          y_axis: inc.y_axis ?? savedY,
          canonical_key: canonicalKey,
          source_records: savedSources,
          conflict_records: savedConflicts,
          verification_stamp: savedStamp
            ? {
                ...savedStamp,
                stale: true,
                status: 'stale',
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
      conflictCount += 1;
    }

    result.push(inc);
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
    conflictCount: Math.max(conflictCount, activeConflicts),
  };
}
