import type { MapDef } from '../../types/kivi.ts';
import type { TelemetryFrame } from '../../types/telemetry.ts';
import type { MapConfirmationReport } from '../../lib/confidenceProvenanceContract.ts';
import { isAcceptedClassification } from '../../lib/ruleMatchingContract.ts';
import type {
  CanonicalMapIdentity,
  DefinitionMaturityState,
  DefinitionVerificationReport,
  GeneratedMapDraft,
  KiviNativeDefinitionDocument,
  MapRelationshipKind,
  MapRelationshipRecord,
  NormalizedMapLabel,
  ScalingAlternative,
  TelemetryChannelSample,
  TelemetryCorroborationInput,
} from '../../lib/bridge/scannerV3Bridge.ts';
import type { BlindTable, MapClassification } from '../../lib/workbenchBridge.ts';
import {
  blindTableToMapDef,
  filterCleanBlindEntriesForWorkspace,
  normalizeBlindCategoryName,
} from '../modals/calibrationWorkbenchController.ts';

export interface MaturityBadgeMeta {
  label: string;
  className: string;
  tooltip: string;
}

/**
 * Formats a DefinitionMaturityState badge using non-color-only text and semantic tokens.
 * Green styling is strictly reserved for `oem_authenticated`; unverified/draft/user-reviewed
 * hypotheses never present themselves as OEM-confirmed.
 */
export function formatMaturityBadge(maturity: DefinitionMaturityState): MaturityBadgeMeta {
  switch (maturity) {
    case 'oem_authenticated':
      return {
        label: 'OEM Authenticated',
        className: 'border-kiviGreen/50 bg-kiviGreen/15 text-kiviGreen',
        tooltip: 'Verified against an authoritative Tier A OEM reference source.',
      };
    case 'user_reviewed_draft':
      return {
        label: 'User Reviewed Draft',
        className: 'border-kiviAccent/50 bg-kiviAccent/15 text-kiviAccent',
        tooltip: 'Human-reviewed draft; not equivalent to OEM factory documentation.',
      };
    case 'live_read_only_corroborated':
      return {
        label: 'Telemetry Corroborated (RO)',
        className: 'border-kiviAccent/50 bg-kiviAccent/15 text-kiviAccent',
        tooltip: 'Corroborated from recorded read-only telemetry logs (max offline/RO ceiling).',
      };
    case 'cross_rom_corroborated':
      return {
        label: 'Cross-ROM Corroborated',
        className: 'border-kiviAccent/40 bg-kiviAccent/10 text-kiviAccent',
        tooltip: 'Structurally corroborated across multiple peer ROMs of the same calibration family.',
      };
    case 'structurally_verified':
      return {
        label: 'Structurally Verified',
        className: 'border-kiviBorder bg-kiviElevated text-kiviInk',
        tooltip: 'Passed offline bounds, stride, axis, and finite decode checks.',
      };
    case 'rejected_or_conflicting':
      return {
        label: 'Rejected / Conflicting',
        className: 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed',
        tooltip: 'Rejected manually or blocked by a structural or semantic contradiction.',
      };
    case 'raw_candidate':
      return {
        label: 'Raw Candidate',
        className: 'border-kiviBorder bg-kiviSurface text-kiviSecondary',
        tooltip: 'Raw blind discovery prior to draft verification.',
      };
    case 'unverified_draft':
    default:
      return {
        label: 'Unverified Draft',
        className: 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn',
        tooltip: 'Generated structural draft with unverified unit and semantic hypotheses.',
      };
  }
}

export interface CandidateRelationshipBadge {
  count: number;
  primaryKind: MapRelationshipKind;
  label: string;
  requiresReview: boolean;
  explanation: string;
}

function relationshipShortLabel(kind: MapRelationshipKind): string {
  switch (kind) {
    case 'EXACT_DUPLICATE':
      return 'Exact Dup';
    case 'SAME_DATA_DIFFERENT_ADDRESS':
      return 'Same Data';
    case 'SAME_ADDRESS_DIFFERENT_LAYOUT':
      return 'Alt Layout';
    case 'OVERLAPPING_CANDIDATE':
      return 'Overlap';
    case 'POSSIBLE_ALIAS':
      return 'Possible Alias';
    case 'SAME_NAME_DIFFERENT_MAP':
      return 'Same Name';
    case 'SAME_MAP_DIFFERENT_NAME':
      return 'Renamed Copy';
    case 'AXIS_SHARED':
      return 'Shared Axis';
    case 'MIRRORED_OR_COPY_CANDIDATE':
      return 'Mirrored Copy';
    case 'DISTINCT_MAP':
      return 'Distinct';
    case 'INSUFFICIENT_EVIDENCE':
    default:
      return 'Needs Evidence';
  }
}

