import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  ALL_CONFIDENCE_DIMENSIONS,
  buildSafetyActionMatrix,
  type ConfidenceDimension,
  type ConfidenceProfile,
  type DefinitionCompatibilityReport,
  type DimensionConfidence,
  type DimensionStateEntry,
  type MapConfirmationReport,
  type McuArchitectureAssessment,
} from '../../../lib/confidenceProvenanceContract.ts';
import {
  buildProvenanceSummarySnapshot,
  formatAxisSummaryDisclosure,
  formatEcuIdentityDisplay,
  lookupMapConfirmation,
} from '../../../components/common/provenanceDisplayModel.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { MapStoreState } from '../../../stores/mapStoreState.ts';
import type { MapDef } from '../../../types/kivi.ts';
import type { EvidenceProvenanceDrawerProps } from '../../../components/common/EvidenceProvenanceDrawer.tsx';
import type { SmartImportConfirmationModalProps } from '../../../components/modals/SmartImportConfirmationModal.tsx';
import type { AutoTuneReviewModalProps } from '../../../components/autotune/AutoTuneReviewModal.tsx';
import type { BlindScanTabProps } from '../../../components/modals/workbench/BlindScanTab.tsx';
import type { MapPropertiesModalProps } from '../../../components/modals/MapPropertiesModal.tsx';

let ReactMod: typeof import('react');
let EvidenceProvenanceDrawer: React.FC<EvidenceProvenanceDrawerProps>;
let SmartImportConfirmationModal: React.FC<SmartImportConfirmationModalProps>;
let AutoTuneReviewModal: React.FC<AutoTuneReviewModalProps>;
let BlindV3SummaryBar: React.FC<Record<string, unknown>>;
let BlindDefinitionDraftPanel: React.FC<Record<string, unknown>>;
let BlindScanTab: React.FC<BlindScanTabProps>;
let MapPropertiesModal: React.FC<MapPropertiesModalProps>;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};

let dom: DomEnvironmentHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  const storeMod = await import('../../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  EvidenceProvenanceDrawer = (await import('../../../components/common/EvidenceProvenanceDrawer.tsx')).EvidenceProvenanceDrawer;
  SmartImportConfirmationModal = (await import('../../../components/modals/SmartImportConfirmationModal.tsx')).SmartImportConfirmationModal;
  AutoTuneReviewModal = (await import('../../../components/autotune/AutoTuneReviewModal.tsx')).AutoTuneReviewModal;
  BlindV3SummaryBar = (await import('../../../components/workspace/BlindV3SummaryBar.tsx'))
    .BlindV3SummaryBar as unknown as React.FC<Record<string, unknown>>;
  BlindDefinitionDraftPanel = (await import('../../../components/workspace/BlindDefinitionDraftPanel.tsx'))
    .BlindDefinitionDraftPanel as unknown as React.FC<Record<string, unknown>>;
  BlindScanTab = (await import('../../../components/modals/workbench/BlindScanTab.tsx')).BlindScanTab;
  MapPropertiesModal = (await import('../../../components/modals/MapPropertiesModal.tsx')).MapPropertiesModal;
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  useMapStore.getState().reset();
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const h = activeMounts.pop();
    if (h) await h.unmount();
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  useMapStore.getState().reset();
});

