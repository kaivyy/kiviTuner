import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { MapDef } from '../../types/kivi.ts';
import { reconcileWorkspaceMapsLocal } from '../../lib/workspaceReconcileLocal.ts';

function mkMap(
  overrides: Partial<MapDef> & Pick<MapDef, 'id' | 'name'>
): MapDef {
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
    source_records: overrides.source_records,
    conflict_records: overrides.conflict_records,
    x_axis: overrides.x_axis ?? null,
    y_axis: overrides.y_axis ?? null,
    bit_mask: overrides.bit_mask,
    column_major: overrides.column_major,
    major_stride_bits: overrides.major_stride_bits,
    minor_stride_bits: overrides.minor_stride_bits,
  };
}

test('reconcileWorkspaceMapsLocal merges Blind V3 into XDF without duplicate and keeps resolvedIncoming pointed to XDF', () => {
  const xdf = mkMap({
    id: 'xdf_fuel_main',
    name: 'Main Fuel Target',
    category: 'Fuel',
    address: 0x1000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'definition',
    source_records: [
      {
        source_id: 'xdf:main.xdf',
        source_name: 'main.xdf',
        source_format: 'xdf',
        original_id: 'xdf_fuel_main',
        original_name: 'Main Fuel Target',
        address: 0x1000,
        rows: 8,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        is_active: true,
      },
    ],
  });
  const blind = mkMap({
    id: 'blind_v3_001000_8x8_u16_le',
    name: 'Suspected Fuel (0x1000)',
    category: 'Auto-Detected / Fuel & Injection',
    address: 0x1000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'blind_v3',
  });

  const first = reconcileWorkspaceMapsLocal([xdf], [blind]);
  assert.equal(first.maps.length, 1);
  assert.equal(first.mergedCount, 1);
  assert.equal(first.addedCount, 0);
  assert.equal(first.maps[0].id, 'xdf_fuel_main');
  assert.equal(first.maps[0].name, 'Main Fuel Target');
  assert.equal(first.maps[0].source_records?.length, 2);
  assert.ok(
    first.maps[0].source_records?.some((s) => s.source_id === 'xdf:main.xdf' && s.is_active)
  );
  assert.ok(
    first.maps[0].source_records?.some((s) => s.source_format === 'blind_v3' && !s.is_active)
  );
  assert.equal(first.resolvedIncoming[0]?.id, 'xdf_fuel_main');

  // Re-adding the same Blind V3 table stays idempotent with zero duplicate sources or rows.
  const second = reconcileWorkspaceMapsLocal(first.maps, [blind]);
  assert.equal(second.maps.length, 1);
  assert.equal(second.maps[0].source_records?.length, 2);
});

test('reconcileWorkspaceMapsLocal keeps sequential incremental Blind V3 cards and deduplicates internal incoming repeats', () => {
  const card1 = mkMap({
    id: 'blind_v3_002000_4x4_u16_le',
    name: 'Ignition (0x2000)',
    address: 0x2000,
    rows: 4,
    cols: 4,
    origin: 'blind_v3',
  });
  const card2 = mkMap({
    id: 'blind_v3_003000_6x6_u16_le',
    name: 'Boost (0x3000)',
    address: 0x3000,
    rows: 6,
    cols: 6,
    origin: 'blind_v3',
  });
  const card1Dup = mkMap({
    id: 'different_local_id_same_geometry',
    name: 'Ignition Dup (0x2000)',
    address: 0x2000,
    rows: 4,
    cols: 4,
    origin: 'blind_v3',
  });

  const step1 = reconcileWorkspaceMapsLocal([], [card1]);
  const step2 = reconcileWorkspaceMapsLocal(step1.maps, [card2, card1Dup]);
  assert.equal(step2.maps.length, 2);
  assert.equal(step2.maps[0].id, 'blind_v3_002000_4x4_u16_le');
  assert.equal(step2.maps[1].id, 'blind_v3_003000_6x6_u16_le');
});

