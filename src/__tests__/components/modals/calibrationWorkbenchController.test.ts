import test from 'node:test';
import assert from 'node:assert/strict';
import {
  a2lEntryToMapDef,
  blindTableToMapDef,
  damosEntryToMapDef,
  filterCleanBlindEntriesForWorkspace,
  formatBlindHexAddress,
  normalizeBlindCategoryName,
  parseAddressInput,
  runAutoDetectChecksums,
  runBlindAutoScanWithV3AndConfirmation,
  runBlindV2WithClassification,
  STALE_BLIND_SCAN_MSG,
  runFactorOffsetSolve,
  runImportA2l,
  runImportDamos,
  runImportXdfFull,
  runRegionInterpolation,
  runRepairChecksum,
  runSelectionEdit,
  runSimilaritySearch,
  runXdfPatchToggle,
} from '../../../components/modals/calibrationWorkbenchController.ts';
import type { BlindTable, MapClassification } from '../../../lib/workbenchBridge.ts';

const sampleTable: BlindTable = {
  address: 0x4200,
  rows: 8,
  cols: 12,
  cell_bits: 16,
  little_endian: true,
  major_stride_bits: 0,
  minor_stride_bits: 0,
  raw_min: 100,
  raw_max: 3200,
  matrix: [[100]],
  x_axis: { address: 0x4100, points: 12, is_16bit: true, little_endian: true, values: [1000] },
  y_axis: null,
  suggested_scaling: {
    equation: 'X*0.001',
    unit: 'ms',
    decimals: 3,
    rationale: 'range match',
  },
  label: 'Blind_8x12_0x4200',
};

const sampleCls: MapClassification = {
  rule_id: 'fuel_pulse_16bit',
  group_name: 'Fuel',
  role_name: 'Suspected Fuel / Injection Map',
  category: 'Fuel & Injection',
  unit: 'ms',
  equation: 'X*0.001',
  factor: 0.001,
  offset: 0,
  decimals: 3,
  min_region: 'TopLeft',
  max_region: 'BottomRight',
  is_proposal: true,
  rationale: '16-bit surface',
};

test('parseAddressInput accepts hex and decimal integers cleanly', () => {
  assert.equal(parseAddressInput('0x80000'), 0x80000);
  assert.equal(parseAddressInput('16384'), 16384);
  assert.equal(parseAddressInput(''), null);
  assert.equal(parseAddressInput('-5'), null);
  assert.equal(parseAddressInput('0xZZ'), null);
});

test('runBlindV2WithClassification validates ROM, distinguishes no-backend, and pairs classifier hints', async () => {
  const noRom = await runBlindV2WithClassification(null, {
    includeCurves: true,
    include8bit: true,
    include32bit: true,
    maxTables: 64,
  });
  assert.equal(noRom.kind, 'error');

  const noBackend = await runBlindV2WithClassification(
    new Uint8Array(64),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 64 },
    async () => null
  );
  assert.equal(noBackend.kind, 'no-backend');

  const ok = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 64 },
    async () => [sampleTable],
    async () => [sampleCls]
  );
  assert.equal(ok.kind, 'ok');
  if (ok.kind === 'ok') {
    assert.equal(ok.data.length, 1);
    const mapDef = blindTableToMapDef(ok.data[0], 0);
    assert.equal(mapDef.address, 0x4200);
    assert.equal(mapDef.dtype, 'u16');
    assert.equal(mapDef.endian, 'little');
    assert.equal(mapDef.origin, 'blind_scan');
    assert.equal(mapDef.category, 'Auto-Detected / Fuel & Injection');
    assert.match(mapDef.name, /Suspected Fuel/);
  }

  let forwardedLimit: number | undefined = -1;
  const uncapped = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: undefined },
    async (_rom, _curves, _b8, _b32, maxTables) => {
      forwardedLimit = maxTables;
      return [sampleTable];
    },
    async () => [sampleCls]
  );
  assert.equal(uncapped.kind, 'ok');
  assert.equal(forwardedLimit, undefined);

  const highCustom = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 7500 },
    async (_rom, _curves, _b8, _b32, maxTables) => {
      forwardedLimit = maxTables;
      return [sampleTable];
    },
    async () => [sampleCls]
  );
  assert.equal(highCustom.kind, 'ok');
  assert.equal(forwardedLimit, 7500);
});