export function summarizeCandidateRelationships(
  relationships: readonly MapRelationshipRecord[] | undefined | null,
  canonicalKey: string | undefined | null
): CandidateRelationshipBadge | null {
  if (!relationships || !canonicalKey) return null;
  const matching = relationships.filter(
    (r) =>
      r.relationship !== 'DISTINCT_MAP' &&
      (r.left_key === canonicalKey || r.right_key === canonicalKey)
  );
  if (matching.length === 0) return null;
  const primary = matching[0];
  return {
    count: matching.length,
    primaryKind: primary.relationship,
    label:
      matching.length > 1
        ? `${relationshipShortLabel(primary.relationship)} (${matching.length})`
        : relationshipShortLabel(primary.relationship),
    requiresReview: matching.some((m) => m.requires_human_review),
    explanation: primary.explanation,
  };
}

export interface DraftSourceEntry {
  table: BlindTable;
  classification: MapClassification | null;
  confirmation?: MapConfirmationReport | null;
  structure_diagnostics?: {
    is_column_major?: boolean;
    packed_bitfield_suspected?: boolean;
    has_high_erasure_fraction?: boolean;
  } | null;
  canonical_identity?: (Partial<CanonicalMapIdentity> & { canonical_key?: string; is_column_major?: boolean }) | null;
  normalized_label?: (Partial<NormalizedMapLabel> & { folder_group?: string; semantic_category?: string; normalized_display_name?: string }) | null;
}

