export type ChecksumCoverage = 'full' | 'partial' | 'experimental' | 'unverified';

export interface ExportChecksumAssessmentInput {
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage?: ChecksumCoverage;
  flasherMayBeRequired?: boolean;
  xdfChecksumCount: number;
  undoCount: number;
}

export interface ExportChecksumAssessment {
  state: 'valid' | 'partial' | 'invalid' | 'unchecked';
  coverage: ChecksumCoverage;
  headline: string;
  detail: string;
  requiresConfirmation: boolean;
  exportNoticeMessage: (filename: string) => string;
  exportNoticeTone: 'success' | 'warning';
}

export function assessExportChecksum(
  input: ExportChecksumAssessmentInput
): ExportChecksumAssessment {
  const {
    checksumStatus,
    checksumAlgorithmName,
    checksumNotice,
    checksumCoverage,
    flasherMayBeRequired = false,
    xdfChecksumCount,
    undoCount,
  } = input;
  const algoLabel =
    checksumAlgorithmName?.trim() || (xdfChecksumCount > 0 ? `${xdfChecksumCount} blok XDF` : 'Auto');
  const resolvedCoverage: ChecksumCoverage =
    checksumCoverage ?? (checksumStatus === 'valid' ? 'full' : 'unverified');

  if (
    checksumStatus === 'valid' &&
    (resolvedCoverage === 'partial' || resolvedCoverage === 'experimental' || flasherMayBeRequired)
  ) {
    const tierLabel = resolvedCoverage === 'experimental' ? 'EXPERIMENTAL' : 'PARSIAL';
    return {
      state: 'partial',
      coverage: resolvedCoverage,
      headline: `Checksum ${tierLabel} (${algoLabel})`,
      detail:
        checksumNotice ||
        'Sebagian checksum cocok, namun signature/RSA atau blok bootloader tertentu membutuhkan tool flash eksternal.',
      requiresConfirmation: true,
      exportNoticeMessage: (filename: string) =>
        `Export ${filename} selesai dengan PERINGATAN: cakupan checksum ${tierLabel} (${algoLabel}).`,
      exportNoticeTone: 'warning',
    };
  }

  if (checksumStatus === 'valid') {
    return {
      state: 'valid',
      coverage: resolvedCoverage,
      headline: `Checksum VALID (${algoLabel})`,
      detail: checksumNotice || 'Checksum ROM telah diverifikasi valid dan siap diekspor ke .bin.',
      requiresConfirmation: false,
      exportNoticeMessage: (filename: string) =>
        `Export berhasil: ${filename} (Checksum VALID: ${algoLabel})`,
      exportNoticeTone: 'success',
    };
  }

  if (checksumStatus === 'invalid') {
    return {
      state: 'invalid',
      coverage: resolvedCoverage,
      headline: 'Checksum ROM INVALID / belum cocok',
      detail:
        checksumNotice ||
        'Nilai checksum saat ini tidak cocok dengan isi ROM. Perbaiki checksum sebelum flashing ke ECU.',
      requiresConfirmation: true,
      exportNoticeMessage: (filename: string) =>
        `Export ${filename} selesai dengan PERINGATAN: checksum masih INVALID (${algoLabel}).`,
      exportNoticeTone: 'warning',
    };
  }

  const editHint =
    undoCount > 0
      ? `Terdapat ${undoCount} langkah edit yang belum diverifikasi ulang checksum-nya.`
      : 'Checksum belum pernah diverifikasi pada sesi ROM ini.';

  return {
    state: 'unchecked',
    coverage: resolvedCoverage,
    headline: 'Checksum belum dicek (UNCHECKED)',
    detail: `${editHint} Disarankan Verify atau Fix Checksum sebelum menulis ke ECU.`,
    requiresConfirmation: true,
    exportNoticeMessage: (filename: string) =>
      `Export ${filename} selesai dengan PERINGATAN: checksum BELUM DICEK (Unchecked).`,
    exportNoticeTone: 'warning',
  };
}

export interface ExportSaveDecision {
  canSaveDirect: boolean;
  requiresGuardModal: boolean;
}

export function resolveExportSaveDecision(
  hasRom: boolean,
  assessment: ExportChecksumAssessment
): ExportSaveDecision {
  if (!hasRom) {
    return { canSaveDirect: false, requiresGuardModal: false };
  }
  return {
    canSaveDirect: !assessment.requiresConfirmation,
    requiresGuardModal: assessment.requiresConfirmation,
  };
}

export interface OemChecksumReportSummaryInput {
  algorithm_id: string;
  algorithm_name: string;
  all_ok: boolean;
  coverage?: ChecksumCoverage;
  flasher_may_be_required?: boolean;
  notes?: string[];
}

export interface SummarizedOemReports<
  T extends OemChecksumReportSummaryInput = OemChecksumReportSummaryInput,
> {
  reports: T[];
  allOk: boolean;
  coLayered: boolean;
  primary: T;
  coverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  notice: string;
}

/**
 * Drops strictly superseded `partial` subsets (e.g. `bosch_multipoint` when `vag_me7xx_crc`
 * matches the same ME7.x image) while keeping additive co-layered checks intact.
 */
