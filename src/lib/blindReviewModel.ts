import {
  ALL_CONFIDENCE_DIMENSIONS,
  PROVENANCE_CONTRACT_VERSION,
  type ConfidenceDimension,
  type ConfidenceProfile,
  type DimensionStateEntry,
  type EvidenceOrigin,
  type EvidenceRecord,
  type MapConfirmationReport,
} from './confidenceProvenanceContract.ts';
import type { BlindTable } from './workbenchBridge.ts';
import { computeSha256Hex } from './crypto/hashes.ts';

export type BlindCandidateReviewDecision = 'confirmed' | 'rejected';

export interface BlindCandidateReviewRecord {
  key: string;
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  is_signed: boolean;
  is_float: boolean;
  rom_sha256: string;
  decision: BlindCandidateReviewDecision;
  origin: EvidenceOrigin;
  reviewed_at_ms: number;
  note?: string | null;
}

export interface SetBlindCandidateReviewInput {
  address: number;
  rows: number;
  cols: number;
  cell_bits: number;
  little_endian: boolean;
  is_signed: boolean;
  is_float: boolean;
  decision: BlindCandidateReviewDecision | null;
  note?: string | null;
  expected_rom_sha256?: string | null;
}

export type BlindTableGeometry = Pick<
  BlindTable,
  'address' | 'rows' | 'cols' | 'cell_bits' | 'little_endian' | 'is_signed' | 'is_float'
>;

export function blindCandidateIdentityKey(
  table: BlindTableGeometry,
  romSha256: string
): string {
  const signTag = table.is_float ? 'f' : table.is_signed ? 'i' : 'u';
  const endianTag = table.little_endian ? 'le' : 'be';
  const addrHex = Math.max(0, Math.trunc(table.address)).toString(16).toUpperCase();
  const normalizedSha = romSha256.trim().toLowerCase();
  return `0x${addrHex}:${table.rows}x${table.cols}:${signTag}${table.cell_bits}:${endianTag}:${normalizedSha}`;
}

export function buildBlindReviewInput(
  table: BlindTableGeometry,
  decision: BlindCandidateReviewDecision | null,
  expectedRomSha256?: string | null,
  note?: string | null
): SetBlindCandidateReviewInput {
  return {
    address: table.address,
    rows: table.rows,
    cols: table.cols,
    cell_bits: table.cell_bits,
    little_endian: table.little_endian,
    is_signed: Boolean(table.is_signed),
    is_float: Boolean(table.is_float),
    decision,
    note: note ?? null,
    expected_rom_sha256: expectedRomSha256 ?? null,
  };
}

function sameGeometry(a: BlindTableGeometry, b: BlindCandidateReviewRecord): boolean {
  return (
    a.address === b.address &&
    a.rows === b.rows &&
    a.cols === b.cols &&
    a.cell_bits === b.cell_bits &&
    a.little_endian === b.little_endian &&
    Boolean(a.is_signed) === Boolean(b.is_signed) &&
    Boolean(a.is_float) === Boolean(b.is_float)
  );
}

export function normalizeBlindReviewList(raw: unknown): BlindCandidateReviewRecord[] {
  if (!Array.isArray(raw)) return [];
  const out: BlindCandidateReviewRecord[] = [];
  const seenKeys = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const rec = item as Partial<BlindCandidateReviewRecord>;
    if (
      typeof rec.address !== 'number' ||
      !Number.isFinite(rec.address) ||
      typeof rec.rows !== 'number' ||
      rec.rows <= 0 ||
      typeof rec.cols !== 'number' ||
      rec.cols <= 0 ||
      typeof rec.cell_bits !== 'number' ||
      ![8, 16, 32].includes(rec.cell_bits) ||
      typeof rec.little_endian !== 'boolean' ||
      (rec.decision !== 'confirmed' && rec.decision !== 'rejected') ||
      typeof rec.rom_sha256 !== 'string'
    ) {
      continue;
    }
    const romSha = rec.rom_sha256.trim().toLowerCase();
    if (!romSha) continue;
    const normalized: BlindCandidateReviewRecord = {
      key: blindCandidateIdentityKey(
        {
          address: rec.address,
          rows: rec.rows,
          cols: rec.cols,
          cell_bits: rec.cell_bits,
          little_endian: rec.little_endian,
          is_signed: Boolean(rec.is_signed),
          is_float: Boolean(rec.is_float),
        },
        romSha
      ),
      address: rec.address,
      rows: rec.rows,
      cols: rec.cols,
      cell_bits: rec.cell_bits,
      little_endian: rec.little_endian,
      is_signed: Boolean(rec.is_signed),
      is_float: Boolean(rec.is_float),
      rom_sha256: romSha,
      decision: rec.decision,
      origin: 'manual_reviewed',
      reviewed_at_ms:
        typeof rec.reviewed_at_ms === 'number' && Number.isFinite(rec.reviewed_at_ms)
          ? rec.reviewed_at_ms
          : 0,
      note: typeof rec.note === 'string' && rec.note.trim().length > 0 ? rec.note.trim() : null,
    };
    if (seenKeys.has(normalized.key)) {
      const idx = out.findIndex((existing) => existing.key === normalized.key);
      if (idx >= 0) out[idx] = normalized;
    } else {
      seenKeys.add(normalized.key);
      out.push(normalized);
    }
  }
  out.sort((a, b) => a.address - b.address || a.key.localeCompare(b.key));
  return out;
}