test('definition importers apply base offset cleanly and surface errors on blank text', async () => {
  const emptyA2l = await runImportA2l('   ');
  assert.equal(emptyA2l.kind, 'error');

  const a2lMap = a2lEntryToMapDef(
    {
      name: 'kfzw',
      description: 'spark',
      kind: 'MAP',
      address: 0x812000,
      rows: 12,
      cols: 16,
      record_layout: 'Map_U16',
      conversion: 'CONV_1',
      unit: 'deg',
    },
    0x800000
  );
  assert.equal(a2lMap.address, 0x12000);
  assert.equal(a2lMap.scaling.unit, 'deg');

  const damosMap = damosEntryToMapDef(
    {
      source: 'SPZ_TYPE_1',
      name: 'FUEL_BASE',
      description: '',
      address: 0x42000,
      rows: 16,
      cols: 16,
      elem_bytes: 2,
      is_signed: true,
      is_2d_map: true,
      is_1d_curve: false,
    },
    0x40000
  );
  assert.equal(damosMap.address, 0x2000);
  assert.equal(damosMap.dtype, 'i16');

  const noBackendDamos = await runImportDamos('ECU TEST', async () => null);
  assert.equal(noBackendDamos.kind, 'no-backend');

  const okXdf = await runImportXdfFull('<XDFFORMAT/>', async () => ({
    maps: [],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
  }));
  assert.equal(okXdf.kind, 'ok');
});

test('similarity search requires target ROM only in cross-rom mode', async () => {
  const rom = new Uint8Array(128);
  const spec = {
    address: 0x10,
    rows: 4,
    cols: 4,
    cell_bits: 16,
    little_endian: true,
    is_signed: false,
  };
  const opts = {
    min_pearson_r: 0.9,
    max_nrmse: 0.2,
    max_rel_diff: null,
    stride_bytes: 0,
    exclude_overlapping_source: true,
    max_results: 32,
  };

  const missingTarget = await runSimilaritySearch('cross-rom', rom, null, spec, opts);
  assert.equal(missingTarget.kind, 'error');

  const inRomOk = await runSimilaritySearch('in-rom', rom, null, spec, opts, async () => [
    {
      address: 0x40,
      rows: 4,
      cols: 4,
      cell_bits: 16,
      little_endian: true,
      pearson_r: 0.99,
      nrmse: 0.01,
      mean_abs_diff: 2,
      max_rel_diff: 0.02,
      is_exact_copy: false,
    },
  ]);
  assert.equal(inRomOk.kind, 'ok');
  if (inRomOk.kind === 'ok') assert.equal(inRomOk.data[0].address, 0x40);
});

test('checksum detect, repair (Keep-CRC), patch toggle, matrix edit, interp, and solver validate and delegate', async () => {
  const rom = new Uint8Array(64);
  const detected = await runAutoDetectChecksums(rom, async () => []);
  assert.equal(detected.kind, 'ok');

  const repaired = await runRepairChecksum(rom, 'bosch_mg1', 'CompensateKeepCrc', async () => ({
    rom: Array.from(rom),
    match_info: {
      algorithm_id: 'bosch_mg1',
      algorithm_name: 'Bosch MG1',
      status: 'confirmed',
      notes: 'GF(2) keep-CRC ok',
      supports_keep_crc_mode: true,
      blocks: [],
      all_ok: true,
    },
  }));
  assert.equal(repaired.kind, 'ok');

  const patchErr = await runXdfPatchToggle(
    null,
    { id: '1', name: 'EWS', category: 'Immo', description: '', entries: [] },
    false
  );
  assert.equal(patchErr.kind, 'error');

  const noMatrix = await runSelectionEdit(
    null,
    { row_start: 0, row_end: 0, col_start: 0, col_end: 0 },
    { AddDelta: 1 }
  );
  assert.equal(noMatrix.kind, 'error');

  const interpOk = await runRegionInterpolation(
    [[1, 2], [3, 4]],
    { row_start: 0, row_end: 1, col_start: 0, col_end: 1 },
    { mode: 'Linear', axes: 'AllFourSides', allow_extrapolation: false, fallback_all_sides: true },
    async (m) => ({
      matrix: m,
      applied_mode: 'Linear',
      applied_axes: 'AllFourSides',
      used_extrapolation: false,
    })
  );
  assert.equal(interpOk.kind, 'ok');

  const nanSolver = await runFactorOffsetSolve([Number.NaN, 0], [100, 1], null, false);
  assert.equal(nanSolver.kind, 'error');

  const okSolver = await runFactorOffsetSolve([0, 0], [100, 10], null, false, async () => ({
    factor: 0.1,
    offset: 0,
    reciprocal: false,
    reciprocal_num: 0,
    reciprocal_den_offset: 0,
    equation: 'X*0.1',
  }));
  assert.equal(okSolver.kind, 'ok');
});

