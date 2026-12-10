import type { MapDef } from '../../types/kivi.ts';
import type { MapConfirmationOutcome } from '../../lib/confidenceProvenanceContract.ts';
import type { TableVerifyStatus } from '../../lib/pairVerifyLocal.ts';

export type MapRowStatusKind =
  | 'conflict'
  | 'contradicted'
  | 'axis_invalid'
  | 'stale'
  | 'needs_review'
  | 'modified'
  | 'verified'
  | 'blind_draft'
  | 'custom'
  | 'default';

export type MapStatusTone = 'danger' | 'warn' | 'accent' | 'ok' | 'neutral';

export interface MapStatusPresentation {
  kind: MapRowStatusKind;
  label: string;
  shortLabel: string;
  tone: MapStatusTone;
  badgeClasses: string;
  dotClass: string;
  reason?: string;
}

export interface MapStatusSignals {
  diagStatus?: TableVerifyStatus | null;
  diagReason?: string | null;
  confirmationOutcome?: MapConfirmationOutcome | null;
  isModified?: boolean;
}

const TONE_BADGE_CLASSES: Record<MapStatusTone, string> = {
  danger: 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed',
  warn: 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn',
  accent: 'border-kiviAccent/50 bg-kiviAccent/15 text-kiviAccent',
  ok: 'border-kiviGreen/50 bg-kiviGreen/15 text-kiviGreen',
  neutral: 'border-kiviBorder bg-kiviSurface text-kiviSecondary',
};

const TONE_DOT_CLASSES: Record<MapStatusTone, string> = {
  danger: 'bg-kiviRed',
  warn: 'bg-kiviWarn',
  accent: 'bg-kiviAccent',
  ok: 'bg-kiviGreen',
  neutral: 'bg-kiviMuted',
};

export function hasUnresolvedMapConflict(map: MapDef): boolean {
  return (map.conflict_records ?? []).some((c) => !c.resolved);
}

export function isMapVerificationStale(map: MapDef): boolean {
  return Boolean(map.verification_stamp?.stale);
}

export function isBlindDraftOrigin(origin?: MapDef['origin']): boolean {
  return (
    origin === 'blind_v3' ||
    origin === 'blind_draft' ||
    origin === 'blind_scan' ||
    origin === 'zero_xdf'
  );
}

