import assert from 'node:assert/strict';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import type { ReactNode } from 'react';
import {
  applyBlindReviewToConfirmation,
  blindCandidateIdentityKey,
  countBlindReviews,
  findMatchingBlindReview,
  normalizeBlindReviewList,
  type BlindCandidateReviewRecord,
} from '../../lib/blindReviewModel.ts';
import type { MapConfirmationReport } from '../../lib/confidenceProvenanceContract.ts';
import type { BlindTable } from '../../lib/workbenchBridge.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../testUtils/reactDomHarness.ts';
import { installMockTauriIpc, type MockTauriIpcHandle } from '../../testUtils/tauriTestHelpers.ts';
import type { BlindScanTabProps } from '../../components/modals/workbench/BlindScanTab.tsx';
import type { MapStoreState } from '../../stores/mapStoreState.ts';

let ReactMod: typeof import('react');
let BlindScanTab: React.FC<BlindScanTabProps>;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};
let applyRestoredSessionToStores: typeof import('../../lib/bridge/sessionHistoryBridge.ts').applyRestoredSessionToStores;
let computeSha256Hex: typeof import('../../lib/crypto/hashes.ts').computeSha256Hex;

let dom: DomEnvironmentHandle | null = null;
let mockTauri: MockTauriIpcHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  const storeMod = await import('../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  BlindScanTab = (await import('../../components/modals/workbench/BlindScanTab.tsx')).BlindScanTab;
  applyRestoredSessionToStores = (await import('../../lib/bridge/sessionHistoryBridge.ts'))
    .applyRestoredSessionToStores;
  computeSha256Hex = (await import('../../lib/crypto/hashes.ts')).computeSha256Hex;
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
  if (mockTauri) {
    mockTauri.restore();
    mockTauri = null;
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

const SAMPLE_TABLE: BlindTable = {
  address: 0x4000,
  rows: 8,
  cols: 8,
  cell_bits: 16,
  little_endian: true,
  major_stride_bits: 128,
  minor_stride_bits: 16,
  raw_min: 100,
  raw_max: 250,
  matrix: [],
  x_axis: null,
  y_axis: null,
  suggested_scaling: {
    equation: 'X*1',
    unit: 'raw',
    decimals: 0,
    rationale: 'Synthetic',
  },
  label: 'Blind Map 0x4000',
  is_signed: false,
  is_float: false,
};

test('blindReviewModel: identity keys isolate reviews per ROM SHA-256 and update provenance origin', () => {
  const keyA = blindCandidateIdentityKey(SAMPLE_TABLE, 'a'.repeat(64));
  const keyB = blindCandidateIdentityKey(SAMPLE_TABLE, 'b'.repeat(64));
  assert.notStrictEqual(keyA, keyB);
  assert.ok(keyA.startsWith('0x4000:8x8:u16:le:'));

  const reviews: BlindCandidateReviewRecord[] = normalizeBlindReviewList([
    {
      key: keyA,
      address: SAMPLE_TABLE.address,
      rows: SAMPLE_TABLE.rows,
      cols: SAMPLE_TABLE.cols,
      cell_bits: SAMPLE_TABLE.cell_bits,
      little_endian: SAMPLE_TABLE.little_endian,
      is_signed: false,
      is_float: false,
      rom_sha256: 'a'.repeat(64),
      decision: 'confirmed',
      origin: 'manual_reviewed',
      reviewed_at_ms: 1700000000000,
      note: 'Verified ignition table',
    },
  ]);

  assert.ok(findMatchingBlindReview(reviews, SAMPLE_TABLE, 'a'.repeat(64)) !== null);
  assert.strictEqual(findMatchingBlindReview(reviews, SAMPLE_TABLE, 'b'.repeat(64)), null);

  const initialReport: MapConfirmationReport = {
    map_id: 'blind_4000',
    map_name: 'Blind Map 0x4000',
    canonical_map_key: 'blind:0x4000',
    address: 0x4000,
    rows: 8,
    cols: 8,
    outcome: 'probable',
    decision_rule_id: 'auto_probable',
    rationale: 'Auto scan prior',
    source_tier: 'tier_b',
    layer1_workspace_gate_ok: true,
    layer2_structural_gate_ok: true,
    layer3_semantic_gate_ok: false,
    direct_rom_address_sources: 1,
    conflicting_dimensions: [],
    confidence_profile: {
      contract_version: 1,
      target_key: 'blind:0x4000',
      dimensions: {
        ecu_identity: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        ecu_variant: { confidence: 'unverified', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 0, corroborating_disjoint_priors: 0, notes: [] },
        mcu_architecture: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        definition_compatibility: { confidence: 'unverified', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 0, corroborating_disjoint_priors: 0, notes: [] },
        rom_address: { confidence: 'verified', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        data_dimensions: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        data_layout: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        axis_identification: { confidence: 'unverified', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 0, corroborating_disjoint_priors: 0, notes: [] },
        data_type: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        signedness_endianness: { confidence: 'probable', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 1, corroborating_disjoint_priors: 0, notes: [] },
        conversion_scaling: { confidence: 'unverified', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 0, corroborating_disjoint_priors: 0, notes: [] },
        semantic_classification: { confidence: 'weak_evidence', supporting_evidence_ids: [], contradicting_evidence_ids: [], direct_independent_source_count: 0, corroborating_disjoint_priors: 0, notes: [] },
      },
    },
    evidence_records: [],
  };

  const confirmed = applyBlindReviewToConfirmation(SAMPLE_TABLE, initialReport, reviews[0]);
  assert.ok(confirmed !== null);
  assert.strictEqual(confirmed.outcome, 'confirmed_match');
  assert.strictEqual(confirmed.confidence_profile.dimensions.semantic_classification.confidence, 'verified');
  assert.ok(confirmed.evidence_records.some((r) => r.origin === 'manual_reviewed' && r.polarity === 'supports'));
  assert.deepStrictEqual(countBlindReviews(reviews), { total: 1, confirmed: 1, rejected: 0 });
});

test('useMapStore: browser Blind V3 reviews persist across .kiviproj export/import with zero ROM mutation', async () => {
  const romA = new Uint8Array(256).fill(0xaa);
  const store = useMapStore.getState();
  await store.loadRomBuffer(romA, undefined, { label: 'romA.bin' });
  const beforeBytes = Array.from(useMapStore.getState().romData ?? []);
  const beforeSha = computeSha256Hex(romA);

  const updated = await store.setBlindCandidateReview(SAMPLE_TABLE, 'confirmed', 'OK');
  assert.strictEqual(updated.length, 1);
  assert.strictEqual(updated[0].origin, 'manual_reviewed');
  assert.strictEqual(updated[0].rom_sha256, beforeSha);
  assert.deepStrictEqual(Array.from(useMapStore.getState().romData ?? []), beforeBytes);

  const exportedJson = await useMapStore.getState().exportKiviProject();
  assert.ok(exportedJson !== null);
  await useMapStore.getState().closeActiveRom();
  assert.strictEqual(useMapStore.getState().blindReviews.length, 0);

  const ok = await useMapStore.getState().importKiviProject(exportedJson);
  assert.strictEqual(ok, true);
  assert.strictEqual(useMapStore.getState().blindReviews.length, 1);
  assert.strictEqual(useMapStore.getState().blindReviews[0].decision, 'confirmed');
  assert.deepStrictEqual(Array.from(useMapStore.getState().romData ?? []), beforeBytes);
});

test('useMapStore + sessionHistoryBridge: desktop blind review persists across document switch and restore', async () => {
  const romSha = 'c'.repeat(64);
  const romShaB = 'd'.repeat(64);
  const reviewsDocA: BlindCandidateReviewRecord[] = [];
  let activeMockDoc = 'doc-1';
  const doc1Undo = {
    can_undo: false,
    can_redo: false,
    undo_count: 0,
    redo_count: 0,
    last_label: null,
    revision: 1,
  };
  const docSummary = {
    loaded: true,
    size: 64,
    hashes: { md5: 'md5', sha1: 'sha1', sha256: romSha },
    base_address: 0,
    rom_revision: 1,
    maps_revision: 1,
    workspace_revision: 1,
    map_count: 0,
    undo: doc1Undo,
    active_doc_id: 'doc-1',
    documents: [
      {
        id: 'doc-1',
        label: 'ROM1.bin',
        file_path: null,
        loaded: true,
        size: 64,
        sha256: romSha,
        md5: 'md5',
        base_address: 0,
        map_count: 0,
        undo: doc1Undo,
        is_active: true,
      },
    ],
  };

  mockTauri = installMockTauriIpc((cmd, args) => {
    if (cmd === 'set_blind_candidate_review_status') {
      const inp = args?.input as {
        address: number;
        rows: number;
        cols: number;
        cell_bits: number;
        little_endian: boolean;
        is_signed: boolean;
        is_float: boolean;
        decision: 'confirmed' | 'rejected' | null;
      };
      reviewsDocA.length = 0;
      if (inp.decision) {
        reviewsDocA.push({
          key: blindCandidateIdentityKey(inp, romSha),
          ...inp,
          rom_sha256: romSha,
          decision: inp.decision,
          origin: 'manual_reviewed',
          reviewed_at_ms: 1700000001000,
          note: null,
        });
      }
      return [...reviewsDocA];
    }
    if (cmd === 'get_blind_candidate_reviews_cmd') {
      return activeMockDoc === 'doc-1' ? [...reviewsDocA] : [];
    }
    if (cmd === 'switch_rom_document') {
      const id = String(args?.docId ?? '');
      activeMockDoc = id;
      return {
        ...docSummary,
        active_doc_id: id,
        hashes: { md5: 'm', sha1: 's', sha256: id === 'doc-1' ? romSha : romShaB },
        documents: [
          {
            id: 'doc-1',
            label: 'ROM1.bin',
            file_path: null,
            loaded: true,
            size: 64,
            sha256: romSha,
            md5: 'md5',
            base_address: 0,
            map_count: 0,
            undo: doc1Undo,
            is_active: id === 'doc-1',
          },
          {
            id: 'doc-2',
            label: 'ROM2.bin',
            file_path: null,
            loaded: true,
            size: 64,
            sha256: romShaB,
            md5: 'm2',
            base_address: 0,
            map_count: 0,
            undo: doc1Undo,
            is_active: id === 'doc-2',
          },
        ],
      };
    }
    if (cmd === 'get_workspace_safety_overview') return null;
    if (cmd === 'auto_detect_oem_checksums_cmd') return [];
    if (cmd === 'verify_checksum_cmd') return null;
    return null;
  });

  useMapStore.setState({
    romLoaded: true,
    romSize: 64,
    activeDocId: 'doc-1',
    hashes: { md5: 'md5', sha1: 'sha1', sha256: romSha },
    romDocuments: docSummary.documents,
  });

  await useMapStore.getState().setBlindCandidateReview(SAMPLE_TABLE, 'rejected', null);
  assert.strictEqual(useMapStore.getState().blindReviews.length, 1);
  assert.strictEqual(useMapStore.getState().blindReviews[0].decision, 'rejected');

  await useMapStore.getState().switchRomDocument('doc-2');
  assert.strictEqual(useMapStore.getState().activeDocId, 'doc-2');
  assert.strictEqual(useMapStore.getState().blindReviews.length, 0);

  await useMapStore.getState().switchRomDocument('doc-1');
  await new Promise((r) => setTimeout(r, 15));
  assert.strictEqual(useMapStore.getState().activeDocId, 'doc-1');
  assert.strictEqual(useMapStore.getState().blindReviews.length, 1);
  assert.strictEqual(useMapStore.getState().blindReviews[0].decision, 'rejected');

  applyRestoredSessionToStores(
    {
      session: docSummary,
      maps: [],
      xdf_details: null,
      commits: [],
      savepoints: [],
      annotations: [],
      recent_roms: [],
      tabs_by_doc_id: {},
      doc_meta: {},
      blind_reviews: reviewsDocA,
    },
    [],
    (partial) => useMapStore.setState(partial as Partial<MapStoreState>),
    () => {},
    false
  );
  assert.strictEqual(useMapStore.getState().blindReviews.length, 1);
  assert.strictEqual(useMapStore.getState().blindReviews[0].decision, 'rejected');
});

test('BlindScanTab: Confirm/Reject controls persist review, update badge + ManualReviewed provenance drawer, and clear cleanly', async () => {
  const rom = new Uint8Array(0x6000).fill(0x55);
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'bench.bin' });

  const mount = await mountTracked(
    ReactMod.createElement(BlindScanTab, {
      busy: false,
      includeCurves: true,
      include8bit: true,
      include32bit: true,
      includeFlat: false,
      maxTables: 100,
      blindResults: [
        {
          table: SAMPLE_TABLE,
          classification: null,
          confirmation: null,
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

  const confirmBtn = mount.container.querySelector('[data-testid="btn-blind-confirm-0"]') as HTMLButtonElement;
  assert.ok(confirmBtn);
  await flushAct(async () => {
    confirmBtn.click();
  });

  assert.ok(mount.container.querySelector('[data-testid="badge-blind-manual-reviewed-0"]')?.textContent?.includes('ManualReviewed: Confirmed'));
  assert.ok(mount.container.querySelector('[data-testid="map-confirm-badge-confirmed_match"]'));
  assert.ok(mount.container.querySelector('[data-testid="workbench-blind-review-summary"]')?.textContent?.includes('1 confirmed'));

  const provBtn = mount.container.querySelector('[data-testid="btn-workbench-blind-provenance-0"]') as HTMLButtonElement;
  assert.ok(provBtn);
  await flushAct(async () => {
    provBtn.click();
  });
  assert.ok(mount.container.querySelector('[data-testid="evidence-origin-manual-reviewed"]')?.textContent?.includes('ManualReviewed'));

  const rejectBtn = mount.container.querySelector('[data-testid="btn-blind-reject-0"]') as HTMLButtonElement;
  await flushAct(async () => {
    rejectBtn.click();
  });
  assert.ok(mount.container.querySelector('[data-testid="map-confirm-badge-contradicted"]'));
  assert.ok(mount.container.querySelector('[data-testid="workbench-blind-review-summary"]')?.textContent?.includes('1 rejected'));

  const clearBtn = mount.container.querySelector('[data-testid="btn-blind-review-clear-0"]') as HTMLButtonElement;
  await flushAct(async () => {
    clearBtn.click();
  });
  assert.strictEqual(mount.container.querySelector('[data-testid="badge-blind-manual-reviewed-0"]'), null);
  assert.strictEqual(mount.container.querySelector('[data-testid="workbench-blind-review-summary"]'), null);
});