test('blindTableToMapDef maps signed, float32, and 1D curves cleanly', () => {
  const f32Curve = blindTableToMapDef(
    {
      table: {
        ...sampleTable,
        rows: 1,
        cols: 8,
        cell_bits: 32,
        is_float: true,
        is_signed: true,
        is_curve: true,
        detector_source: 'curve_v2',
      },
      classification: null,
    },
    0
  );
  assert.equal(f32Curve.dtype, 'f32');
  assert.equal(f32Curve.origin, 'blind_scan');
  assert.equal(f32Curve.category, 'Auto-Detected / Unclassified / 1D Curves');
  assert.equal(f32Curve.name, '8-pt F32 Curve (0x004200)');

  const signed16 = blindTableToMapDef(
    {
      table: {
        ...sampleTable,
        cell_bits: 16,
        is_signed: true,
        is_curve: false,
      },
      classification: null,
    },
    1
  );
  assert.equal(signed16.dtype, 'i16');
  assert.equal(signed16.origin, 'blind_scan');
  assert.equal(signed16.category, 'Auto-Detected / Unclassified / 2D Tables');
  assert.equal(signed16.name, '8x12 I16 Map (0x004200)');

  const unsigned32 = blindTableToMapDef(
    {
      table: {
        ...sampleTable,
        cell_bits: 32,
        is_signed: false,
        is_float: false,
      },
      classification: null,
    },
    2
  );
  assert.equal(unsigned32.dtype, 'u32');
});

test('blindTableToMapDef applies inferred axis scaling/values and places flat maps in Unused & Flat', () => {
  const scaled = blindTableToMapDef(
    {
      table: {
        ...sampleTable,
        x_axis: {
          address: 0x2000,
          points: 3,
          is_16bit: true,
          little_endian: true,
          values: [5632, 6400, 7680],
          suggested_name: 'RPM',
          suggested_unit: 'RPM',
          suggested_equation: 'X/2.56',
          suggested_decimals: 0,
          suggested_values: [2200, 2500, 3000],
        },
        y_axis: {
          address: 0x2100,
          points: 2,
          is_16bit: true,
          little_endian: true,
          values: [21623, 45211],
          suggested_name: 'IAP',
          suggested_unit: 'kPa',
          suggested_equation: '(X-7862)/393.14',
          suggested_decimals: 1,
          suggested_values: [35.0, 95.0],
        },
      },
      classification: sampleCls,
    },
    0
  );
  assert.equal(scaled.x_axis?.scaling?.equation, 'X/2.56');
  assert.equal(scaled.x_axis?.scaling?.unit, 'RPM');
  assert.deepEqual(scaled.x_axis?.values, [2200, 2500, 3000]);
  assert.equal(scaled.y_axis?.scaling?.equation, '(X-7862)/393.14');
  assert.equal(scaled.y_axis?.scaling?.unit, 'kPa');
  assert.deepEqual(scaled.y_axis?.values, [35.0, 95.0]);

  const flat = blindTableToMapDef(
    {
      table: {
        ...sampleTable,
        is_flat: true,
        raw_min: 4096,
        raw_max: 4096,
      },
      classification: null,
    },
    1
  );
  assert.equal(flat.category, 'Auto-Detected / Unused & Flat');
});

