import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import {
  ALL_CONFIDENCE_DIMENSIONS,
  AXIS_EVALUATION_STATES,
  BROWSER_LOCAL_FALLBACK_NOTICE,
  buildSafetyActionMatrix,
  createUnknownConfidenceProfile,
  DEFINITION_COMPATIBILITY_GRADES,
  DIMENSION_CONFIDENCE_VALUES,
  evaluateAutoTuneSafetyPolicy,
  MAP_CONFIRMATION_OUTCOMES,
  normalizeAxisEvaluationState,
  normalizeCompatibilityGrade,
  normalizeDimensionConfidence,
  normalizeMapConfirmationOutcome,
  parseConfidenceProfile,
  parseDefinitionCompatibilityReport,
  parseMapConfirmationReport,
  parseMcuArchitectureAssessment,
  profileContradictedDimensions,
  PROVENANCE_CONTRACT_VERSION,
  ROM_XREF_EVIDENCE_CLASSES,
  type DefinitionCompatibilityGrade,
} from '../../lib/confidenceProvenanceContract.ts';
import { bridgeImportFilesBatchSmart, bridgeInspectFileSmart } from '../../lib/smartImport.ts';

interface ParityFixture {
  contract_version: number;
  dimension_confidence_states: string[];
  confidence_dimensions: string[];
  compatibility_grades: string[];
  axis_evaluation_states: string[];
  map_confirmation_outcomes: string[];
  rom_xref_classes: string[];
  safety_matrix_vectors: Array<{
    grade: DefinitionCompatibilityGrade;
    force_apply: boolean;
    is_community_xdf: boolean;
    has_sufficient_tables: boolean;
    expected: Record<string, unknown>;
  }>;
  profile_all_states: unknown;
  k61_601_mcu_assessment: unknown;
  map_confirmation_vectors: unknown[];
}

function loadParityFixture(): ParityFixture {
  const fixturePath = path.resolve(
    process.cwd(),
    'tests/fixtures/phase1d3_parity_vectors.json'
  );
  return JSON.parse(fs.readFileSync(fixturePath, 'utf8')) as ParityFixture;
}

test('Rust-TS shared parity fixture matches enums, safety matrices, K61-601, and map confirmation vectors', () => {
  const fixture = loadParityFixture();
  assert.equal(fixture.contract_version, PROVENANCE_CONTRACT_VERSION);
  assert.deepEqual(fixture.dimension_confidence_states, [...DIMENSION_CONFIDENCE_VALUES]);
  assert.deepEqual(fixture.confidence_dimensions, [...ALL_CONFIDENCE_DIMENSIONS]);
  assert.deepEqual(fixture.compatibility_grades, [...DEFINITION_COMPATIBILITY_GRADES]);
  assert.deepEqual(fixture.axis_evaluation_states, [...AXIS_EVALUATION_STATES]);
  assert.deepEqual(fixture.map_confirmation_outcomes, [...MAP_CONFIRMATION_OUTCOMES]);
  assert.deepEqual(fixture.rom_xref_classes, [...ROM_XREF_EVIDENCE_CLASSES]);

  // 12 SafetyGateActionMatrix parity vectors + unconditional Auto-Tune block across all 6 grades
  for (const vec of fixture.safety_matrix_vectors) {
    const matrix = buildSafetyActionMatrix(
      vec.grade,
      vec.force_apply,
      vec.is_community_xdf,
      vec.has_sufficient_tables
    );
    for (const [k, v] of Object.entries(vec.expected)) {
      assert.equal((matrix as unknown as Record<string, unknown>)[k], v, `mismatch at ${vec.grade}.${k}`);
    }
    assert.equal(matrix.auto_tune_apply_allowed, false);

    const autoPolicy = evaluateAutoTuneSafetyPolicy(vec.grade, vec.force_apply, vec.is_community_xdf);
    assert.equal(autoPolicy.blocked, true);
    assert.equal(autoPolicy.auto_tune_apply_allowed, false);
  }

  // All 6 DimensionConfidence states + non-suppression of active contradictions
  const profRes = parseConfidenceProfile(fixture.profile_all_states);
  assert.equal(profRes.ok, true);
  if (profRes.ok) {
    assert.equal(profRes.warnings.length, 0);
    assert.equal(profRes.value.dimensions.ecu_identity.confidence, 'verified');
    assert.equal(profRes.value.dimensions.ecu_variant.confidence, 'probable');
    assert.equal(profRes.value.dimensions.mcu_architecture.confidence, 'contradicted');
    assert.equal(profRes.value.dimensions.rom_address.confidence, 'weak_evidence');
    assert.equal(profRes.value.dimensions.axis_identification.confidence, 'unverified');
    assert.equal(profRes.value.dimensions.conversion_scaling.confidence, 'unknown');
    assert.deepEqual(profileContradictedDimensions(profRes.value), ['mcu_architecture']);
  }

  // K61-601 McuArchitectureAssessment parity
  const mcuRes = parseMcuArchitectureAssessment(fixture.k61_601_mcu_assessment);
  assert.equal(mcuRes.ok, true);
  if (mcuRes.ok) {
    assert.equal(mcuRes.value.verification_state, 'contradicts_family');
    assert.equal(mcuRes.value.actual_architecture.inferred_arch, null);
    assert.equal(mcuRes.value.actual_architecture.state, 'unknown');
    assert.equal(mcuRes.value.actual_architecture.has_contradicted_hypothesis, true);
    assert.equal(mcuRes.value.hypotheses[0]?.status, 'contradicted');
    assert.equal(mcuRes.value.physical_silicon.inspected, false);
  }

  // Audi Tier C MapConfirmationReport parity
  const mcRes = parseMapConfirmationReport(fixture.map_confirmation_vectors[0]);
  assert.equal(mcRes.ok, true);
  if (mcRes.ok) {
    assert.equal(mcRes.value.outcome, 'probable');
    assert.equal(mcRes.value.decision_rule_id, 'M4_TIER_C_HARD_CAP_PROBABLE');
    assert.equal(mcRes.value.direct_rom_address_sources, 1);
    assert.equal(mcRes.value.xref_evidence?.xref_class, 'raw_pointer_hit');
  }
});