/**
 * Finds a persisted manual review matching `table`. When `candidateRomShas`
 * contains one or more SHA-256 hashes (typically `[baselineSha, currentSha]`),
 * only exact key/ROM matches are returned so reviews cannot leak across ROMs.
 */
export function findMatchingBlindReview(
  reviews: readonly BlindCandidateReviewRecord[],
  table: BlindTableGeometry,
  candidateRomShas?: string | readonly (string | null | undefined)[] | null
): BlindCandidateReviewRecord | null {
  if (!reviews || reviews.length === 0) return null;
  const shaList = Array.isArray(candidateRomShas)
    ? candidateRomShas
    : candidateRomShas
      ? [candidateRomShas]
      : [];
  const normalizedShas = shaList
    .map((s) => (typeof s === 'string' ? s.trim().toLowerCase() : ''))
    .filter((s) => s.length > 0);

  if (normalizedShas.length > 0) {
    for (const sha of normalizedShas) {
      const expectedKey = blindCandidateIdentityKey(table, sha);
      const exact = reviews.find((r) => r.key === expectedKey || (sameGeometry(table, r) && r.rom_sha256 === sha));
      if (exact) return exact;
    }
    return null;
  }

  return reviews.find((r) => sameGeometry(table, r)) ?? null;
}

/** Local browser fallback updater for persisted manual reviews; never touches ROM bytes. */
export function upsertLocalBlindReview(
  reviews: readonly BlindCandidateReviewRecord[],
  table: BlindTableGeometry,
  romSha256: string,
  decision: BlindCandidateReviewDecision | null,
  note?: string | null,
  nowMs: number = Date.now()
): BlindCandidateReviewRecord[] {
  const normalizedSha = romSha256.trim().toLowerCase() || 'browser-rom';
  const key = blindCandidateIdentityKey(table, normalizedSha);
  const remaining = reviews.filter((r) => r.key !== key && !(sameGeometry(table, r) && r.rom_sha256 === normalizedSha));
  if (decision === null) {
    return remaining;
  }
  const cleanNote = typeof note === 'string' && note.trim().length > 0 ? note.trim() : null;
  const record: BlindCandidateReviewRecord = {
    key,
    address: table.address,
    rows: table.rows,
    cols: table.cols,
    cell_bits: table.cell_bits,
    little_endian: table.little_endian,
    is_signed: Boolean(table.is_signed),
    is_float: Boolean(table.is_float),
    rom_sha256: normalizedSha,
    decision,
    origin: 'manual_reviewed',
    reviewed_at_ms: nowMs,
    note: cleanNote,
  };
  return [...remaining, record].sort((a, b) => a.address - b.address || a.key.localeCompare(b.key));
}

function createEmptyConfidenceProfile(targetKey: string): ConfidenceProfile {
  const dimensions = {} as Record<ConfidenceDimension, DimensionStateEntry>;
  for (const dim of ALL_CONFIDENCE_DIMENSIONS) {
    dimensions[dim] = {
      confidence: 'unverified',
      supporting_evidence_ids: [],
      contradicting_evidence_ids: [],
      direct_independent_source_count: 0,
      corroborating_disjoint_priors: 0,
      notes: [],
    };
  }
  return {
    contract_version: PROVENANCE_CONTRACT_VERSION,
    target_key: targetKey,
    dimensions,
  };
}