test('damosEntryToMapDef honors endian and column_major with clean defaults', () => {
  const bigCol = damosEntryToMapDef(
    {
      source: 'spz',
      name: 'KF_BIG',
      description: 'Big endian col-major',
      address: 0x10200,
      rows: 4,
      cols: 6,
      elem_bytes: 2,
      is_signed: true,
      endian: 'big',
      column_major: true,
      is_2d_map: true,
      is_1d_curve: false,
      equation: 'X * 0.1',
      unit: 'deg',
    },
    0x10000
  );
  assert.equal(bigCol.address, 0x200);
  assert.equal(bigCol.dtype, 'i16');
  assert.equal(bigCol.endian, 'big');
  assert.equal(bigCol.column_major, true);

  const defLt = damosEntryToMapDef({
    source: 'spz',
    name: 'KL_DEFAULT',
    description: 'Default endian/layout',
    address: 0x300,
    rows: 1,
    cols: 8,
    elem_bytes: 1,
    is_signed: false,
    is_2d_map: false,
    is_1d_curve: true,
  });
  assert.equal(defLt.dtype, 'u8');
  assert.equal(defLt.endian, 'little');
  assert.equal(defLt.column_major, false);
});

test('runBlindV2WithClassification aborts before classify and rejects stale results when ROM epoch mutates mid-flight', async () => {
  let revision = 1;
  let classifyCalls = 0;

  const staleAfterDiscover = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 64 },
    async () => {
      revision = 2;
      return [sampleTable];
    },
    async () => {
      classifyCalls++;
      return [sampleCls];
    },
    true,
    () => revision === 1
  );
  assert.equal(classifyCalls, 0);
  assert.deepEqual(staleAfterDiscover, { kind: 'error', message: STALE_BLIND_SCAN_MSG });

  revision = 10;
  const staleAfterClassify = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 64 },
    async () => [sampleTable],
    async () => {
      revision = 11;
      return [sampleCls];
    },
    true,
    () => revision === 10
  );
  assert.deepEqual(staleAfterClassify, { kind: 'error', message: STALE_BLIND_SCAN_MSG });

  const currentOk = await runBlindV2WithClassification(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 64 },
    async () => [sampleTable],
    async () => [sampleCls],
    true,
    () => revision === 11
  );
  assert.equal(currentOk.kind, 'ok');
});

test('runBlindAutoScanWithV3AndConfirmation preserves per-map confirmation reports and guards stale V3 scans', async () => {
  const confirmationStub = {
    map_id: 'blind-0x4200',
    map_name: 'Fuel',
    address: 0x4200,
    outcome: 'probable' as const,
    decision_rule_id: 'M2',
    rationale: 'Supported by XREF',
    source_tier: 'tier_a_rom_native',
    direct_rom_address_sources: 1,
    xref_evidence: null,
    confidence_profile: {
      target_kind: 'map',
      target_key: 'blind-0x4200',
      dimensions: {},
    },
    evidence_records: [],
  };

  const makeReport = (isStale: boolean, tables: Array<{ table: BlindTable; classification: MapClassification | null; confirmation: typeof confirmationStub | null }>) => ({
    rom_revision: 1,
    is_stale: isStale,
    checksum_summary: {
      oem_reports: [],
      sweep_matches: [],
      rsa_tprot_warning: false,
      tprot_zones: [],
      status_label: 'None',
    },
    core: {
      priors: {
        arch: 'm68k',
        inferred_flash_base: 0,
        code_xref_count: 1,
        is_bike: true,
        prefer_little_endian: false,
        preferred_include_8bit: true,
        preferred_include_32bit: false,
        preferred_shapes: [],
        fingerprint: {
          manufacturer: 'Honda',
          family: 'Keihin',
          variant: null,
          cal_ids: [],
          hw_numbers: [],
          sw_numbers: [],
          part_numbers: [],
          confidence: 0.9,
          evidence: [],
        },
      },
      tables: tables as never,
      classified_count: tables.length,
      limiters: [],
      dtc_tables: [],
      rulepack: {
        total_groups: 1,
        total_rules: 1,
        bundled_v3_rules: 1,
        custom_rules: 0,
        starter_rules: 0,
        group_names: ['honda'],
      },
    },
  });

  const okRes = await runBlindAutoScanWithV3AndConfirmation(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true, maxTables: 100 },
    async () =>
      makeReport(false, [
        {
          table: sampleTable,
          classification: sampleCls,
          confirmation: confirmationStub,
        },
      ]),
    async () => [sampleTable],
    async () => [sampleCls],
    true,
    () => true
  );
  assert.equal(okRes.kind, 'ok');
  if (okRes.kind === 'ok') {
    assert.equal(okRes.data.length, 1);
    assert.equal(okRes.data[0].confirmation?.outcome, 'probable');
  }

  const staleRes = await runBlindAutoScanWithV3AndConfirmation(
    new Uint8Array(256),
    { includeCurves: true, include8bit: true, include32bit: true },
    async () => makeReport(true, []),
    async () => [sampleTable],
    async () => [sampleCls],
    true,
    () => true
  );
  assert.deepEqual(staleRes, { kind: 'error', message: STALE_BLIND_SCAN_MSG });
});

