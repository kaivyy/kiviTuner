import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { MapDef } from '../../../types/kivi.ts';
import {
  DEFAULT_MAP_EXPLORER_FILTER_STATE,
  countActiveMapExplorerFilters,
  describeActiveMapExplorerFilters,
  filterMapsWithExplorerState,
  matchesMapExplorerStatus,
  type MapExplorerFilterState,
} from '../../../components/editor/mapExplorerFilterModel.ts';
import { buildMapDefSearchPredicate } from '../../../components/editor/searchSyntax.ts';
import {
  formatMapGeometryLabel,
  formatSourceFormatTag,
  hasUnresolvedMapConflict,
  isMapVerificationStale,
  resolveMapStatusPresentation,
} from '../../../components/common/mapStatusModel.ts';
import { useMapStore } from '../../../stores/useMapStore.ts';

function makeMap(overrides: Partial<MapDef> & Pick<MapDef, 'id' | 'name'>): MapDef {
  return {
    id: overrides.id,
    name: overrides.name,
    category: overrides.category ?? 'Fuel',
    address: overrides.address ?? 0x1000,
    rows: overrides.rows ?? 8,
    cols: overrides.cols ?? 8,
    dtype: overrides.dtype ?? 'u16',
    endian: overrides.endian ?? 'little',
    kind: overrides.kind ?? 'table',
    origin: overrides.origin ?? 'definition',
    scaling: overrides.scaling ?? { equation: 'X * 0.1', unit: 'mg', decimals: 1 },
    source_records: overrides.source_records ?? [
      {
        source_id: 'xdf:main.xdf',
        source_name: 'main.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: overrides.id,
        original_name: overrides.name,
        category: overrides.category ?? 'Fuel',
        address: overrides.address ?? 0x1000,
        rows: overrides.rows ?? 8,
        cols: overrides.cols ?? 8,
        dtype: overrides.dtype ?? 'u16',
        endian: overrides.endian ?? 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X * 0.1',
        unit: 'mg',
        is_active: true,
      },
    ],
    conflict_records: overrides.conflict_records ?? [],
    verification_stamp: overrides.verification_stamp ?? null,
    vis_level: overrides.vis_level,
    canonical_key: overrides.canonical_key,
  };
}

test('searchSyntax indexes geometric kind, source aliases, and status tokens for XDF tables', () => {
  const map2d = makeMap({ id: 'm2d', name: 'Main Fuel Target', kind: 'table', rows: 12, cols: 16 });
  const map1d = makeMap({
    id: 'm1d',
    name: 'RPM Limit Curve',
    category: 'Limiters',
    kind: 'table',
    rows: 1,
    cols: 8,
    origin: 'blind_v3',
    source_records: [
      {
        source_id: 'blind_v3',
        source_name: 'Blind V3',
        source_format: 'blind_v3',
        imported_at_ms: 1,
        original_id: 'm1d',
        original_name: 'RPM Limit Curve',
        category: 'Limiters',
        address: 0x2000,
        rows: 1,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X',
        unit: 'RPM',
        is_active: true,
      },
    ],
  });
  const map1x1 = makeMap({
    id: 'm1x1',
    name: 'Idle RPM Scalar',
    category: 'Scalars - Idle',
    kind: 'constant',
    rows: 1,
    cols: 1,
    verification_stamp: {
      rom_revision: 2,
      maps_revision: 3,
      status: 'stale',
      stale: true,
      stale_reasons: ['rom_bytes_changed'],
      invalidated_dimensions: ['PayloadInterpretation'],
      verified_at_ms: 100,
      history: [],
    },
  });

  const maps = [map2d, map1d, map1x1];

  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('kind:2d')).map((m) => m.id),
    ['m2d']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('kind:1d')).map((m) => m.id),
    ['m1d']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('kind:1x1')).map((m) => m.id),
    ['m1x1']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('cat:fuel AND kind:2d')).map((m) => m.id),
    ['m2d']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('source:defs AND -kind:1x1')).map((m) => m.id),
    ['m2d']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('source:blind')).map((m) => m.id),
    ['m1d']
  );
  assert.deepStrictEqual(
    maps.filter(buildMapDefSearchPredicate('status:stale')).map((m) => m.id),
    ['m1x1']
  );

  assert.strictEqual(formatMapGeometryLabel(map2d), '2D');
  assert.strictEqual(formatMapGeometryLabel(map1d), '1D');
  assert.strictEqual(formatMapGeometryLabel(map1x1), '1x1');
  assert.strictEqual(formatSourceFormatTag('xdf'), 'XDF');
  assert.strictEqual(formatSourceFormatTag('a2l'), 'A2L');
  assert.strictEqual(formatSourceFormatTag('blind_v3'), 'Blind V3');
});

