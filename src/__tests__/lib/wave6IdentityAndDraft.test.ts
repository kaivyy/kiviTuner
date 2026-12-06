import assert from 'node:assert/strict';
import test from 'node:test';
import {
  applyBlindReviewToConfirmation,
  blindCandidateRowKey,
  resolveStoreRomShaCandidates,
} from '../../lib/blindReviewModel.ts';
import { classifyMapSource, countMapsBySource } from '../../components/editor/mapTreeModel.ts';
import {
  exportDefinitions,
  extractKiviJsonMaps,
} from '../../lib/exportHelpers.ts';
import { parseXdfFull } from '../../lib/xdfParser.ts';
import {
  bridgeImportFilesBatchSmart,
  sniffFileKindLocal,
} from '../../lib/smartImport.ts';
import { blindExportToDownloadSpec } from '../../lib/bridge/scannerV3Bridge.ts';
import {
  formatMaturityBadge,
  summarizeCandidateRelationships,
} from '../../components/workspace/blindDraftWorkflowModel.ts';
import { blindTableToMapDef } from '../../components/modals/calibrationWorkbenchController.ts';
import type { MapDef } from '../../types/kivi.ts';
import type { MapConfirmationReport } from '../../lib/confidenceProvenanceContract.ts';

test('Wave 2: blindCandidateRowKey produces order-independent unique React keys across duplicates', () => {
  const seen = new Map<string, number>();
  const rowMajor = {
    address: 0x4000,
    rows: 8,
    cols: 8,
    cell_bits: 16,
    little_endian: true,
    is_signed: false,
    is_float: false,
    is_column_major: false,
    detector_id: 'denso',
  };
  const colMajorSameAddr = {
    ...rowMajor,
    is_column_major: true,
  };
  const k1 = blindCandidateRowKey(rowMajor, seen);
  const k2 = blindCandidateRowKey(colMajorSameAddr, seen);
  const k3 = blindCandidateRowKey(rowMajor, seen);

  assert.notEqual(k1, k2);
  assert.notEqual(k1, k3);
  assert.ok(k3.endsWith('#2'));
});

test('Wave 2: resolveStoreRomShaCandidates prioritizes desktop baselineSha when originalRomData is null', () => {
  const desktopCandidates = resolveStoreRomShaCandidates(
    null,
    null,
    'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA',
    'BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB'
  );
  assert.deepEqual(desktopCandidates, [
    'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
    'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
  ]);
});

test('Wave 2: applyBlindReviewToConfirmation preserves prior structural contradiction on manual confirm', () => {
  const table = {
    address: 0x1000,
    rows: 4,
    cols: 4,
    cell_bits: 16,
    little_endian: true,
    major_stride_bits: 0,
    minor_stride_bits: 0,
    raw_min: 0,
    raw_max: 100,
    matrix: [[0]],
    x_axis: null,
    y_axis: null,
    suggested_scaling: { equation: 'X', unit: '', decimals: 2, rationale: 'raw' },
    label: 'Contradicted Candidate',
    is_signed: false,
    is_float: false,
  };
  const baseReport: MapConfirmationReport = {
    map_id: 'm1',
    map_name: 'Contradicted Candidate',
    canonical_map_key: 'k1',
    address: 0x1000,
    rows: 4,
    cols: 4,
    outcome: 'contradicted',
    decision_rule_id: 'M_CONFLICT',
    rationale: 'Structural stride contradiction',
    source_tier: 'tier_c',
    layer1_workspace_gate_ok: true,
    layer2_structural_gate_ok: false,
    layer3_semantic_gate_ok: false,
    direct_rom_address_sources: 0,
    conflicting_dimensions: ['data_layout'],
    confidence_profile: {
      contract_version: 1,
      target_key: 'k1',
      dimensions: {} as MapConfirmationReport['confidence_profile']['dimensions'],
    },
    evidence_records: [],
  };
  const updated = applyBlindReviewToConfirmation(table, baseReport, {
    key: '0x1000:4x4:u16:le:abc',
    address: 0x1000,
    rows: 4,
    cols: 4,
    cell_bits: 16,
    little_endian: true,
    is_signed: false,
    is_float: false,
    rom_sha256: 'abc',
    decision: 'confirmed',
    origin: 'manual_reviewed',
    reviewed_at_ms: 1,
  });
  assert.equal(updated?.outcome, 'contradicted');
});

test('Wave 2: classifyMapSource keeps blind_v3 and blind_draft in blind_scan source bucket', () => {
  const makeMap = (origin: MapDef['origin']): MapDef => ({
    id: 'm_test',
    name: 'Test Map',
    category: 'Auto-Detected / Unknown',
    address: 0x2000,
    rows: 2,
    cols: 2,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
    origin,
  });
  assert.equal(classifyMapSource(makeMap('blind_v3')), 'blind_scan');
  assert.equal(classifyMapSource(makeMap('blind_draft')), 'blind_scan');
  assert.equal(classifyMapSource(makeMap('definition')), 'definition');
  const counts = countMapsBySource([makeMap('blind_v3'), makeMap('blind_draft')]);
  assert.equal(counts.blind_scan, 2);
  assert.equal(counts.definition, 0);
});