test('filterCleanBlindEntriesForWorkspace drops flat/contradicted/conflict/bitfield and routes GenericFallback into Suspected', () => {
  const genericFuel = {
    table: sampleTable,
    classification: { ...sampleCls, specificity_tier: 'generic_fallback' as const },
  };
  const flatEntry = { table: { ...sampleTable, address: 0x4500, is_flat: true }, classification: null };
  const conflictEntry = {
    table: { ...sampleTable, address: 0x4600 },
    classification: { ...sampleCls, status: 'conflict' as const },
  };
  const bitfieldEntry = {
    table: { ...sampleTable, address: 0x4700 },
    classification: { ...sampleCls, rule_id: 'M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD' },
  };
  const contradictedEntry = {
    table: { ...sampleTable, address: 0x4800 },
    classification: sampleCls,
    confirmation: { ...genericFuel, outcome: 'contradicted' as const } as never,
  };

  const kept = filterCleanBlindEntriesForWorkspace([
    genericFuel,
    flatEntry,
    conflictEntry,
    bitfieldEntry,
    contradictedEntry,
  ]);
  assert.equal(kept.length, 1);
  const mapped = blindTableToMapDef(kept[0], 0);
  assert.equal(mapped.category, 'Auto-Detected / Suspected / Fuel & Injection');
  assert.match(mapped.name, /\(0x004200\)/);

  assert.equal(normalizeBlindCategoryName('Curves & Compensation'), 'Curves & Compensation');
  assert.equal(normalizeBlindCategoryName('Valvetrain & Exhaust'), 'Valvetrain & Exhaust');
  assert.equal(normalizeBlindCategoryName('Engine Calibration'), 'Engine Calibration');
  assert.equal(normalizeBlindCategoryName('VE / Volumetric'), 'Airflow & Load');
  assert.equal(formatBlindHexAddress(0x1a40), '001A40');

  // Unaccepted entry must stay under Unclassified even when normalized_label has raw V3 group
  const unacceptedV3 = {
    table: { ...sampleTable, address: 0x1a40, is_curve: false },
    classification: null,
    normalized_label: {
      folder_group: 'Auto-Detected / 2D Tables (16-bit)',
      normalized_display_name: '8x12 U16 Map (0x001A40)',
    },
  };
  assert.equal(
    blindTableToMapDef(unacceptedV3, 0).category,
    'Auto-Detected / Unclassified / 2D Tables'
  );

  // Relationship suppression keeps higher-ranked winner and drops inferior overlapping sibling
  const winner = {
    table: { ...sampleTable, address: 0x5000, quality_score: 50 },
    classification: sampleCls,
    canonical_identity: { canonical_key: 'k_win' },
  };
  const loser = {
    table: { ...sampleTable, address: 0x5004, rows: 4, cols: 6, quality_score: 5 },
    classification: { ...sampleCls, specificity_tier: 'generic_fallback' as const },
    canonical_identity: { canonical_key: 'k_lose' },
  };
  const deduped = filterCleanBlindEntriesForWorkspace([loser, winner], [
    {
      left_key: 'k_lose',
      right_key: 'k_win',
      relationship: 'OVERLAPPING_CANDIDATE',
    },
  ]);
  assert.deepEqual(
    deduped.map((e) => e.canonical_identity?.canonical_key),
    ['k_win']
  );
});