export function buildBrowserFallbackDraft(
  entries: readonly DraftSourceEntry[],
  romSha256: string,
  romSize: number,
  ecuFamily: string,
  relationships: readonly MapRelationshipRecord[] = [],
  title?: string
): KiviNativeDefinitionDocument {
  const drafts: GeneratedMapDraft[] = entries.map((entry, idx) => {
    const t = entry.table;
    const baseMap = blindTableToMapDef(
      {
        table: t,
        classification: entry.classification,
        confirmation: entry.confirmation ?? null,
        structure_diagnostics: entry.structure_diagnostics ?? null,
        canonical_identity: entry.canonical_identity ?? null,
        normalized_label: entry.normalized_label ?? null,
      },
      idx
    );
    const canonKey =
      entry.canonical_identity?.canonical_key ?? `local_${baseMap.id}`;
    const accepted = isAcceptedClassification(entry.classification)
      ? entry.classification
      : null;
    const isUnknown = !accepted || entry.classification?.status !== 'matched';
    const category = isUnknown
      ? 'Unknown / Unclassified'
      : normalizeBlindCategoryName(accepted.category || 'Unknown / Unclassified');

    const mapDef: MapDef = {
      ...baseMap,
      category: baseMap.category,
      origin: 'blind_draft',
      scaling: {
        equation: 'X',
        unit: '',
        decimals: t.suggested_scaling?.decimals ?? 2,
      },
    };

    const alternatives: ScalingAlternative[] = [];
    if (accepted && (accepted.unit || (accepted.equation && accepted.equation !== 'X'))) {
      alternatives.push({
        equation: accepted.equation || 'X',
        unit: accepted.unit || null,
        decimals: accepted.decimals,
        source: `rulepack:${accepted.rule_id}`,
        rationale: accepted.rationale,
        corroborated: false,
      });
    }
    if (
      t.suggested_scaling &&
      (t.suggested_scaling.unit || t.suggested_scaling.equation !== 'X')
    ) {
      alternatives.push({
        equation: t.suggested_scaling.equation || 'X',
        unit: t.suggested_scaling.unit || null,
        decimals: t.suggested_scaling.decimals ?? 2,
        source: 'blind_range_heuristic',
        rationale: t.suggested_scaling.rationale,
        corroborated: false,
      });
    }

    const identity: CanonicalMapIdentity = {
      canonical_key: canonKey,
      absolute_address: entry.canonical_identity?.absolute_address ?? t.address,
      normalized_address: entry.canonical_identity?.normalized_address ?? t.address,
      rows: entry.canonical_identity?.rows ?? t.rows,
      cols: entry.canonical_identity?.cols ?? t.cols,
      dimensionality: entry.canonical_identity?.dimensionality ?? (t.is_curve || t.rows <= 1 ? 1 : 2),
      element_count: entry.canonical_identity?.element_count ?? t.rows * t.cols,
      dtype: entry.canonical_identity?.dtype ?? mapDef.dtype,
      is_signed: entry.canonical_identity?.is_signed ?? Boolean(t.is_signed),
      little_endian: entry.canonical_identity?.little_endian ?? t.little_endian,
      is_curve: entry.canonical_identity?.is_curve ?? Boolean(t.is_curve),
      is_column_major: entry.canonical_identity?.is_column_major ?? Boolean(mapDef.column_major),
      major_stride_bits: entry.canonical_identity?.major_stride_bits ?? t.major_stride_bits,
      minor_stride_bits: entry.canonical_identity?.minor_stride_bits ?? t.minor_stride_bits,
      byte_span_end:
        entry.canonical_identity?.byte_span_end ??
        t.address + t.rows * t.cols * Math.max(1, Math.floor(t.cell_bits / 8)),
      detector_source: entry.canonical_identity?.detector_source ?? (t.detector_source || 'blind_v3'),
    };

    const normalizedLabel: NormalizedMapLabel = {
      canonical_identity_key: canonKey,
      raw_detected_name: entry.normalized_label?.raw_detected_name ?? t.label,
      normalized_display_name: entry.normalized_label?.normalized_display_name ?? baseMap.name,
      normalized_stem: entry.normalized_label?.normalized_stem ?? t.label.toLowerCase(),
      semantic_category: entry.normalized_label?.semantic_category ?? category,
      folder_group: entry.normalized_label?.folder_group ?? `Auto-Detected / ${category}`,
      original_rule_label: entry.normalized_label?.original_rule_label ?? accepted?.role_name ?? null,
      user_reviewed_label: entry.normalized_label?.user_reviewed_label ?? null,
      category_source: entry.normalized_label?.category_source ?? (accepted ? 'GENERIC_RULE_LABEL' : 'UNCLASSIFIED'),
      category_confidence: entry.normalized_label?.category_confidence ?? (accepted ? 0.5 : 0.0),
    };

    // A conflicting classification is as unloadable as a contradicted
    // confirmation; omitting it let conflict maps into `workspace_maps`.
    const contradicted =
      entry.confirmation?.outcome === 'contradicted' ||
      entry.confirmation?.layer2_structural_gate_ok === false ||
      entry.classification?.status === 'conflict' ||
      entry.classification?.rule_id === 'M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD' ||
      entry.confirmation?.decision_rule_id === 'M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD' ||
      entry.structure_diagnostics?.packed_bitfield_suspected === true ||
      entry.structure_diagnostics?.has_high_erasure_fraction === true ||
      t.is_flat === true;

    return {
      canonical_identity: identity,
      normalized_label: normalizedLabel,
      maturity: contradicted ? 'rejected_or_conflicting' : 'unverified_draft',
      map_def: mapDef,
      scaling_inference: {
        equation: 'X',
        unit: null,
        decimals: t.suggested_scaling?.decimals ?? 2,
        is_corroborated: false,
        alternatives,
        uncertainty_flags: ['scaling_raw_default_uncorroborated', 'unit_uncorroborated'],
      },
      semantic_hypothesis: {
        role_name: accepted?.role_name ?? baseMap.name,
        category,
        rule_id: accepted?.rule_id ?? null,
        has_conflict: entry.classification?.status === 'conflict',
        is_ambiguous: entry.classification?.status === 'ambiguous',
        rationale: entry.classification?.rationale ?? 'Heuristic blind candidate',
      },
      user_edited: false,
      user_notes: null,
      evidence_records: entry.confirmation?.evidence_records ?? [],
    };
  });

  const cleanEntrySet = new Set(filterCleanBlindEntriesForWorkspace(entries, relationships));

  return {
    format_id: 'kivi_native_definition',
    schemaVersion: 2,
    title: title?.trim() || `kiviTuner Draft Definition (${ecuFamily || 'Unknown ECU'})`,
    generator_version: '0.1.15',
    rom_sha256: romSha256,
    rom_size: romSize,
    ecu_family: ecuFamily || 'Unknown ECU',
    mcu_arch: 'Unknown',
    generated_at_epoch_ms: Date.now(),
    maps: drafts,
    // Only verified-clean, deduplicated maps may be loaded straight into Map
    // Explorer. Rejected/conflicting and suppressed duplicate drafts stay visible
    // in `maps` for review but must not be bulk-loaded.
    workspace_maps: drafts
      .filter((d, idx) => d.maturity !== 'rejected_or_conflicting' && cleanEntrySet.has(entries[idx]))
      .map((d) => d.map_def),
    relationships: [...relationships],
    warnings:
      drafts.length === 0
        ? ['No Blind V3 candidate tables available to generate definition draft.']
        : [],
  };
}