test('Wave 2: blindTableToMapDef propagates column_major and strides into canonical ID', () => {
  const m = blindTableToMapDef({
    table: {
      address: 0x4200,
      rows: 8,
      cols: 12,
      cell_bits: 16,
      little_endian: false,
      major_stride_bits: 256,
      minor_stride_bits: 16,
      raw_min: 0,
      raw_max: 500,
      matrix: [[0]],
      x_axis: null,
      y_axis: null,
      suggested_scaling: { equation: 'X', unit: '', decimals: 1, rationale: 'raw' },
      label: 'Strided Table',
      is_signed: true,
      is_float: false,
    },
    classification: null,
    canonical_identity: { is_column_major: true },
  }, 0);
  assert.equal(m.column_major, true);
  assert.equal(m.major_stride_bits, 256);
  assert.equal(m.minor_stride_bits, 16);
  assert.ok(m.id.includes('_cm'));
  assert.ok(m.id.includes('_ms256'));
});

test('Wave 5: exportDefinitions emits schemaVersion 2 JSON and XDF 1.70 with child baseflags/vislevel', () => {
  const roMap: MapDef = {
    id: 'm_ro',
    name: 'ReadOnly Map',
    category: 'Calibration',
    address: 0x100,
    rows: 2,
    cols: 2,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 2 },
    read_only: true,
    vis_level: 3,
  };
  const jsonOut = exportDefinitions([roMap], 'json', 4096);
  const parsedJson = JSON.parse(jsonOut.content) as {
    format_id: string;
    schemaVersion: number;
    maps: MapDef[];
  };
  assert.equal(parsedJson.format_id, 'kivi_native_definition');
  assert.equal(parsedJson.schemaVersion, 2);
  assert.equal(extractKiviJsonMaps(parsedJson).length, 1);

  const xdfOut = exportDefinitions([roMap], 'xdf', 4096);
  assert.ok(xdfOut.content.includes('<XDFFORMAT version="1.70">'));
  assert.ok(xdfOut.content.includes('<baseflags>0x2</baseflags>'));
  assert.ok(xdfOut.content.includes('<vislevel>3</vislevel>'));
  const reparsed = parseXdfFull(xdfOut.content);
  assert.equal(reparsed.maps[0].read_only, true);
  assert.equal(reparsed.maps[0].vis_level, 3);
});

test('Wave 5: extractKiviJsonMaps and smartImport handle kivi_definition_json v2 documents', async () => {
  const v2Payload = JSON.stringify({
    format_id: 'kivi_native_definition',
    schemaVersion: 2,
    title: 'Draft Pack',
    maps: [
      {
        map_def: {
          id: 'draft_1',
          name: 'Draft Spark',
          category: 'Auto-Detected / Unknown / Unclassified',
          address: 0x20,
          rows: 2,
          cols: 2,
          dtype: 'u8',
          endian: 'little',
          scaling: { equation: 'X', unit: '', decimals: 0 },
          origin: 'blind_draft',
        },
      },
    ],
  });
  const enc = new TextEncoder();
  const sniffed = sniffFileKindLocal('draft.kivi.json', enc.encode(v2Payload));
  assert.equal(sniffed.kind, 'kivi_definition_json');

  const outcome = await bridgeImportFilesBatchSmart([
    { file_name: 'draft.kivi.json', bytes: enc.encode(v2Payload) },
  ]);
  assert.equal(outcome.loaded_definitions, true);
  assert.equal(outcome.maps.length, 1);
  assert.equal(outcome.maps[0].origin, 'blind_draft');
});

test('Wave 6: maturity badge never uses green Confirmed styling for unverified or user-reviewed drafts', () => {
  for (const state of [
    'raw_candidate',
    'unverified_draft',
    'structurally_verified',
    'cross_rom_corroborated',
    'live_read_only_corroborated',
    'user_reviewed_draft',
    'rejected_or_conflicting',
  ] as const) {
    const meta = formatMaturityBadge(state);
    assert.ok(!meta.className.includes('kiviGreen'), `${state} must not use green badge`);
    assert.ok(!meta.label.toLowerCase().includes('confirmed'), `${state} must not say confirmed`);
  }
  assert.ok(formatMaturityBadge('oem_authenticated').className.includes('kiviGreen'));
});

test('Wave 6: relationship summary badge and download specs cover kivi_json and a2l_draft', () => {
  const badge = summarizeCandidateRelationships(
    [
      {
        left_key: 'cmap:a',
        right_key: 'cmap:b',
        left_address: 0x100,
        right_address: 0x104,
        relationship: 'POSSIBLE_ALIAS',
        compared_fields: [],
        matching_fields: [],
        conflicting_fields: [],
        evidence_sources: [],
        confidence_state: 'STRONG',
        explanation: 'Phase-shifted overlap',
        safe_to_auto_group: false,
        requires_human_review: true,
      },
    ],
    'cmap:a'
  );
  assert.equal(badge?.label, 'Possible Alias');
  assert.equal(badge?.requiresReview, true);

  const kiviSpec = blindExportToDownloadSpec({
    format: 'kivi_json',
    filename_hint: 'out.kivi.json',
    text_payload: '{"schemaVersion":2}',
    bytes: null,
  });
  assert.equal(kiviSpec?.kind, 'text');
  assert.equal(kiviSpec?.mime, 'application/json');

  const a2lSpec = blindExportToDownloadSpec({
    format: 'a2l_draft',
    filename_hint: 'out.a2l',
    text_payload: 'ASAP2_VERSION 1 71',
    bytes: null,
  });
  assert.equal(a2lSpec?.kind, 'text');
  assert.equal(a2lSpec?.filename, 'out.a2l');
});