test('resolveMapStatusPresentation enforces deterministic priority order', () => {
  const conflicted = makeMap({
    id: 'c1',
    name: 'Conflict Spark',
    verification_stamp: {
      rom_revision: 1,
      maps_revision: 1,
      status: 'smooth',
      stale: true,
      stale_reasons: ['rom_bytes_changed'],
      invalidated_dimensions: ['PayloadInterpretation'],
      verified_at_ms: 10,
      history: [],
    },
    conflict_records: [
      {
        conflict_id: 'cf-1',
        other_map_id: 'c2',
        other_source_id: 'xdf:pack_b.xdf',
        other_source_name: 'pack_b.xdf',
        other_source_format: 'xdf',
        relationship_kind: 'layout_conflict',
        reason: 'dtype differs',
        resolved: false,
        field_diffs: [{ field: 'dtype', active_value: 'u16', other_value: 'u8' }],
      },
    ],
  });
  assert.strictEqual(hasUnresolvedMapConflict(conflicted), true);
  assert.strictEqual(resolveMapStatusPresentation(conflicted, { isModified: true }).kind, 'conflict');

  const stale = makeMap({
    id: 's1',
    name: 'Stale Spark',
    verification_stamp: conflicted.verification_stamp,
  });
  assert.strictEqual(isMapVerificationStale(stale), true);
  assert.strictEqual(
    resolveMapStatusPresentation(stale, { diagStatus: 'axis_invalid' }).kind,
    'axis_invalid'
  );
  assert.strictEqual(resolveMapStatusPresentation(stale, { isModified: true }).kind, 'stale');

  const verified = makeMap({
    id: 'v1',
    name: 'Verified Fuel',
    verification_stamp: {
      rom_revision: 3,
      maps_revision: 2,
      status: 'smooth',
      stale: false,
      stale_reasons: [],
      invalidated_dimensions: [],
      verified_at_ms: 50,
      history: [],
    },
  });
  assert.strictEqual(resolveMapStatusPresentation(verified).kind, 'verified');
  assert.strictEqual(
    resolveMapStatusPresentation(verified, { isModified: true }).kind,
    'modified'
  );

  const blindDraft = makeMap({ id: 'b1', name: 'Blind Draft', origin: 'blind_v3' });
  assert.strictEqual(resolveMapStatusPresentation(blindDraft).kind, 'blind_draft');
  assert.strictEqual(
    resolveMapStatusPresentation(blindDraft, { diagStatus: 'smooth' }).kind,
    'blind_draft'
  );
  assert.strictEqual(
    resolveMapStatusPresentation(blindDraft, { confirmationOutcome: 'confirmed_match' }).kind,
    'verified'
  );
});

test('filterMapsWithExplorerState stays equivalent across Simple and Advanced modes', () => {
  const a = makeMap({ id: 'a', name: 'Fuel Main', category: 'Fuel', rows: 8, cols: 8, vis_level: 1 });
  const b = makeMap({
    id: 'b',
    name: 'Spark Blind',
    category: 'Ignition',
    rows: 1,
    cols: 8,
    origin: 'blind_v3',
    vis_level: 4,
    conflict_records: [
      {
        conflict_id: 'c-ab',
        other_map_id: 'b_alt',
        other_source_id: 'xdf:b.xdf',
        other_source_name: 'b.xdf',
        other_source_format: 'xdf',
        relationship_kind: 'scaling_conflict',
        reason: 'scaling differs',
        resolved: false,
        field_diffs: [],
      },
    ],
  });
  const c = makeMap({
    id: 'c',
    name: 'Boost Custom',
    category: 'Boost',
    rows: 1,
    cols: 1,
    origin: 'custom',
    vis_level: 2,
  });
  const maps = [a, b, c];

  const state: MapExplorerFilterState = {
    ...DEFAULT_MAP_EXPLORER_FILTER_STATE,
    query: 'Spark',
    source: 'blind_scan',
    paramType: '1d',
    visFilterMode: 'max',
    visLevelFilter: 5,
    statusFilter: 'conflicts',
    modifiedOnly: true,
    mode: 'simple',
  };

  assert.strictEqual(countActiveMapExplorerFilters(state), 5);
  assert.strictEqual(describeActiveMapExplorerFilters(state).length, 5);

  const ctx = {
    isMapModified: (m: MapDef) => m.id === 'b',
  };
  const simpleMatches = filterMapsWithExplorerState(maps, state, ctx).map((m) => m.id);
  const advMatches = filterMapsWithExplorerState(maps, { ...state, mode: 'advanced' }, ctx).map(
    (m) => m.id
  );
  assert.deepStrictEqual(simpleMatches, ['b']);
  assert.deepStrictEqual(advMatches, ['b']);
  assert.strictEqual(matchesMapExplorerStatus(b, 'issues', ctx), true);
  assert.strictEqual(matchesMapExplorerStatus(c, 'conflicts', ctx), false);
});