export function verifyBrowserFallbackDraft(
  doc: KiviNativeDefinitionDocument,
  romSize: number
): DefinitionVerificationReport {
  const issues: NonNullable<DefinitionVerificationReport['issues']> = [];
  let passedCount = 0;
  let errorCount = 0;
  let warningCount = 0;

  for (const draft of doc.maps) {
    const m = draft.map_def;
    const elemBytes = m.dtype === 'u8' || m.dtype === 'i8' ? 1 : m.dtype === 'u16' || m.dtype === 'i16' ? 2 : 4;
    const endByte = m.address + m.rows * m.cols * elemBytes;
    if (m.rows <= 0 || m.cols <= 0 || (romSize > 0 && endByte > romSize)) {
      errorCount += 1;
      issues.push({
        severity: 'error',
        kind: 'structural',
        code: 'structural_decode_or_bounds_error',
        map_id: m.id,
        canonical_key: draft.canonical_identity.canonical_key,
        message: `Map '${m.name}' span (0x${m.address.toString(16).toUpperCase()}..0x${endByte.toString(16).toUpperCase()}) exceeds ROM size ${romSize}`,
      });
    } else {
      passedCount += 1;
      if (draft.maturity === 'unverified_draft' || draft.maturity === 'raw_candidate') {
        draft.maturity = 'structurally_verified';
      }
    }
    if (draft.maturity === 'oem_authenticated') {
      errorCount += 1;
      warningCount += 0;
      issues.push({
        severity: 'error',
        kind: 'anti_circularity',
        code: 'unfounded_oem_authenticated_claim',
        map_id: m.id,
        canonical_key: draft.canonical_identity.canonical_key,
        message: 'Browser fallback draft cannot claim OEM authentication.',
      });
    }
  }

  return {
    rom_sha256: doc.rom_sha256,
    rom_size: romSize,
    total_maps: doc.maps.length,
    passed_count: passedCount,
    warning_count: warningCount,
    error_count: errorCount,
    passed: errorCount === 0,
    issues,
  };
}

export function summarizeTelemetryHistoryForCorroboration(
  history: readonly TelemetryFrame[],
  sessionId?: string | null
): TelemetryCorroborationInput[] {
  const realFrames = history.filter(
    (f) => !f.is_simulated && !f.status_flags?.stale_sample && !f.status_flags?.communication_fault
  );
  if (realFrames.length < 5) {
    return [];
  }
  const channelSpecs: Array<{
    channel_name: string;
    unit: string;
    pick: (f: TelemetryFrame) => number;
  }> = [
    { channel_name: 'Engine_RPM', unit: 'rpm', pick: (f) => f.rpm },
    { channel_name: 'TPS_Load', unit: '%', pick: (f) => f.tps },
    { channel_name: 'MAP_kPa', unit: 'kPa', pick: (f) => f.map_kpa },
    { channel_name: 'ECT_C', unit: 'degC', pick: (f) => f.ect_c },
    { channel_name: 'IAT_C', unit: 'degC', pick: (f) => f.iat_c },
  ];
  const channels: TelemetryChannelSample[] = [];
  for (const spec of channelSpecs) {
    let minVal = Number.POSITIVE_INFINITY;
    let maxVal = Number.NEGATIVE_INFINITY;
    let count = 0;
    for (const f of realFrames) {
      const val = spec.pick(f);
      if (Number.isFinite(val)) {
        if (val < minVal) minVal = val;
        if (val > maxVal) maxVal = val;
        count += 1;
      }
    }
    if (count >= 5 && maxVal > minVal) {
      channels.push({
        channel_name: spec.channel_name,
        unit: spec.unit,
        min_value: minVal,
        max_value: maxVal,
        sample_count: count,
      });
    }
  }
  if (channels.length === 0) {
    return [];
  }
  return [
    {
      log_id: sessionId?.trim() || 'recorded_datalog_session',
      recorded_at_ms: realFrames[0]?.timestamp_ms ?? null,
      channels,
    },
  ];
}