function cloneProfileWithManualReview(
  existing: ConfidenceProfile | null | undefined,
  targetKey: string,
  evidenceId: string,
  decision: BlindCandidateReviewDecision,
  note?: string | null
): ConfidenceProfile {
  const base = existing ? { ...existing, dimensions: { ...existing.dimensions } } : createEmptyConfidenceProfile(targetKey);
  const currentSem = base.dimensions.semantic_classification ?? {
    confidence: 'unverified',
    supporting_evidence_ids: [],
    contradicting_evidence_ids: [],
    direct_independent_source_count: 0,
    corroborating_disjoint_priors: 0,
    notes: [],
  };
  const filteredSupp = currentSem.supporting_evidence_ids.filter((id) => !id.startsWith('manual_review:'));
  const filteredContra = currentSem.contradicting_evidence_ids.filter((id) => !id.startsWith('manual_review:'));
  const filteredNotes = currentSem.notes.filter((n) => !n.startsWith('Manual review '));
  const reviewNote = `Manual review ${decision}${note ? `: ${note}` : ''}`;

  base.dimensions.semantic_classification =
    decision === 'confirmed'
      ? {
          confidence: 'verified',
          supporting_evidence_ids: [...filteredSupp, evidenceId],
          contradicting_evidence_ids: filteredContra,
          direct_independent_source_count: Math.max(1, filteredSupp.length + 1),
          corroborating_disjoint_priors: currentSem.corroborating_disjoint_priors,
          notes: [...filteredNotes, reviewNote],
        }
      : {
          confidence: 'contradicted',
          supporting_evidence_ids: filteredSupp,
          contradicting_evidence_ids: [...filteredContra, evidenceId],
          direct_independent_source_count: filteredSupp.length,
          corroborating_disjoint_priors: currentSem.corroborating_disjoint_priors,
          notes: [...filteredNotes, reviewNote],
        };
  return base;
}

/**
 * Applies a persisted `ManualReviewed` confirmation/rejection onto a candidate's
 * automated `MapConfirmationReport` (or synthesizes one when absent) for UI rendering.
 */
export function applyBlindReviewToConfirmation(
  table: BlindTable & { label?: string },
  confirmation: MapConfirmationReport | null | undefined,
  review: BlindCandidateReviewRecord | null | undefined
): MapConfirmationReport | null {
  if (!review) {
    return confirmation ?? null;
  }

  const evidenceId = `manual_review:${review.key}`;
  const byteSpan = Math.max(1, table.rows * table.cols * Math.max(1, Math.floor(table.cell_bits / 8)));
  const isConfirmed = review.decision === 'confirmed';
  const manualRecord: EvidenceRecord = {
    evidence_id: evidenceId,
    evidence_type: 'manual_blind_candidate_review',
    producer_id: 'operator_manual_review',
    canonical_artifact_digest: review.rom_sha256,
    canonical_target_key: review.key,
    normalized_payload_digest: review.key,
    dimension: 'semantic_classification',
    polarity: isConfirmed ? 'supports' : 'contradicts',
    source_tier: 'tier_a',
    reproducibility: 'manual_observation',
    origin: 'manual_reviewed',
    origin_artifact_id: review.rom_sha256 || 'active_rom',
    source_ref: review.note
      ? `Manual review (${review.decision}): ${review.note}`
      : `Manual review (${review.decision})`,
    ecu_rom_ref: review.rom_sha256 || null,
    definition_ref: null,
    verification_method: 'manual_workbench_inspection',
    verification_status: isConfirmed ? 'checked_valid' : 'checked_failed',
    signal_roots: [
      {
        kind: 'rom_byte_span',
        artifact_id: review.rom_sha256 || 'active_rom',
        start: table.address,
        end: table.address + byteSpan,
        tag: isConfirmed ? 'manual_reviewed_confirmed' : 'manual_reviewed_rejected',
      },
    ],
    relations: [],
    derived_only: false,
    max_cap: isConfirmed ? 'verified' : 'contradicted',
    summary: isConfirmed
      ? `Operator manually confirmed candidate (${review.key}) [Origin: ManualReviewed].`
      : `Operator manually rejected candidate (${review.key}) [Origin: ManualReviewed].`,
  };

  const priorRecords = (confirmation?.evidence_records ?? []).filter(
    (rec) => !rec.evidence_id.startsWith('manual_review:')
  );
  const conflictingDims = new Set<ConfidenceDimension>(confirmation?.conflicting_dimensions ?? []);
  if (isConfirmed) {
    conflictingDims.delete('semantic_classification');
  } else {
    conflictingDims.add('semantic_classification');
  }

  const targetKey = confirmation?.canonical_map_key ?? review.key;
  const addrHex = Math.max(0, Math.trunc(table.address)).toString(16).toUpperCase().padStart(4, '0');
  const baseRationale = confirmation?.rationale
    ? confirmation.rationale.replace(/\s*\|\s*Manual review (confirmed|rejected).*$/, '')
    : `Automated scan candidate at 0x${addrHex}`;
  const reviewSuffix = isConfirmed
    ? `Manual review confirmed${review.note ? ` (${review.note})` : ''}`
    : `Manual review rejected${review.note ? ` (${review.note})` : ''}`;

  const hasStructuralContradiction =
    confirmation?.outcome === 'contradicted' ||
    confirmation?.layer2_structural_gate_ok === false ||
    Array.from(conflictingDims).some(
      (d) =>
        d === 'rom_address' ||
        d === 'data_dimensions' ||
        d === 'data_layout' ||
        d === 'ecu_identity' ||
        d === 'ecu_variant'
    );

  const effectiveOutcome = isConfirmed
    ? hasStructuralContradiction
      ? 'contradicted'
      : 'confirmed_match'
    : 'contradicted';
  const effectiveRuleId = isConfirmed
    ? hasStructuralContradiction
      ? 'manual_reviewed_confirmed_with_structural_conflict'
      : 'manual_reviewed_confirmed'
    : 'manual_reviewed_rejected';

  return {
    map_id: confirmation?.map_id ?? `blind_${addrHex}_${table.rows}x${table.cols}`,
    map_name: confirmation?.map_name ?? table.label ?? `Blind Table 0x${addrHex}`,
    canonical_map_key: targetKey,
    address: table.address,
    rows: table.rows,
    cols: table.cols,
    outcome: effectiveOutcome,
    decision_rule_id: effectiveRuleId,
    rationale: `${baseRationale} | ${reviewSuffix}`,
    source_tier: 'tier_a',
    layer1_workspace_gate_ok: isConfirmed
      ? hasStructuralContradiction
        ? (confirmation?.layer1_workspace_gate_ok ?? true)
        : true
      : (confirmation?.layer1_workspace_gate_ok ?? false),
    layer2_structural_gate_ok: isConfirmed
      ? hasStructuralContradiction
        ? (confirmation?.layer2_structural_gate_ok ?? false)
        : true
      : (confirmation?.layer2_structural_gate_ok ?? false),
    layer3_semantic_gate_ok: isConfirmed ? !hasStructuralContradiction : false,
    direct_rom_address_sources: Math.max(1, confirmation?.direct_rom_address_sources ?? 0),
    conflicting_dimensions: Array.from(conflictingDims),
    xref_evidence: confirmation?.xref_evidence ?? null,
    confidence_profile: cloneProfileWithManualReview(
      confirmation?.confidence_profile,
      targetKey,
      evidenceId,
      review.decision,
      review.note
    ),
    evidence_records: [...priorRecords, manualRecord],
  };
}