test('unknown enum tolerance, contradiction preservation, null axis fraction, and malformed payload safety', () => {
  // Unknown enum degradation — never promotes to probable/verified/confirmed_match
  assert.deepEqual(normalizeDimensionConfidence('certain_future_v2'), {
    value: 'unknown',
    recognized: false,
  });
  assert.deepEqual(normalizeCompatibilityGrade('legacy_ok'), {
    value: 'insufficient_evidence',
    recognized: false,
  });
  assert.deepEqual(normalizeAxisEvaluationState('future_state'), {
    value: 'not_present',
    recognized: false,
  });
  assert.deepEqual(normalizeMapConfirmationOutcome('assumed_verified'), {
    value: 'unknown',
    recognized: false,
  });

  // Malformed objects reject cleanly without throwing
  assert.equal(parseConfidenceProfile(null).ok, false);
  assert.equal(parseConfidenceProfile({ dimensions: {} }).ok, false);
  assert.equal(parseMcuArchitectureAssessment('bad').ok, false);
  assert.equal(parseDefinitionCompatibilityReport({}).ok, false);
  assert.equal(parseMapConfirmationReport(123).ok, false);

  // Disguised positive profile carrying contradicting_evidence_ids is forced to 'contradicted'
  const baseProf = createUnknownConfidenceProfile('map:adversarial');
  const rawAdversarial = {
    ...baseProf,
    dimensions: {
      ...baseProf.dimensions,
      rom_address: {
        confidence: 'verified',
        supporting_evidence_ids: ['ev_ok'],
        contradicting_evidence_ids: ['ev_code_overlap'],
        direct_independent_source_count: 1,
        corroborating_disjoint_priors: 0,
        notes: [],
      },
      semantic_classification: {
        confidence: 'future_tier_xyz',
        supporting_evidence_ids: [],
        contradicting_evidence_ids: [],
        direct_independent_source_count: 0,
        corroborating_disjoint_priors: 0,
        notes: [],
      },
    },
  };
  const parsedAdv = parseConfidenceProfile(rawAdversarial);
  assert.equal(parsedAdv.ok, true);
  if (parsedAdv.ok) {
    assert.equal(parsedAdv.value.dimensions.rom_address.confidence, 'contradicted');
    assert.equal(parsedAdv.value.dimensions.semantic_classification.confidence, 'unknown');
    assert.ok(parsedAdv.warnings.length >= 1);
  }

  // Compatibility parser preserves strict null axis_valid_fraction when axes_rom_checked === 0
  // and blocks tampered auto_tune_apply_allowed: true!
  const parsedCompat = parseDefinitionCompatibilityReport({
    grade: 'strong_probable_match',
    winning_rule_id: 'P5b',
    winning_reason: 'virtual axes only',
    provisional_thresholds_note: 'provisional',
    axis_summary: {
      state: 'present_not_checked',
      axis_required_maps: 4,
      axes_expected_total: 4,
      axes_rom_checked: 0,
      axes_rom_valid: 0,
      axes_virtual_checked: 4,
      axes_virtual_malformed: 0,
      axes_missing: 0,
      axis_valid_fraction: 1.0,
      axis_provenance: 'virtual_fixed_literal',
      inspected_against_rom: false,
    },
    metrics: {
      parse_failed: false,
      encrypted_without_key: false,
      n_raw_declared: 4,
      n_metadata_only: 0,
      n_excluded_non_flash: 0,
      n_flash_expected: 4,
      tables_in_rom: 4,
      n_multi_cell_in_rom: 4,
      n_scalar_in_rom: 0,
      n_smooth_multi_cell: 4,
      n_unprojectable_or_oob: 0,
      n_code_overlap_in_rom: 0,
      n_blank_erased_in_rom: 0,
      n_bad_dtype_or_scaling: 0,
      bad_maps: 0,
      size_mismatch: false,
      known_revision_delta: false,
      competing_flash_bases_tie_within_10pct: false,
      competing_unresolved_variant_tokens: false,
      total_coverage_disclosure: 1.0,
      identity_status: 'unknown',
      sig_requirement: 'absent',
      sig_evaluation: 'not_applicable',
    },
    action_matrix: {
      ...buildSafetyActionMatrix('strong_probable_match', false, true, true),
      auto_tune_apply_allowed: true,
    },
    confidence_profile: baseProf,
    diagnostics: [],
    item_assessments: [],
  });
  assert.equal(parsedCompat.ok, true);
  if (parsedCompat.ok) {
    assert.equal(parsedCompat.value.axis_summary.axis_valid_fraction, null);
    assert.equal(parsedCompat.value.action_matrix.auto_tune_apply_allowed, false);
  }

  // Spoofed MapConfirmationReport with failed layer2_structural_gate_ok demotes to 'contradicted'
  const spoofedMap = parseMapConfirmationReport({
    map_id: 'm_spoof',
    map_name: 'Fuel',
    canonical_map_key: 'map:m_spoof',
    address: 0x100,
    rows: 8,
    cols: 8,
    outcome: 'confirmed_match',
    decision_rule_id: 'SPOOF',
    rationale: 'spoof',
    source_tier: 'tier_a',
    layer1_workspace_gate_ok: true,
    layer2_structural_gate_ok: false,
    layer3_semantic_gate_ok: true,
    direct_rom_address_sources: 2,
    conflicting_dimensions: [],
    confidence_profile: baseProf,
    evidence_records: [],
  });
  assert.equal(spoofedMap.ok, true);
  if (spoofedMap.ok) {
    assert.equal(spoofedMap.value.outcome, 'contradicted');
  }
});

test('Auto-Tune safety policy hard-blocks even without compat grade, and smartImport labels browser_local_fallback', async () => {
  const nullGradePolicy = evaluateAutoTuneSafetyPolicy(null, true, true);
  assert.equal(nullGradePolicy.blocked, true);
  assert.equal(nullGradePolicy.auto_tune_apply_allowed, false);
  assert.equal(nullGradePolicy.grade, 'insufficient_evidence');

  const bin = new Uint8Array(4096);
  const insp = await bridgeInspectFileSmart('test_rom.bin', bin);
  assert.equal(insp.analysis_mode, 'browser_local_fallback');
  assert.equal(insp.compatibility_report, null);
  assert.deepEqual(insp.fallback_limitations, [BROWSER_LOCAL_FALLBACK_NOTICE]);

  const batch = await bridgeImportFilesBatchSmart([{ file_name: 'test_rom.bin', bytes: bin }]);
  assert.equal(batch.analysis_mode, 'browser_local_fallback');
  assert.deepEqual(batch.fallback_limitations, [BROWSER_LOCAL_FALLBACK_NOTICE]);
});