export function resolveMapStatusPresentation(
  map: MapDef,
  signals: MapStatusSignals = {}
): MapStatusPresentation {
  const unresolvedConflict = (map.conflict_records ?? []).find((c) => !c.resolved);
  if (unresolvedConflict) {
    return {
      kind: 'conflict',
      label: 'Conflict',
      shortLabel: 'Conflict',
      tone: 'danger',
      badgeClasses: TONE_BADGE_CLASSES.danger,
      dotClass: TONE_DOT_CLASSES.danger,
      reason: unresolvedConflict.reason,
    };
  }

  const diag = signals.diagStatus ?? null;
  const conf = signals.confirmationOutcome ?? null;
  if (diag === 'axis_invalid' || diag === 'out_of_range') {
    const label = diag === 'out_of_range' ? 'Out of Range' : 'Axis Warning';
    const shortLabel = diag === 'out_of_range' ? 'OOB' : 'Axis';
    return {
      kind: 'axis_invalid',
      label,
      shortLabel,
      tone: 'danger',
      badgeClasses: TONE_BADGE_CLASSES.danger,
      dotClass: TONE_DOT_CLASSES.danger,
      reason: signals.diagReason ?? undefined,
    };
  }
  if (conf === 'contradicted') {
    return {
      kind: 'contradicted',
      label: 'Contradicted',
      shortLabel: 'Contra',
      tone: 'danger',
      badgeClasses: TONE_BADGE_CLASSES.danger,
      dotClass: TONE_DOT_CLASSES.danger,
      reason:
        signals.diagReason ?? 'Candidate failed structural or semantic confirmation checks',
    };
  }

  const stamp = map.verification_stamp;
  if (stamp?.stale) {
    const reasons = (stamp.stale_reasons ?? []).join(', ');
    return {
      kind: 'stale',
      label: 'Stale Check',
      shortLabel: 'Stale',
      tone: 'warn',
      badgeClasses: TONE_BADGE_CLASSES.warn,
      dotClass: TONE_DOT_CLASSES.warn,
      reason: reasons || stamp.reason || 'Verification predates recent edits',
    };
  }

  if (diag === 'noisy' || diag === 'flat_constant' || diag === 'flat_erasure' || conf === 'ambiguous') {
    const label =
      diag === 'noisy'
        ? 'Noisy Surface'
        : diag === 'flat_erasure'
          ? 'Erased (FF)'
          : diag === 'flat_constant'
            ? 'Constant Fill'
            : 'Needs Review';
    return {
      kind: 'needs_review',
      label,
      shortLabel: 'Review',
      tone: 'warn',
      badgeClasses: TONE_BADGE_CLASSES.warn,
      dotClass: TONE_DOT_CLASSES.warn,
      reason: signals.diagReason ?? undefined,
    };
  }

  if (signals.isModified) {
    return {
      kind: 'modified',
      label: 'Modified',
      shortLabel: 'Edited',
      tone: 'accent',
      badgeClasses: TONE_BADGE_CLASSES.accent,
      dotClass: TONE_DOT_CLASSES.accent,
      reason: 'Buffer values differ from loaded baseline',
    };
  }

  if (isBlindDraftOrigin(map.origin) && conf !== 'confirmed_match') {
    return {
      kind: 'blind_draft',
      label: 'Auto Draft',
      shortLabel: 'Draft',
      tone: 'warn',
      badgeClasses: TONE_BADGE_CLASSES.warn,
      dotClass: TONE_DOT_CLASSES.warn,
      reason: 'Heuristically discovered candidate; review before tuning',
    };
  }

  const stampVerified = stamp != null && !stamp.stale && stamp.status === 'smooth';
  if (diag === 'smooth' || stampVerified || conf === 'confirmed_match') {
    return {
      kind: 'verified',
      label: 'Verified',
      shortLabel: 'OK',
      tone: 'ok',
      badgeClasses: TONE_BADGE_CLASSES.ok,
      dotClass: TONE_DOT_CLASSES.ok,
      reason: signals.diagReason ?? stamp?.reason ?? undefined,
    };
  }

  if (map.origin === 'custom' || map.origin === 'diff_inferred') {
    return {
      kind: 'custom',
      label: 'Custom',
      shortLabel: 'Custom',
      tone: 'neutral',
      badgeClasses: TONE_BADGE_CLASSES.neutral,
      dotClass: TONE_DOT_CLASSES.accent,
    };
  }

  return {
    kind: 'default',
    label: 'Definition',
    shortLabel: 'Def',
    tone: 'neutral',
    badgeClasses: TONE_BADGE_CLASSES.neutral,
    dotClass: TONE_DOT_CLASSES.neutral,
  };
}

export function formatSourceFormatTag(sourceFormat: string): string {
  switch (sourceFormat.trim().toLowerCase()) {
    case 'xdf':
      return 'XDF';
    case 'csv_xdf':
      return 'CSV';
    case 'a2l':
      return 'A2L';
    case 'damos':
      return 'DAMOS';
    case 'ecu_xml':
      return 'ECU XML';
    case 'ecu_ini':
      return 'ECU INI';
    case 'kp_binary':
    case 'kp_text':
      return 'WinOLS KP';
    case 'ols':
      return 'OLS';
    case 'kivi_json':
      return 'kivi.json';
    case 'blind_v3':
      return 'Blind V3';
    case 'blind_v2':
    case 'blind_scan':
      return 'Blind V2';
    case 'blind_draft':
      return 'Blind Draft';
    case 'zero_xdf':
      return 'Zero-XDF';
    case 'custom':
      return 'Custom';
    case 'diff_inferred':
      return 'Diff';
    case 'definition':
      return 'Definition';
    case 'ported':
      return 'Ported';
    default:
      return sourceFormat.toUpperCase();
  }
}

export function formatMapGeometryLabel(map: MapDef): '2D' | '1D' | '1x1' {
  const rows = Math.max(1, map.rows);
  const cols = Math.max(1, map.cols);
  if (rows === 1 && cols === 1) return '1x1';
  if (rows > 1 && cols > 1) return '2D';
  return '1D';
}