export function resolveStoreRomShaCandidates(
  originalRomData: Uint8Array | null,
  romData: Uint8Array | null,
  currentSha: string | null | undefined,
  baselineSha?: string | null
): string[] | undefined {
  const candidates: string[] = [];
  if (originalRomData) {
    candidates.push(computeSha256Hex(originalRomData));
  } else if (baselineSha && baselineSha.trim().length > 0) {
    candidates.push(baselineSha.trim().toLowerCase());
  } else if (romData) {
    candidates.push(computeSha256Hex(romData));
  }
  if (currentSha && currentSha.trim().length > 0) {
    const norm = currentSha.trim().toLowerCase();
    if (!candidates.includes(norm)) candidates.push(norm);
  }
  return candidates.length > 0 ? candidates : undefined;
}

export function blindCandidateRowKey(
  table: BlindTableGeometry & {
    detector_id?: string | null;
    is_column_major?: boolean | null;
    major_stride_bits?: number | null;
    minor_stride_bits?: number | null;
  },
  seenCounts: Map<string, number>,
  canonicalKey?: string | null
): string {
  const base =
    canonicalKey && canonicalKey.trim().length > 0
      ? canonicalKey.trim()
      : `${blindCandidateIdentityKey(table, table.detector_id ?? 'blind')}:${table.is_column_major ? 'col' : 'row'}:${table.major_stride_bits ?? 0}:${table.minor_stride_bits ?? 0}`;
  const seq = (seenCounts.get(base) ?? 0) + 1;
  seenCounts.set(base, seq);
  return seq === 1 ? base : `${base}#${seq}`;
}

export function countBlindReviews(reviews: readonly BlindCandidateReviewRecord[]): {
  total: number;
  confirmed: number;
  rejected: number;
} {
  let confirmed = 0;
  let rejected = 0;
  for (const r of reviews) {
    if (r.decision === 'confirmed') confirmed += 1;
    else if (r.decision === 'rejected') rejected += 1;
  }
  return { total: reviews.length, confirmed, rejected };
}