test('reconcileWorkspaceMapsLocal records symmetric conflicts for same-address endian mismatch and >=50% overlaps', () => {
  const xdf = mkMap({
    id: 'map_spark',
    name: 'Spark Advance',
    address: 0x1000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'definition',
  });
  const blindBe = mkMap({
    id: 'blind_spark_be',
    name: 'Spark BE',
    address: 0x1000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'big',
    origin: 'blind_v3',
  });
  const overlapCandidate = mkMap({
    id: 'blind_overlap',
    name: 'Overlap Region',
    address: 0x1020,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'blind_v3',
  });

  const afterEndian = reconcileWorkspaceMapsLocal([xdf], [blindBe]);
  assert.equal(afterEndian.maps.length, 2);
  assert.equal(afterEndian.maps[0].conflict_records?.length, 1);
  assert.equal(afterEndian.maps[1].conflict_records?.length, 1);
  assert.equal(
    afterEndian.maps[0].conflict_records?.[0].relationship_kind,
    'SameAddressDifferentLayout'
  );
  assert.equal(afterEndian.maps[0].conflict_records?.[0].other_map_id, 'blind_spark_be');
  assert.equal(afterEndian.maps[1].conflict_records?.[0].other_map_id, 'map_spark');

  const afterOverlap = reconcileWorkspaceMapsLocal([xdf], [overlapCandidate]);
  assert.equal(afterOverlap.maps.length, 2);
  assert.equal(
    afterOverlap.maps[0].conflict_records?.[0].relationship_kind,
    'OverlappingCandidate'
  );
  assert.equal(
    afterOverlap.maps[1].conflict_records?.[0].relationship_kind,
    'OverlappingCandidate'
  );
});

test('reconcileWorkspaceMapsLocal never self-conflicts overlapping maps from the same XDF source and distinguishes dtype/endian keys', () => {
  const wide = mkMap({
    id: 'xdf_wide',
    name: 'Fuel Wide',
    address: 0x1000,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    origin: 'definition',
    source_records: [
      {
        source_id: 'xdf:single.xdf',
        source_name: 'single.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: 'xdf_wide',
        original_name: 'Fuel Wide',
        category: 'Fuel',
        address: 0x1000,
        rows: 8,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X',
        unit: 'mg',
        is_active: true,
      },
    ],
  });
  const scalarInside = mkMap({
    id: 'xdf_scalar_inside',
    name: 'Idle Scalar',
    address: 0x1004,
    rows: 1,
    cols: 1,
    kind: 'constant',
    dtype: 'u16',
    endian: 'big',
    origin: 'definition',
    source_records: [
      {
        source_id: 'xdf:single.xdf',
        source_name: 'single.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: 'xdf_scalar_inside',
        original_name: 'Idle Scalar',
        category: 'Fuel',
        address: 0x1004,
        rows: 1,
        cols: 1,
        dtype: 'u16',
        endian: 'big',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X',
        unit: 'mg',
        is_active: true,
      },
    ],
  });

  const singleRes = reconcileWorkspaceMapsLocal([wide], [scalarInside]);
  assert.equal(singleRes.maps.length, 2);
  assert.equal(singleRes.maps[0].conflict_records?.length ?? 0, 0);
  assert.equal(singleRes.maps[1].conflict_records?.length ?? 0, 0);
  assert.notEqual(singleRes.maps[0].canonical_key, singleRes.maps[1].canonical_key);

  // Orthogonal XDFFLAG bitmasks on the same byte from two distinct XDF sources must not conflict
  const flagA = mkMap({
    id: 'flag_a',
    name: 'Flag Bit 0',
    address: 0x2000,
    rows: 1,
    cols: 1,
    kind: 'flag',
    dtype: 'u8',
    bit_mask: 0x01,
    source_records: [
      {
        source_id: 'xdf:pack_a.xdf',
        source_name: 'pack_a.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: 'flag_a',
        original_name: 'Flag Bit 0',
        category: 'Flags',
        address: 0x2000,
        rows: 1,
        cols: 1,
        dtype: 'u8',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X',
        unit: '',
        is_active: true,
      },
    ],
  });
  const flagB = mkMap({
    id: 'flag_b',
    name: 'Flag Bit 1',
    address: 0x2000,
    rows: 1,
    cols: 1,
    kind: 'flag',
    dtype: 'u8',
    bit_mask: 0x02,
    source_records: [
      {
        source_id: 'xdf:pack_b.xdf',
        source_name: 'pack_b.xdf',
        source_format: 'xdf',
        imported_at_ms: 1,
        original_id: 'flag_b',
        original_name: 'Flag Bit 1',
        category: 'Flags',
        address: 0x2000,
        rows: 1,
        cols: 1,
        dtype: 'u8',
        endian: 'little',
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        equation: 'X',
        unit: '',
        is_active: true,
      },
    ],
  });

  const flagRes = reconcileWorkspaceMapsLocal([flagA], [flagB]);
  assert.equal(flagRes.maps.length, 2);
  assert.equal(flagRes.maps[0].conflict_records?.length ?? 0, 0);
  assert.equal(flagRes.maps[1].conflict_records?.length ?? 0, 0);
});