test('dedup ranks accepted generic above non-accepted family-tier identically to Rust entry_rank_key', () => {
  // The Rust `entry_rank_key` grants `not_generic` only to accepted rules.
  // If TS ever grants it to a conflict/ambiguous family-tier rule, the two
  // merge paths keep different twins and Map Explorer contents diverge.
  const acceptedGeneric = {
    table: { ...sampleTable, address: 0x9000, rows: 8, cols: 8, quality_score: 10 },
    classification: { ...sampleCls, status: 'matched' as const, specificity_tier: 'generic_fallback' as const },
    canonical_identity: { canonical_key: 'k_generic' },
  };
  const ambiguousFamily = {
    table: { ...sampleTable, address: 0x9004, rows: 8, cols: 8, quality_score: 10 },
    classification: { ...sampleCls, status: 'ambiguous' as const, specificity_tier: 'ecu_family' as const },
    canonical_identity: { canonical_key: 'k_family' },
  };

  const kept = filterCleanBlindEntriesForWorkspace([ambiguousFamily, acceptedGeneric], [
    { left_key: 'k_family', right_key: 'k_generic', relationship: 'OVERLAPPING_CANDIDATE' },
  ]);

  // accepted (rank field #2 = 1) must beat ambiguous (field #2 = 0)
  assert.deepEqual(
    kept.map((e) => e.canonical_identity?.canonical_key),
    ['k_generic']
  );

  // Exact duplicates sharing one canonical key must collapse to a single winner
  // both with and without an explicit self-edge in `relationships`.
  const dupWeak = {
    table: { ...sampleTable, address: 0x9100, rows: 8, cols: 8, quality_score: 0.5 },
    classification: { ...sampleCls, status: 'matched' as const, specificity_tier: 'generic_fallback' as const },
    canonical_identity: { canonical_key: 'k_dup' },
  };
  const dupStrong = {
    table: { ...sampleTable, address: 0x9100, rows: 8, cols: 8, quality_score: 0.9 },
    classification: { ...sampleCls, status: 'matched' as const, specificity_tier: 'ecu_family' as const },
    canonical_identity: { canonical_key: 'k_dup' },
  };
  const keptDupWithEdge = filterCleanBlindEntriesForWorkspace([dupWeak, dupStrong], [
    { left_key: 'k_dup', right_key: 'k_dup', relationship: 'EXACT_DUPLICATE' },
  ]);
  assert.equal(keptDupWithEdge.length, 1);
  assert.equal(keptDupWithEdge[0], dupStrong);

  const keptDupNoRel = filterCleanBlindEntriesForWorkspace([dupWeak, dupStrong], []);
  assert.equal(keptDupNoRel.length, 1);
  assert.equal(keptDupNoRel[0], dupStrong);

  // Quality truncation parity (`Math.trunc` matches Rust `as u64`): 0.8759 and 0.8751
  // both truncate to 875, so earlier index wins tiebreak identically to Rust.
  const firstTrunc = {
    table: { ...sampleTable, address: 0x9200, rows: 8, cols: 8, quality_score: 0.8751 },
    classification: sampleCls,
    canonical_identity: { canonical_key: 'k_t1' },
  };
  const secondTrunc = {
    table: { ...sampleTable, address: 0x9204, rows: 8, cols: 8, quality_score: 0.8759 },
    classification: sampleCls,
    canonical_identity: { canonical_key: 'k_t2' },
  };
  const keptTrunc = filterCleanBlindEntriesForWorkspace([firstTrunc, secondTrunc], [
    { left_key: 'k_t1', right_key: 'k_t2', relationship: 'OVERLAPPING_CANDIDATE' },
  ]);
  assert.deepEqual(
    keptTrunc.map((e) => e.canonical_identity?.canonical_key),
    ['k_t1']
  );
});