test('useMapStore unifies filter state and resolves map conflicts in standalone mode', async () => {
  useMapStore.getState().reset();
  const s0 = useMapStore.getState();
  assert.strictEqual(s0.explorerMode, 'simple');
  assert.strictEqual(s0.sourceFilter, 'all');
  assert.strictEqual(s0.paramTypeFilter, 'all');
  assert.strictEqual(s0.statusFilter, 'all');
  assert.strictEqual(s0.modifiedOnly, false);

  s0.setExplorerMode('advanced');
  s0.setMapFilter('kind:2d');
  s0.setSourceFilter('definition');
  s0.setParamTypeFilter('2d');
  s0.setStatusFilter('conflicts');
  s0.setModifiedOnly(true);
  s0.setVisFilter('max', 3);

  const s1 = useMapStore.getState();
  assert.strictEqual(s1.explorerMode, 'advanced');
  assert.strictEqual(s1.mapFilter, 'kind:2d');
  assert.strictEqual(s1.visFilterMode, 'max');
  assert.strictEqual(s1.visLevelFilter, 3);

  s1.resetMapFilters();
  const s2 = useMapStore.getState();
  assert.strictEqual(s2.mapFilter, '');
  assert.strictEqual(s2.sourceFilter, 'all');
  assert.strictEqual(s2.paramTypeFilter, 'all');
  assert.strictEqual(s2.statusFilter, 'all');
  assert.strictEqual(s2.modifiedOnly, false);
  assert.strictEqual(s2.visFilterMode, 'all');
  assert.strictEqual(s2.explorerMode, 'advanced');

  const packA = makeMap({
    id: 'map_a',
    name: 'Ignition Primary',
    dtype: 'u16',
    verification_stamp: {
      rom_revision: 1,
      maps_revision: 1,
      status: 'smooth',
      stale: false,
      stale_reasons: [],
      invalidated_dimensions: [],
      verified_at_ms: 10,
      history: [],
    },
    source_records: [
      {
        source_id: 'xdf:pack_a.xdf',
        source_name: 'pack_a.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: 'map_a',
        original_name: 'Ignition Primary',
        category: 'Ignition',
        address: 0x2000,
        rows: 8,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X * 0.5',
        unit: 'deg',
        is_active: true,
      },
    ],
    conflict_records: [
      {
        conflict_id: 'cf-ab',
        other_map_id: 'map_b',
        other_source_id: 'xdf:pack_b.xdf',
        other_source_name: 'pack_b.xdf',
        other_source_format: 'xdf',
        relationship_kind: 'layout_conflict',
        reason: 'dtype differs',
        resolved: false,
        field_diffs: [{ field: 'dtype', active_value: 'u16', other_value: 'u8' }],
      },
    ],
  });
  const packB = makeMap({
    id: 'map_b',
    name: 'Ignition Alt',
    dtype: 'u8',
    scaling: { equation: 'X * 0.75', unit: 'deg', decimals: 2 },
    source_records: [
      {
        source_id: 'xdf:pack_b.xdf',
        source_name: 'pack_b.xdf',
        source_format: 'xdf',
        imported_at_ms: 2,
        original_id: 'map_b',
        original_name: 'Ignition Alt',
        category: 'Ignition',
        address: 0x2000,
        rows: 8,
        cols: 8,
        dtype: 'u8',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X * 0.75',
        unit: 'deg',
        is_active: true,
      },
    ],
    conflict_records: [
      {
        conflict_id: 'cf-ba',
        other_map_id: 'map_a',
        other_source_id: 'xdf:pack_a.xdf',
        other_source_name: 'pack_a.xdf',
        other_source_format: 'xdf',
        relationship_kind: 'layout_conflict',
        reason: 'dtype differs',
        resolved: false,
        field_diffs: [{ field: 'dtype', active_value: 'u8', other_value: 'u16' }],
      },
    ],
  });

  useMapStore.setState({ maps: [packA, packB], selectedMapId: 'map_a' });
  const resolved = await useMapStore.getState().resolveMapConflict('map_a', 'xdf:pack_b.xdf', false);
  assert.strictEqual(resolved.length, 1);
  assert.strictEqual(resolved[0].id, 'map_a');
  assert.strictEqual(resolved[0].dtype, 'u8');
  assert.strictEqual(resolved[0].scaling.equation, 'X * 0.75');
  assert.strictEqual(resolved[0].conflict_records?.every((c) => c.resolved), true);
  assert.strictEqual(resolved[0].verification_stamp?.stale, true);
});