after(async () => {
  useMapStore.getState().reset();
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

async function mountTracked(element: ReactNode): Promise<MountedComponentHandle> {
  const handle = await mountComponent(element);
  activeMounts.push(handle);
  return handle;
}

function buildProfile(
  overrides: Partial<Record<ConfidenceDimension, DimensionConfidence>> = {}
): ConfidenceProfile {
  const dims = Object.fromEntries(
    ALL_CONFIDENCE_DIMENSIONS.map((dim) => [
      dim,
      {
        confidence: overrides[dim] ?? 'unknown',
        supporting_evidence_ids: [],
        contradicting_evidence_ids: overrides[dim] === 'contradicted' ? ['ev-contra-1'] : [],
        direct_independent_source_count: overrides[dim] === 'verified' ? 2 : 0,
        corroborating_disjoint_priors: 0,
        notes: [],
      },
    ])
  ) as unknown as Record<ConfidenceDimension, DimensionStateEntry>;
  return {
    contract_version: 1,
    target_key: 'rom::test_target',
    dimensions: dims,
  };
}

function buildK61McuAssessment(): McuArchitectureAssessment {
  return {
    verification_state: 'contradicts_family',
    expected_family_arches: ['m68k'],
    hypotheses: [
      {
        hypothesis_arch: 'tricore',
        producer_id: 'raw_opcode_scanner',
        raw_detector_confidence: 0.78,
        status: 'contradicted',
        supporting_evidence_ids: ['ev-raw-tricore'],
        contradicting_evidence_ids: ['ev-k61-family-m68k'],
        rationale: 'Raw TriCore prologue hit contradicts confirmed Saab Trionic T7 / MC68k family.',
      },
    ],
    actual_architecture: {
      inferred_arch: null,
      state: 'contradicted',
      direct_isa_source_count: 0,
      derived_only: false,
      has_contradicted_hypothesis: true,
      contradicted_arches: ['tri_core'],
    },
    external_supporting_refs: [],
    physical_silicon: {
      inspected: false,
      chip_marking: null,
      state: 'unknown',
      note: 'Physical ECU silicon / PCB marking not inspected.',
    },
    confidence_profile: buildProfile({
      ecu_identity: 'verified',
      mcu_architecture: 'contradicted',
    }),
    evidence_records: [
      {
        evidence_id: 'ev-raw-tricore',
        evidence_type: 'raw_opcode_hit',
        producer_id: 'raw_opcode_scanner',
        canonical_artifact_digest: 'sha256:rom1',
        canonical_target_key: 'mcu::k61_601',
        normalized_payload_digest: 'sha256:p1',
        dimension: 'mcu_architecture',
        polarity: 'contradicts',
        source_tier: 'tier_b',
        reproducibility: 'deterministic_structural',
        origin: 'auto_inferred',
        origin_artifact_id: 'k61-601.bin',
        source_ref: 'k61-601.bin@0x1200',
        verification_method: 'tricore_prologue_heuristic',
        verification_status: 'checked_failed',
        signal_roots: [
          {
            kind: 'isa_multi_word_pair_scan',
            artifact_id: 'k61-601.bin',
            arch_family: 'tri_core',
          },
        ],
        relations: [],
        derived_only: false,
        max_cap: 'probable',
        summary: 'Single unverified TriCore prologue pattern contradicted by ECU family.',
        contradictions: ['Expected m68k from Saab T7 family'],
      },
      {
        evidence_id: 'ev-k61-family-m68k',
        evidence_type: 'family_expected_arch',
        producer_id: 'ecu_fingerprint',
        canonical_artifact_digest: 'sha256:rom1',
        canonical_target_key: 'ecu::k61_601',
        normalized_payload_digest: 'sha256:p2',
        dimension: 'ecu_identity',
        polarity: 'supports',
        source_tier: 'tier_a',
        reproducibility: 'deterministic_structural',
        origin: 'auto_inferred',
        origin_artifact_id: 'k61-601.bin',
        source_ref: 'k61-601.bin::saab_t7',
        verification_method: 'rom_ascii_fingerprint',
        verification_status: 'checked_valid',
        signal_roots: [
          {
            kind: 'rom_ascii_token',
            artifact_id: 'k61-601.bin',
            token: '9173977',
            offset: 0x100,
          },
        ],
        relations: [],
        derived_only: false,
        max_cap: 'verified',
        summary: 'Saab Trionic T7 ECU ID verified.',
      },
    ],
  };
}

function buildCompatReport(
  grade: DefinitionCompatibilityReport['grade'],
  axisNotInspected = true
): DefinitionCompatibilityReport {
  return {
    grade,
    winning_rule_id: grade === 'incompatible_definition' ? 'P2_IDENTITY_CONFLICT' : 'P6_EXACT',
    winning_reason:
      grade === 'incompatible_definition'
        ? 'ECU family conflict between ROM and definition pack.'
        : 'All structural and identity checks passed.',
    provisional_thresholds_note: 'Provisional Phase 1D.3 calibrated thresholds.',
    metrics: {
      parse_failed: false,
      encrypted_without_key: false,
      n_raw_declared: 12,
      n_metadata_only: 1,
      n_excluded_non_flash: 1,
      n_flash_expected: 10,
      tables_in_rom: grade === 'incompatible_definition' ? 2 : 10,
      n_multi_cell_in_rom: 8,
      n_scalar_in_rom: 2,
      n_smooth_multi_cell: grade === 'incompatible_definition' ? 1 : 8,
      n_unprojectable_or_oob: grade === 'incompatible_definition' ? 6 : 0,
      n_code_overlap_in_rom: grade === 'incompatible_definition' ? 2 : 0,
      n_blank_erased_in_rom: 0,
      n_bad_dtype_or_scaling: 0,
      bad_maps: grade === 'incompatible_definition' ? 8 : 0,
      size_mismatch: false,
      known_revision_delta: false,
      competing_flash_bases_tie_within_10pct: false,
      competing_unresolved_variant_tokens: false,
      total_coverage_disclosure: grade === 'incompatible_definition' ? 0.2 : 1.0,
      axis_summary: {
        state: axisNotInspected ? 'present_not_checked' : 'checked_all_valid',
        axis_required_maps: 4,
        axes_expected_total: 8,
        axes_rom_checked: axisNotInspected ? 0 : 8,
        axes_rom_valid: axisNotInspected ? 0 : 8,
        axes_virtual_checked: axisNotInspected ? 8 : 0,
        axes_virtual_malformed: 0,
        axes_missing: 0,
        axis_valid_fraction: axisNotInspected ? null : 1.0,
        axis_provenance: axisNotInspected ? 'virtual_fixed_literal' : 'rom_backed_inspected',
        inspected_against_rom: !axisNotInspected,
      },
      identity_status: grade === 'incompatible_definition' ? 'conflict' : 'confirmed',
      sig_requirement: 'absent',
      sig_evaluation: 'not_applicable',
    },
    axis_summary: {
      state: axisNotInspected ? 'present_not_checked' : 'checked_all_valid',
      axis_required_maps: 4,
      axes_expected_total: 8,
      axes_rom_checked: axisNotInspected ? 0 : 8,
      axes_rom_valid: axisNotInspected ? 0 : 8,
      axes_virtual_checked: axisNotInspected ? 8 : 0,
      axes_virtual_malformed: 0,
      axes_missing: 0,
      axis_valid_fraction: axisNotInspected ? null : 1.0,
      axis_provenance: axisNotInspected ? 'virtual_fixed_literal' : 'rom_backed_inspected',
      inspected_against_rom: !axisNotInspected,
    },
    signature: {
      has_signatures: false,
      matched: false,
      matched_patch_names: [],
      requirement: 'absent',
      evaluation: 'not_applicable',
    },
    identity: {
      status: grade === 'incompatible_definition' ? 'conflict' : 'confirmed',
      matched_token: grade === 'incompatible_definition' ? null : '06A906032',
      rom_tokens: ['06A906032'],
      definition_tokens: [grade === 'incompatible_definition' ? '8E0909518' : '06A906032'],
      conflict_detail: grade === 'incompatible_definition' ? 'ECU family mismatch' : null,
      reason: grade === 'incompatible_definition' ? 'ECU family mismatch' : 'Matched ECU',
    },
    action_matrix: buildSafetyActionMatrix(
      grade,
      grade === 'incompatible_definition',
      false,
      true
    ),
    confidence_profile: buildProfile({
      ecu_identity: grade === 'incompatible_definition' ? 'contradicted' : 'verified',
      definition_compatibility: grade === 'incompatible_definition' ? 'contradicted' : 'verified',
    }),
    diagnostics: [],
    item_assessments: [],
  };
}

function buildMapReport(outcome: MapConfirmationReport['outcome']): MapConfirmationReport {
  return {
    map_id: 'map-ign-1',
    map_name: 'Primary Ignition',
    canonical_map_key: 'rom::0x4000::16x16',
    address: 0x4000,
    rows: 16,
    cols: 16,
    outcome,
    decision_rule_id: outcome === 'confirmed_match' ? 'M2_VALIDATED_XREF' : 'M7_AMBIGUOUS',
    rationale: 'Table structural and XREF verification.',
    source_tier: 'tier_b',
    layer1_workspace_gate_ok: true,
    layer2_structural_gate_ok: outcome !== 'contradicted',
    layer3_semantic_gate_ok: outcome === 'confirmed_match',
    direct_rom_address_sources: outcome === 'confirmed_match' ? 2 : 0,
    conflicting_dimensions: outcome === 'contradicted' ? ['data_layout'] : [],
    xref_evidence: {
      xref_class: 'validated_structural_xref',
      gates_passed: [true, true, true, true, true, true],
      matched_target_offset: 0x4000,
      matched_pointer_stride: 32,
      aligned: true,
      overlaps_protected_region: false,
      rationale: '6/6 structural XREF gates passed.',
    },
    confidence_profile: buildProfile({
      rom_address: outcome === 'confirmed_match' ? 'verified' : 'weak_evidence',
      data_layout: outcome === 'contradicted' ? 'contradicted' : 'verified',
    }),
    evidence_records: [],
  };
}

test('provenanceDisplayModel formats null axis_valid_fraction honestly and preserves contradictions', () => {
  const report = buildCompatReport('partial_compatibility', true);
  assert.equal(
    formatAxisSummaryDisclosure(report.axis_summary),
    'Present (8 fixed/virtual) - not inspected against ROM'
  );
  assert.doesNotMatch(formatAxisSummaryDisclosure(report.axis_summary), /100%/);

  const inspected = buildCompatReport('exact_verified_match', false);
  assert.equal(formatAxisSummaryDisclosure(inspected.axis_summary), '8/8 ROM-backed axes valid (100%)');

  const mcu = buildK61McuAssessment();
  const snap = buildProvenanceSummarySnapshot(mcu.confidence_profile, mcu, 'browser_local_fallback');
  assert.equal(snap.hasActiveContradiction, true);
  assert.ok(snap.contradictedDimensions.includes('mcu_architecture'));
  assert.ok(snap.executionNotice?.includes('Browser local fallback'));

  const rep = buildMapReport('confirmed_match');
  assert.equal(lookupMapConfirmation([rep], 'map-ign-1')?.outcome, 'confirmed_match');
  assert.equal(lookupMapConfirmation([rep], 'missing'), null);
});

test('EvidenceProvenanceDrawer renders K61-601 non-circular MCU state, fallback notice, null axis, and filters records', async () => {
  const mcu = buildK61McuAssessment();
  const compat = buildCompatReport('partial_compatibility', true);
  const { container } = await mountTracked(
    ReactMod.createElement(EvidenceProvenanceDrawer, {
      title: 'K61-601 Audit',
      subtitle: 'Saab Trionic T7',
      compatibilityReport: compat,
      mcuAssessment: mcu,
      executionMode: 'browser_local_fallback',
    })
  );

  const text = container.textContent ?? '';
  assert.ok(text.includes('Unknown (Unconfirmed)'), 'Actual MCU must remain unconfirmed');
  assert.ok(text.includes('Not Inspected'), 'Physical silicon must show Not Inspected');
  assert.ok(text.includes('m68k'), 'Expected family arch should render');
  assert.ok(text.includes('tricore'), 'Contradicted raw TriCore hypothesis should render');
  assert.ok(text.includes('not inspected against ROM'), 'Null axis fraction must not coerce to 100%');
  assert.ok(container.querySelector('[data-testid="provenance-browser-fallback-notice"]'));
  assert.ok(container.querySelector('[data-testid="provenance-contradiction-alert"]'));

  const buttons = Array.from(container.querySelectorAll('button'));
  const contradictsBtn = buttons.find((b) => b.textContent?.trim() === 'contradicts');
  assert.ok(contradictsBtn);
  await flushAct(async () => {
    contradictsBtn.click();
  });
  assert.ok((container.textContent ?? '').includes('Evidence Records (1/2)'));
});

test('EvidenceProvenanceDrawer tolerates omitted evidence_records on large-XDF compact map reports', async () => {
  const rep = buildMapReport('probable');
  const compactMapReport = {
    ...rep,
    evidence_records: undefined as unknown as NonNullable<typeof rep>['evidence_records'],
  };
  const { container } = await mountTracked(
    ReactMod.createElement(EvidenceProvenanceDrawer, {
      title: 'DS-01 Large XDF Compact Map',
      subtitle: '0x21000 (16x16)',
      mapReport: compactMapReport,
      executionMode: 'desktop_ipc',
    })
  );
  const text = container.textContent ?? '';
  assert.ok(text.includes('Map Rule M7_AMBIGUOUS'));
  assert.ok(!text.includes('Evidence Records ('));
});

test('SmartImportConfirmationModal surfaces compatibility grade, diagnostic force label, and toggles provenance drawer', async () => {
  const compat = buildCompatReport('incompatible_definition', true);
  const { container } = await mountTracked(
    ReactMod.createElement(SmartImportConfirmationModal, {
      isOpen: true,
      fileName: 'wrong_pack.xdf',
      verdict: null,
      compatibilityReport: compat,
      analysisMode: 'browser_local_fallback',
      identityVerification: compat.identity,
      onCancel: () => {},
      onOpenScanner: () => {},
      onForceApply: () => {},
    })
  );

  const text = container.textContent ?? '';
  assert.ok(text.includes('Incompatible Definition'));
  assert.ok(text.includes('not inspected against ROM'));
  assert.ok(text.includes('Auto-Tune: Blocked'));
  assert.ok(container.querySelector('[data-testid="smart-confirm-browser-fallback-banner"]'));
  const forceBtn = container.querySelector('[data-testid="btn-mismatch-force"]');
  assert.ok(forceBtn?.textContent?.includes('Diagnostic Inspection Mode Only'));

  const toggleBtn = container.querySelector(
    '[data-testid="btn-toggle-import-provenance"]'
  ) as HTMLButtonElement;
  assert.ok(toggleBtn);
  await flushAct(async () => {
    toggleBtn.click();
  });
  assert.ok(container.querySelector('[data-testid="evidence-provenance-drawer"]'));
});

test('AutoTuneReviewModal hard-blocks Apply across exact_verified_match and incompatible_definition', async () => {
  const sampleMap: MapDef = {
    id: 'map-ign-1',
    name: 'VE Table',
    category: 'Fuel',
    address: 0x1000,
    rows: 2,
    cols: 2,
    dtype: 'u16',
    endian: 'big',
    scaling: { equation: 'X', unit: '%', decimals: 1 },
  };
  useMapStore.setState({
    maps: [sampleMap],
    selectedMapId: sampleMap.id,
    compatibilityReport: buildCompatReport('exact_verified_match', false),
  });

  const exactMount = await mountTracked(
    ReactMod.createElement(AutoTuneReviewModal, {
      isOpen: true,
      standalone: true,
      onClose: () => {},
    })
  );
  const banner1 = exactMount.container.querySelector('[data-testid="autotune-phase1d3-policy-banner"]');
  assert.ok(banner1?.textContent?.includes('Auto-Tune Apply Hard-Blocked'));
  assert.ok(banner1?.textContent?.includes('exact_verified_match'));
  const applyBtn1 = exactMount.container.querySelector(
    '[data-testid="autotune-review-apply-btn"]'
  ) as HTMLButtonElement;
  assert.equal(applyBtn1.disabled, true);
  await exactMount.unmount();

  useMapStore.setState({
    compatibilityReport: buildCompatReport('incompatible_definition', true),
  });
  const incompatMount = await mountTracked(
    ReactMod.createElement(AutoTuneReviewModal, {
      isOpen: true,
      standalone: true,
      onClose: () => {},
    })
  );
  const banner2 = incompatMount.container.querySelector('[data-testid="autotune-phase1d3-policy-banner"]');
  assert.ok(banner2?.textContent?.includes('incompatible_definition'));
  assert.ok(banner2?.textContent?.includes('permanently_hard_blocked'));
  const applyBtn2 = incompatMount.container.querySelector(
    '[data-testid="autotune-review-apply-btn"]'
  ) as HTMLButtonElement;
  assert.equal(applyBtn2.disabled, true);
});

test('BlindV3SummaryBar, BlindScanTab, and MapPropertiesModal expose confirmation counts and per-map provenance', async () => {
  const mcu = buildK61McuAssessment();
  const blindMount = await mountTracked(
    ReactMod.createElement(BlindV3SummaryBar, {
      report: {
        rom_revision: 1,
        is_stale: false,
        checksum_summary: {
          oem_reports: [],
          sweep_matches: [],
          rsa_tprot_warning: false,
          tprot_zones: [],
          status_label: 'Checksum valid',
        },
        core: {
          priors: {
            arch: 'm68k',
            fingerprint: {
              manufacturer: 'Saab',
              family: 'Trionic T7',
              variant: 'K61-601',
              cal_ids: [],
              hw_numbers: [],
              sw_numbers: [],
              part_numbers: [],
              confidence: 0.9,
              evidence: [],
            },
          },
          tables: [],
          classified_count: 0,
          limiters: [],
          dtc_tables: [],
          rulepack: {
            total_groups: 1,
            total_rules: 10,
            bundled_v3_rules: 10,
            custom_rules: 0,
            starter_rules: 0,
            group_names: ['saab'],
          },
          mcu_assessment: mcu,
          confirmation_summary: {
            total_maps: 10,
            confirmed_count: 3,
            probable_count: 2,
            ambiguous_count: 1,
            unknown_count: 4,
            contradicted_count: 0,
          },
        },
      },
      rulepackSummary: null,
      executionMode: 'desktop_ipc',
      isBusy: false,
      onLoadFullProject: () => {},
      onExport: () => {},
      onTrainFiles: () => {},
      onClearCustomRules: () => {},
    })
  );
  assert.ok(
    blindMount.container
      .querySelector('[data-testid="blind-v3-confirmation-summary"]')
      ?.textContent?.includes('Conf 3 | Prob 2 | Amb 1 | Unk 4')
  );
  const blindBtn = blindMount.container.querySelector(
    '[data-testid="btn-toggle-blindv3-provenance"]'
  ) as HTMLButtonElement;
  await flushAct(async () => {
    blindBtn.click();
  });
  assert.ok(blindMount.container.querySelector('[data-testid="evidence-provenance-drawer"]'));

  const rep = buildMapReport('confirmed_match');
  const blindTabMount = await mountTracked(
    ReactMod.createElement(BlindScanTab, {
      busy: false,
      includeCurves: true,
      include8bit: true,
      include32bit: true,
      includeFlat: false,
      maxTables: 100,
      blindResults: [
        {
          table: {
            address: 0x4000,
            rows: 16,
            cols: 16,
            cell_bits: 16,
            is_signed: false,
            little_endian: false,
            is_float: false,
            is_curve: false,
            raw_min: 10,
            raw_max: 240,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            suggested_scaling: {
              equation: 'X',
              factor: 1,
              offset: 0,
              unit: '',
              decimals: 0,
              rationale: 'test',
            },
            label: 'Primary Ignition',
          } as unknown as BlindScanTabProps['blindResults'][number]['table'],
          classification: null,
          confirmation: rep,
        },
      ],
      onSetIncludeCurves: () => {},
      onSetInclude8bit: () => {},
      onSetInclude32bit: () => {},
      onSetIncludeFlat: () => {},
      onSetMaxTables: () => {},
      onRunScan: () => {},
      onAddMaps: () => {},
      onSelectMap: () => {},
      onInfo: () => {},
    })
  );
  assert.ok(blindTabMount.container.querySelector('[data-testid="map-confirm-badge-confirmed_match"]'));
  const rowProvBtn = blindTabMount.container.querySelector(
    '[data-testid="btn-workbench-blind-provenance-0"]'
  ) as HTMLButtonElement;
  await flushAct(async () => {
    rowProvBtn.click();
  });
  assert.ok(blindTabMount.container.querySelector('[data-testid="evidence-provenance-drawer"]'));

  const mapDef: MapDef = {
    id: 'map-ign-1',
    name: 'Primary Ignition',
    category: 'Ignition',
    address: 0x4000,
    rows: 16,
    cols: 16,
    dtype: 'u16',
    endian: 'big',
    scaling: { equation: 'X', unit: 'deg', decimals: 1 },
  };
  useMapStore.setState({
    compatibilityReport: buildCompatReport('incompatible_definition', true),
    mapConfirmations: {
      counts: {
        total_maps: 1,
        confirmed_count: 1,
        probable_count: 0,
        ambiguous_count: 0,
        unknown_count: 0,
        contradicted_count: 0,
      },
      reports: [rep],
    },
  });
  const propsMount = await mountTracked(
    ReactMod.createElement(MapPropertiesModal, {
      isOpen: true,
      onClose: () => {},
      initialMap: mapDef,
      mode: 'edit',
      romSize: 524288,
      onSaveMap: () => {},
    })
  );
  assert.ok(propsMount.container.textContent?.includes('read_only_diagnostic_only'));
  const propsBtn = propsMount.container.querySelector(
    '[data-testid="btn-map-props-provenance"]'
  ) as HTMLButtonElement;
  await flushAct(async () => {
    propsBtn.click();
  });
  assert.ok(propsMount.container.querySelector('[data-testid="evidence-provenance-drawer"]'));
});

test('ECU identity UI formatting & BlindV3SummaryBar never promote Conflict or Unknown raw matches', async () => {
  const conflictDisplay = formatEcuIdentityDisplay(
    {
      manufacturer: 'Bosch',
      family: 'EDC16 / MED9 / ME9',
      cal_ids: [],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: [],
      identity_status: 'conflict',
      conflicts: ['ISA/size contradiction'],
    },
    { status: 'conflict', conflict: true }
  );
  assert.equal(conflictDisplay.state, 'contradicted');
  assert.equal(conflictDisplay.badgeLabel, 'Conflict (Contradicted)');
  assert.ok(conflictDisplay.reconciledLabel.includes('Conflict'));
  assert.ok(!conflictDisplay.reconciledLabel.includes('ME9'));
  assert.equal(conflictDisplay.rawCandidateLabel, 'Bosch EDC16 / MED9 / ME9');

  const unknownDisplay = formatEcuIdentityDisplay({
    manufacturer: 'Unknown',
    family: 'Unclassified Binary',
    cal_ids: [],
    hw_numbers: [],
    sw_numbers: [],
    part_numbers: [],
    identity_status: 'unknown',
    conflicts: [],
  });
  assert.equal(unknownDisplay.state, 'unknown');
  assert.equal(unknownDisplay.badgeLabel, 'Unknown');

  const probDisplay = formatEcuIdentityDisplay({
    manufacturer: 'Toyota',
    family: 'Toyota Denso',
    cal_ids: [],
    hw_numbers: [],
    sw_numbers: [],
    part_numbers: [],
    identity_status: 'tentative',
    conflicts: [],
  });
  assert.equal(probDisplay.state, 'probable');
  assert.equal(probDisplay.badgeLabel, 'Probable (Tentative)');

  const mcu = buildK61McuAssessment();
  const conflictBlind = await mountTracked(
    ReactMod.createElement(BlindV3SummaryBar, {
      report: {
        rom_revision: 1,
        is_stale: false,
        checksum_summary: {
          oem_reports: [],
          sweep_matches: [],
          rsa_tprot_warning: false,
          tprot_zones: [],
          status_label: 'Unsupported family',
        },
        core: {
          priors: {
            arch: 'tri_core',
            fingerprint: {
              manufacturer: 'Bosch',
              family: 'EDC16 / MED9 / ME9',
              variant: null,
              cal_ids: [],
              hw_numbers: [],
              sw_numbers: [],
              part_numbers: [],
              confidence: 0.35,
              evidence: [],
              identity_status: 'conflict',
              conflicts: ['ISA contradiction'],
            },
          },
          tables: [],
          classified_count: 0,
          limiters: [],
          dtc_tables: [],
          rulepack: {
            total_groups: 1,
            total_rules: 1,
            bundled_v3_rules: 1,
            custom_rules: 0,
            starter_rules: 0,
            group_names: ['test'],
          },
          mcu_assessment: mcu,
          confirmation_summary: {
            total_maps: 0,
            confirmed_count: 0,
            probable_count: 0,
            ambiguous_count: 0,
            unknown_count: 0,
            contradicted_count: 0,
          },
        },
      },
      rulepackSummary: null,
      executionMode: 'desktop_ipc',
      isBusy: false,
      onLoadFullProject: () => {},
      onExport: () => {},
      onTrainFiles: () => {},
      onClearCustomRules: () => {},
    })
  );
  const ecuText =
    conflictBlind.container.querySelector('[data-testid="blind-v3-ecu-identity"]')?.textContent ?? '';
  assert.ok(ecuText.includes('Conflict'));
  assert.ok(!ecuText.includes('ME9'));
});

test('EvidenceProvenanceDrawer wraps 12-Dimension Confidence Profile header and grid for narrow drawers with long target_key', async () => {
  const longKey = `wmap:${'a1b2c3d4e5f6'.repeat(8)}`;
  const compat = buildCompatReport('exact_verified_match', false);
  compat.confidence_profile.target_key = longKey;

  const { container } = await mountTracked(
    ReactMod.createElement(EvidenceProvenanceDrawer, {
      title: 'Very Long Map Name That Must Wrap Cleanly Inside Narrow Drawer',
      subtitle: '0x040000 (16x16)',
      compatibilityReport: compat,
      executionMode: 'desktop_ipc',
    })
  );

  const root = container.querySelector('[data-testid="evidence-provenance-drawer"]');
  assert.ok(root);
  assert.ok(root.className.includes('min-w-0'));
  assert.ok(root.className.includes('max-w-full'));
  assert.ok(root.className.includes('overflow-hidden'));

  const targetKeyEl = container.querySelector('[title="' + longKey + '"]');
  assert.ok(targetKeyEl, 'target_key should render on a truncated subline with title tooltip');
  assert.ok(targetKeyEl.className.includes('truncate'));
  assert.ok((container.innerHTML ?? '').includes('minmax(min(100%,240px),1fr)'));
});

test('BlindScanTab compact card mode and BlindDefinitionDraftPanel render structured action grids without table overflow', async () => {
  const rep = buildMapReport('confirmed_match');
  const rom = new Uint8Array(0x6000).fill(0x55);
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'compact.bin' });

  const compactMount = await mountTracked(
    ReactMod.createElement(BlindScanTab, {
      busy: false,
      forceCompact: true,
      includeCurves: true,
      include8bit: true,
      include32bit: true,
      includeFlat: false,
      maxTables: 100,
      blindResults: [
        {
          table: {
            address: 0x4000,
            rows: 16,
            cols: 16,
            cell_bits: 16,
            is_signed: false,
            little_endian: false,
            is_float: false,
            is_curve: false,
            raw_min: 10,
            raw_max: 240,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            suggested_scaling: {
              equation: 'X',
              factor: 1,
              offset: 0,
              unit: '',
              decimals: 0,
              rationale: 'test',
            },
            label: 'Primary Ignition',
          } as unknown as BlindScanTabProps['blindResults'][number]['table'],
          classification: null,
          confirmation: rep,
        },
      ],
      onSetIncludeCurves: () => {},
      onSetInclude8bit: () => {},
      onSetInclude32bit: () => {},
      onSetIncludeFlat: () => {},
      onSetMaxTables: () => {},
      onRunScan: () => {},
      onAddMaps: () => {},
      onSelectMap: () => {},
      onInfo: () => {},
    })
  );

  assert.ok(compactMount.container.querySelector('[data-testid="workbench-blind-action-bar"]'));
  assert.ok(compactMount.container.querySelector('[data-testid="workbench-blind-compact-list"]'));
  assert.strictEqual(compactMount.container.querySelector('table'), null, 'compact mode must replace table with card list');

  const provBtn = compactMount.container.querySelector(
    '[data-testid="btn-workbench-blind-provenance-0"]'
  ) as HTMLButtonElement;
  assert.ok(provBtn);
  await flushAct(async () => {
    provBtn.click();
  });
  assert.ok(compactMount.container.querySelector('[data-testid="evidence-provenance-drawer"]'));

  const confirmBtn = compactMount.container.querySelector(
    '[data-testid="btn-blind-confirm-0"]'
  ) as HTMLButtonElement;
  assert.ok(confirmBtn);
  await flushAct(async () => {
    confirmBtn.click();
  });
  assert.ok(compactMount.container.querySelector('[data-testid="badge-blind-manual-reviewed-0"]'));
  assert.ok(compactMount.container.querySelector('[data-testid="btn-blind-review-clear-0"]'));

  const draftGenBtn = compactMount.container.querySelector(
    '[data-testid="btn-generate-definition-draft"]'
  ) as HTMLButtonElement;
  assert.ok(draftGenBtn);
  await flushAct(async () => {
    draftGenBtn.click();
  });
  assert.ok(compactMount.container.querySelector('[data-testid="draft-workflow-actions"]'));
  const exportActions = compactMount.container.querySelector('[data-testid="draft-export-actions"]');
  assert.ok(exportActions);
  assert.ok(exportActions.className.includes('grid-cols-3'));

  // Direct mount smoke check for BlindDefinitionDraftPanel export/workflow grids
  const draftMount = await mountTracked(
    ReactMod.createElement(BlindDefinitionDraftPanel, {
      isDesktop: false,
      fallbackEntries: [
        {
          table: {
            address: 0x4000,
            rows: 16,
            cols: 16,
            cell_bits: 16,
            is_signed: false,
            little_endian: false,
            is_float: false,
            is_curve: false,
            raw_min: 10,
            raw_max: 240,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            suggested_scaling: {
              equation: 'X',
              factor: 1,
              offset: 0,
              unit: '',
              decimals: 0,
              rationale: 'test',
            },
            label: 'Primary Ignition',
          },
          classification: null,
        },
      ],
      romSha256: 'abc123',
      romSize: 0x6000,
    })
  );
  const directGen = draftMount.container.querySelector('[data-testid="btn-generate-definition-draft"]') as HTMLButtonElement;
  await flushAct(async () => {
    directGen.click();
  });
  assert.ok(draftMount.container.querySelector('[data-testid="draft-workflow-actions"]'));
  assert.ok(draftMount.container.querySelector('[data-testid="draft-export-actions"]'));

  // Verify BlindScanTab renders Suspected badge, clean counts, and stale-disabling consistently
  const staleMount = await mountTracked(
    ReactMod.createElement(BlindScanTab, {
      busy: false,
      includeCurves: true,
      include8bit: true,
      include32bit: true,
      includeFlat: false,
      maxTables: 100,
      blindResults: [
        {
          table: {
            address: 0x1a40,
            rows: 8,
            cols: 8,
            cell_bits: 16,
            is_signed: false,
            little_endian: true,
            is_float: false,
            is_curve: false,
            raw_min: 100,
            raw_max: 5000,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            suggested_scaling: { equation: 'X', factor: 1, offset: 0, unit: '', decimals: 0, rationale: 't' },
            label: 'Table @0x1A40',
          } as unknown as BlindScanTabProps['blindResults'][number]['table'],
          classification: {
            rule_id: 'gen_fuel',
            group_name: 'Generic',
            role_name: 'Suspected Fuel Map',
            category: 'Fuel & Injection',
            unit: 'ms',
            equation: 'X * 0.001',
            factor: 0.001,
            offset: 0,
            decimals: 3,
            min_region: 'TopLeft',
            max_region: 'BottomRight',
            is_proposal: true,
            rationale: 'generic',
            status: 'matched',
            specificity_tier: 'generic_fallback',
            conflicts: [],
            competing_rule_ids: [],
          },
          confirmation: null,
        },
        {
          table: {
            address: 0x2000,
            rows: 4,
            cols: 4,
            cell_bits: 8,
            is_signed: false,
            little_endian: true,
            is_float: false,
            is_curve: false,
            raw_min: 255,
            raw_max: 255,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            suggested_scaling: { equation: 'X', factor: 1, offset: 0, unit: '', decimals: 0, rationale: 't' },
            label: 'Flat',
            is_flat: true,
          } as unknown as BlindScanTabProps['blindResults'][number]['table'],
          classification: null,
          confirmation: null,
        },
      ],
      blindV3Report: {
        rom_revision: 999,
        is_stale: true,
        checksum_summary: { oem_reports: [], sweep_matches: [], rsa_tprot_warning: false, tprot_zones: [], status_label: '' },
        core: {
          priors: { arch: 'unknown', fingerprint: { manufacturer: '', family: 'Unclassified', cal_ids: [], hw_numbers: [], sw_numbers: [], part_numbers: [], confidence: 0, evidence: [] } },
          tables: [],
          classified_count: 1,
          limiters: [],
          dtc_tables: [],
          relationships: [],
        },
      } as unknown as BlindScanTabProps['blindV3Report'],
      onSetIncludeCurves: () => {},
      onSetInclude8bit: () => {},
      onSetInclude32bit: () => {},
      onSetIncludeFlat: () => {},
      onSetMaxTables: () => {},
      onRunScan: () => {},
      onLoadFullProject: () => {},
      onAddMaps: () => {},
      onSelectMap: () => {},
      onInfo: () => {},
    })
  );
  assert.ok(staleMount.container.textContent?.includes('0x001A40'));
  assert.ok(staleMount.container.textContent?.includes('Suspected'));
  assert.ok(staleMount.container.textContent?.includes('Add All (1)'));
  assert.ok(staleMount.container.textContent?.includes('Load Full Project (1 + Lim/DTC)'));
  const addAllBtn = Array.from(staleMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Add All (1)')
  ) as HTMLButtonElement | undefined;
  assert.equal(addAllBtn?.disabled, true);

  // The disabled bulk action must explain itself: the Workbench previously had
  // no stale banner (the Scanner Drawer did), so a disabled button had no cause.
  const staleBanner = staleMount.container.querySelector(
    '[data-testid="workbench-blind-stale-banner"]'
  );
  assert.ok(staleBanner, 'stale ROM must surface an explanatory banner');
  assert.ok(staleBanner?.textContent?.includes('999'));
});