export function reconcileOemReports<T extends Pick<OemChecksumReportSummaryInput, 'algorithm_id'>>(
  reports: readonly T[]
): T[] {
  const hasVagMe7Full = reports.some((r) => r.algorithm_id === 'vag_me7xx_crc');
  if (!hasVagMe7Full) {
    return [...reports];
  }
  return reports.filter((r) => r.algorithm_id !== 'bosch_multipoint');
}

/**
 * Returns `true` when matched OEM reports represent additive co-layered checksum layers on the
 * same ECU (`bosch_multipoint` + `bosch_tricore_med17_auto`).
 */
export function areOemReportsCoLayered<
  T extends Pick<OemChecksumReportSummaryInput, 'algorithm_id'>,
>(reports: readonly T[]): boolean {
  if (reports.length <= 1) {
    return true;
  }
  if (reports.length === 2) {
    const sorted = [reports[0].algorithm_id, reports[1].algorithm_id].sort();
    return sorted[0] === 'bosch_multipoint' && sorted[1] === 'bosch_tricore_med17_auto';
  }
  return false;
}

/** Orders inner multipoint repairs before outer Bosch TriCore FADECAFE/ADD32 blocks. */
export function orderOemRepairIds(ids: readonly string[]): string[] {
  return [...ids].sort((a, b) => {
    const aInner = a === 'bosch_multipoint' ? 0 : 1;
    const bInner = b === 'bosch_multipoint' ? 0 : 1;
    return aInner - bInner;
  });
}

function extractOemSecurityNotes(reports: readonly OemChecksumReportSummaryInput[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const r of reports) {
    for (const raw of r.notes ?? []) {
      const note = raw.trim();
      if (!note || seen.has(note)) continue;
      if (/\b(rsa|tprot|flasher|signature)\b/i.test(note)) {
        seen.add(note);
        out.push(note);
      }
    }
  }
  return out;
}

export function summarizeOemReports<T extends OemChecksumReportSummaryInput>(
  rawReports: readonly T[],
  preferredAlgorithmId?: string | null
): SummarizedOemReports<T> | null {
  const reports = reconcileOemReports(rawReports);
  if (reports.length === 0) {
    return null;
  }
  const allOk = reports.every((r) => r.all_ok);
  const coLayered = areOemReportsCoLayered(reports);
  const primary =
    reports.find((r) => !r.all_ok) ??
    reports.find((r) => r.algorithm_id === preferredAlgorithmId) ??
    reports[0];

  const coverage: ChecksumCoverage = reports.some((r) => r.coverage === 'experimental')
    ? 'experimental'
    : reports.some((r) => r.coverage === 'partial')
      ? 'partial'
      : reports.every((r) => r.coverage === 'full')
        ? 'full'
        : 'unverified';

  const flasherMayBeRequired = reports.some((r) => Boolean(r.flasher_may_be_required));
  const label =
    reports.length > 1
      ? `${reports.map((r) => r.algorithm_name).join(' + ')} (${allOk ? 'valid' : `${reports.filter((r) => !r.all_ok).length} mismatch`})`
      : `${primary.algorithm_name} ${allOk ? 'valid' : 'mismatch'}`;

  const securityNotes = extractOemSecurityNotes(reports);
  const notice = securityNotes.length > 0 ? `${label} — ${securityNotes[0]}` : label;

  return {
    reports,
    allOk,
    coLayered,
    primary,
    coverage,
    flasherMayBeRequired,
    notice,
  };
}

export interface CombinedXdfOemRisk {
  status: 'valid' | 'invalid';
  coverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  notice: string;
}

/**
 * Combines XDF checksum verification results with OEM risk metadata so an XDF `<XDFCHECKSUM>`
 * rule never masks OEM RSA/TPROT partial coverage or flasher requirements before Save `.bin`.
 */
export function combineXdfWithOemRisk(input: {
  xdfOkCount: number;
  xdfTotalCount: number;
  oemSummary: SummarizedOemReports | null;
}): CombinedXdfOemRisk {
  const { xdfOkCount, xdfTotalCount, oemSummary } = input;
  const xdfAllOk = xdfTotalCount > 0 && xdfOkCount === xdfTotalCount;
  const oemAllOk = oemSummary ? oemSummary.allOk : true;
  const status: 'valid' | 'invalid' = xdfAllOk && oemAllOk ? 'valid' : 'invalid';

  let coverage: ChecksumCoverage = xdfAllOk ? 'full' : 'unverified';
  if (xdfAllOk && oemSummary && oemSummary.coverage !== 'full') {
    coverage = oemSummary.coverage;
  }

  const flasherMayBeRequired = Boolean(oemSummary?.flasherMayBeRequired);
  const baseXdfMsg = xdfAllOk
    ? `All ${xdfTotalCount} XDF checksum(s) valid`
    : `${xdfTotalCount - xdfOkCount} of ${xdfTotalCount} XDF checksum(s) mismatch`;

  let notice = baseXdfMsg;
  if (xdfAllOk && oemSummary) {
    if (!oemSummary.allOk) {
      notice = `${baseXdfMsg}, but OEM check failed: ${oemSummary.notice}`;
    } else if (flasherMayBeRequired || coverage !== 'full') {
      notice = `${baseXdfMsg} — ${oemSummary.notice}`;
    }
  }

  return {
    status,
    coverage,
    flasherMayBeRequired,
    notice,
  };
}