test('useMapStore.addMaps reconciles matching Blind V3 tables into existing XDF maps without creating duplicates', () => {
  useMapStore.getState().reset();
  const xdfMap = makeMap({
    id: 'xdf_fuel_target',
    name: 'Main Fuel Target',
    category: 'Fuel',
    address: 0x3000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'definition',
  });
  useMapStore.getState().setMaps([xdfMap], false);

  const blindMatch = makeMap({
    id: 'blind_v3_003000_8x8_u16_le',
    name: 'Suspected Fuel (0x003000)',
    category: 'Auto-Detected / Fuel & Injection',
    address: 0x3000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'blind_v3',
    source_records: [],
  });
  const blindExtra = makeMap({
    id: 'blind_v3_004000_6x6_u16_le',
    name: 'Boost Limit (0x004000)',
    category: 'Auto-Detected / Boost & Torque',
    address: 0x4000,
    rows: 6,
    cols: 6,
    dtype: 'u16',
    endian: 'little',
    origin: 'blind_v3',
    source_records: [],
  });

  const resolved = useMapStore.getState().addMaps([blindMatch, blindExtra]);
  assert.strictEqual(resolved[0]?.id, 'xdf_fuel_target');
  assert.strictEqual(resolved[1]?.id, 'blind_v3_004000_6x6_u16_le');

  const storedMaps = useMapStore.getState().maps;
  assert.strictEqual(storedMaps.length, 2);
  assert.strictEqual(storedMaps[0].source_records?.length, 2);
  assert.strictEqual(
    storedMaps[0].source_records?.some((r) => r.source_format === 'blind_v3'),
    true
  );
});

test('searchSyntax simple mode matches literal -40, OR, and colons while advanced supports status:verified', () => {
  const partMap = makeMap({
    id: 'm_32990',
    name: '32990-40L20 OR Idle: Target',
    category: 'Scalars',
    verification_stamp: {
      rom_revision: 1,
      maps_revision: 1,
      status: 'smooth',
      stale: false,
      stale_reasons: [],
      invalidated_dimensions: [],
      verified_at_ms: 100,
      history: [],
    },
  });
  const otherMap = makeMap({
    id: 'm_other',
    name: 'Boost Limit',
    category: 'Turbo',
  });
  const list = [partMap, otherMap];

  assert.deepStrictEqual(
    list.filter(buildMapDefSearchPredicate('-40', 'simple')).map((m) => m.id),
    ['m_32990']
  );
  assert.deepStrictEqual(
    list.filter(buildMapDefSearchPredicate('OR Idle:', 'simple')).map((m) => m.id),
    ['m_32990']
  );
  assert.deepStrictEqual(
    list.filter(buildMapDefSearchPredicate('status:verified', 'advanced')).map((m) => m.id),
    ['m_32990']
  );
});

test('useMapStore.selectMap clears stale active/base/raw matrices when selecting a map without cache', () => {
  useMapStore.getState().reset();
  const mapA = makeMap({ id: 'map_a', name: 'Fuel A' });
  const mapB = makeMap({ id: 'map_b', name: 'Spark B' });
  useMapStore.setState({
    maps: [mapA, mapB],
    romLoaded: true,
    romData: new Uint8Array(0x4000),
    selectedMapId: 'map_a',
    activeMatrix: [[1, 2]],
    engineeringMatrix: [[1, 2]],
    baseMatrix: [[0, 0]],
    rawMatrix: [[1, 2]],
  });

  useMapStore.getState().selectMap('map_b');
  const st = useMapStore.getState();
  assert.strictEqual(st.selectedMapId, 'map_b');
  assert.strictEqual(st.activeMatrix, null);
  assert.strictEqual(st.engineeringMatrix, null);
  assert.strictEqual(st.baseMatrix, null);
  assert.strictEqual(st.rawMatrix, null);
});
