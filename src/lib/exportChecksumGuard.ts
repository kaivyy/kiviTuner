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
