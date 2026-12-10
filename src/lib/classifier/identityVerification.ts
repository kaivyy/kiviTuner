/**
 * ECU identity projection, non-circular MCU verification, and F-01 eligibility gates.
 */

import type { MapClassification } from '../workbenchBridge.ts';
import type {
  ClassifierIdentityContext,
  ClassifierIdentityState,
  CodeXrefArchSummary,
  CodeXrefCpuArch,
  EcuFingerprintLike,
  ExtremaRegion,
  HardwareMcuArch,
  IdentityRequirement,
  IdentityVerificationLike,
  McuArchVerificationState,
} from './classifierSchema.ts';
import {
  boundedGlobMatch,
  normaliseToken,
  validateWildcardSignature,
} from './signatureMatcher.ts';

function hasConcreteVariantEvidence(fp: EcuFingerprintLike): boolean {
  return (
    (fp.part_numbers?.length ?? 0) > 0 ||
    (fp.cal_ids?.length ?? 0) > 0 ||
    (fp.hw_numbers?.length ?? 0) > 0 ||
    (fp.sw_numbers?.length ?? 0) > 0
  );
}

function projectFingerprintState(fp: EcuFingerprintLike | null): ClassifierIdentityState {
  if (!fp) return 'unknown';
  if (fp.identity_status === 'conflict' || (fp.conflicts?.length ?? 0) > 0) {
    return 'conflict';
  }
  switch (fp.identity_status) {
    case 'confirmed':
      return hasConcreteVariantEvidence(fp) ? 'confirmed' : 'family_match_unverified';
    case 'tentative':
      return 'family_match_unverified';
    case 'unknown':
    default:
      return 'unknown';
  }
}

function expectedMcuArchesForFamily(family: string): readonly HardwareMcuArch[] | null {
  const fam = family.trim().toLowerCase();
  if (!fam || fam === 'unclassified binary') return null;
  if (fam.includes('shindengen rh850') || fam.includes('suzuki denso rh850')) return ['rh850'];
  if (fam.includes('shindengen v850')) return ['v850'];
  if (fam.includes('keihin')) return ['super_h'];
  if (
    fam.includes('edc17') ||
    fam.includes('med17') ||
    fam.includes('mevd17') ||
    fam.includes('me17') ||
    fam.includes('pcr2.1') ||
    fam.includes('msd80') ||
    fam.includes('msd81') ||
    fam.includes('msv80') ||
    fam.includes('msv90') ||
    fam.includes('sim2k-250') ||
    fam.includes('sim2k-260') ||
    fam.includes('sid208') ||
    fam.includes('sid209')
  )
    return ['tri_core'];
  if (
    fam.includes('edc15') ||
    fam.includes('msa15') ||
    fam.includes('me7') ||
    fam.includes('m1.5.5') ||
    fam.includes('m1.55') ||
    fam.includes('ems2000') ||
    fam.includes('sid801') ||
    fam.includes('sid804') ||
    fam.includes('bmw ms41') ||
    fam.includes('bmw ms42') ||
    fam.includes('bmw ms43')
  ) {
    return ['c166'];
  }
  if (
    fam.includes('m5.x') ||
    fam.includes('m3.8') ||
    fam.includes('m3.x') ||
    fam.includes('mp3.2') ||
    fam.includes('mp7.2')
  ) {
    return ['c166', 'mcs51'];
  }
  if (fam.includes('m2.x') || fam.includes('lh-jetronic') || fam.includes('mono')) return ['mcs51'];
  if (fam.includes('simos')) return ['c166', 'tri_core'];
  if (
    fam.includes('iaw 4lv') ||
    fam.includes('iaw 4mv') ||
    fam.includes('iaw 4tv') ||
    fam.includes('bmw mss54') ||
    fam.includes('gm p01') ||
    fam.includes('gm p59')
  )
    return ['m68k'];
  if (
    fam.includes('superh') ||
    fam.includes('sh705') ||
    fam.includes('sh725') ||
    fam.includes('dcm3.7')
  )
    return ['super_h'];
  return null;
}

export function expectedCpuArchesForFamily(family: string): readonly CodeXrefCpuArch[] | null {
  const fam = family.trim().toLowerCase();
  if (!fam || fam === 'unclassified binary') return null;
  if (fam.includes('rh850') || fam.includes('v850')) return ['rh850_v850'];
  if (fam.includes('mg1') || fam.includes('md1')) return ['tricore', 'power_pc_vle'];
  if (
    fam.includes('edc16') ||
    fam.includes('med9') ||
    fam.includes('me9') ||
    fam.includes('ms45') ||
    fam.includes('ppd1') ||
    fam.includes('msv70') ||
    fam.includes('mss70') ||
    fam.includes('gm e38') ||
    fam.includes('gm e39') ||
    fam.includes('gm e78')
  ) {
    return ['power_pc_book_e'];
  }
  if (fam.includes('gm e92')) return ['power_pc_vle'];
  if (
    fam.includes('edc17') ||
    fam.includes('med17') ||
    fam.includes('me17') ||
    fam.includes('mevd17') ||
    fam.includes('pcr2.1') ||
    fam.includes('msd80') ||
    fam.includes('msd81') ||
    fam.includes('msv80') ||
    fam.includes('msv90') ||
    fam.includes('sim2k-250') ||
    fam.includes('sim2k-260') ||
    fam.includes('sid208') ||
    fam.includes('sid209')
  ) {
    return ['tricore'];
  }
  // Keihin must be checked before the generic SuperH bucket: Honda PGM-FI
  // spans Renesas SuperH (SH7055/SH7058/SH7254) *and* PowerPC e200/Book-E
  // (MPC55xx/SPC56). Rust already allows all three; returning only `super_h`
  // made TS mark PowerPC Keihin binaries (e.g. CBR500R MGZ) as an ISA conflict.
  if (fam.includes('keihin')) {
    return ['super_h', 'power_pc_vle', 'power_pc_book_e'];
  }
  if (
    fam.includes('superh') ||
    fam.includes('sh705') ||
    fam.includes('sh725') ||
    fam.includes('dcm3.7')
  ) {
    return ['super_h'];
  }
  if (
    fam.includes('edc15') ||
    fam.includes('msa15') ||
    fam.includes('me7') ||
    fam.includes('ems2000') ||
    fam.includes('sid801') ||
    fam.includes('sid804') ||
    fam.includes('bmw ms41') ||
    fam.includes('bmw ms42') ||
    fam.includes('bmw ms43')
  ) {
    return ['c166'];
  }
  if (
    fam.includes('iaw 4lv') ||
    fam.includes('iaw 4mv') ||
    fam.includes('iaw 4tv') ||
    fam.includes('bmw mss54') ||
    fam.includes('gm p01') ||
    fam.includes('gm p59')
  ) {
    return ['m68k'];
  }
  return null;
}

export function detectIdentityIsaContradiction(
  fp: EcuFingerprintLike | null,
  mcuArch: HardwareMcuArch,
  xref: CodeXrefArchSummary | null = null,
  romLen: number | null = null
): string | null {
  if (!fp || fp.identity_status === 'unknown') return null;
  const famLc = fp.family.trim().toLowerCase();
  if (!famLc || famLc === 'unclassified binary') return null;

  if (famLc.includes('edc16') || famLc.includes('med9') || famLc.includes('me9')) {
    const tricoreXref = xref != null && xref.arch === 'tricore' && xref.confidence_pairs >= 50;
    const mg1Size = romLen != null && romLen >= 0x70_0000;
    if (tricoreXref || (mcuArch === 'tri_core' && mg1Size)) {
      return `ISA/size contradiction: fingerprint '${fp.family}' is PowerPC/MPC5xx-era, inconsistent with TriCore/8MiB binary evidence`;
    }
  }

  const expectedCpus = expectedCpuArchesForFamily(fp.family);
  if (
    expectedCpus &&
    xref &&
    xref.arch !== 'none' &&
    xref.confidence_pairs >= 50 &&
    !expectedCpus.includes(xref.arch)
  ) {
    return `ISA contradiction: independent code_xref ${xref.arch} (${xref.confidence_pairs} pairs) conflicts with family '${fp.family}'`;
  }
  return null;
}

export function reconcileFingerprintWithIsa(
  fp: EcuFingerprintLike,
  mcuArch: HardwareMcuArch,
  xref: CodeXrefArchSummary | null = null,
  romLen: number | null = null
): EcuFingerprintLike {
  const reason = detectIdentityIsaContradiction(fp, mcuArch, xref, romLen);
  if (!reason) return fp;
  const conflicts = [...(fp.conflicts ?? [])];
  if (!conflicts.includes(reason)) conflicts.push(reason);
  return {
    ...fp,
    conflicts,
    identity_status: 'conflict',
    confidence: Math.min(fp.confidence ?? 0.35, 0.35),
  };
}

export function mcuArchIsFamilyDerivedOnly(mcuArch: HardwareMcuArch): boolean {
  return mcuArch === 'rh850' || mcuArch === 'v850';
}

export function mcuArchMatchesCodeXref(
  mcuArch: HardwareMcuArch,
  cpuArch: CodeXrefCpuArch
): boolean {
  return (
    (mcuArch === 'tri_core' && cpuArch === 'tricore') ||
    (mcuArch === 'super_h' && cpuArch === 'super_h') ||
    (mcuArch === 'c166' && cpuArch === 'c166') ||
    ((mcuArch === 'rh850' || mcuArch === 'v850') && cpuArch === 'rh850_v850') ||
    ((mcuArch === 'arm_cortex_m' || mcuArch === 'arm_cortex_r') && cpuArch === 'arm_cortex') ||
    (mcuArch === 'm68k' && cpuArch === 'm68k')
  );
}

export function classifyMcuArchVerificationWithXref(
  fingerprint: EcuFingerprintLike | null,
  mcuArch: HardwareMcuArch,
  xref?: CodeXrefArchSummary | null
): McuArchVerificationState {
  if (detectIdentityIsaContradiction(fingerprint, mcuArch, xref ?? null, null)) {
    return 'contradicts_family';
  }
  if (mcuArch === 'unknown') return 'unknown';
  if (!fingerprint || fingerprint.identity_status === 'unknown') return 'unverified_raw';
  const expected = expectedMcuArchesForFamily(fingerprint.family);
  if (expected === null) return 'unverified_raw';
  if (!expected.includes(mcuArch)) return 'contradicts_family';
  if (mcuArchIsFamilyDerivedOnly(mcuArch)) {
    const corroborated =
      xref != null && xref.confidence_pairs > 0 && mcuArchMatchesCodeXref(mcuArch, xref.arch);
    return corroborated ? 'independently_corroborated' : 'derived_from_same_signal';
  }
  return 'independently_corroborated';
}

export function classifyMcuArchVerification(
  fingerprint: EcuFingerprintLike | null,
  mcuArch: HardwareMcuArch
): McuArchVerificationState {
  return classifyMcuArchVerificationWithXref(fingerprint, mcuArch, null);
}

export function matchesMcuArch(
  ctx: ClassifierIdentityContext,
  allowed: readonly HardwareMcuArch[]
): boolean {
  if (ctx.mcu_arch === 'unknown') return false;
  const verState =
    ctx.mcu_arch_verified ?? classifyMcuArchVerification(ctx.fingerprint, ctx.mcu_arch);
  return verState !== 'contradicts_family' && allowed.includes(ctx.mcu_arch);
}

export function projectIdentityContextFromFingerprint(
  fingerprint: EcuFingerprintLike | null,
  mcuArch: HardwareMcuArch = 'unknown',
  romLen: number | null = null,
  identityVerification: IdentityVerificationLike | null = null,
  xref: CodeXrefArchSummary | null = null
): ClassifierIdentityContext {
  const conflicts: string[] = [];
  if (fingerprint) {
    for (const c of fingerprint.conflicts ?? []) {
      if (!conflicts.includes(c)) conflicts.push(c);
    }
    if (fingerprint.identity_status === 'conflict' && conflicts.length === 0) {
      conflicts.push(
        `Conflicting ECU signatures detected for ${fingerprint.manufacturer} ${fingerprint.family}`
      );
    }
  }
  if (identityVerification && identityVerification.status === 'conflict') {
    const msg = identityVerification.conflict_detail?.trim() || identityVerification.reason;
    if (!conflicts.includes(msg)) conflicts.push(msg);
  }
  const isaContradiction = detectIdentityIsaContradiction(fingerprint, mcuArch, xref, romLen);
  if (isaContradiction && !conflicts.includes(isaContradiction)) {
    conflicts.push(isaContradiction);
  }

  const fpState = projectFingerprintState(fingerprint);
  let identityState: ClassifierIdentityState;
  if (conflicts.length > 0 || fpState === 'conflict') {
    identityState = 'conflict';
  } else if (identityVerification) {
    switch (identityVerification.status) {
      case 'conflict':
        identityState = 'conflict';
        break;
      case 'family_match_unverified':
        identityState = 'family_match_unverified';
        break;
      case 'confirmed':
        identityState =
          fpState === 'family_match_unverified' ? 'family_match_unverified' : 'confirmed';
        break;
      case 'unknown':
      default:
        identityState = fpState;
        break;
    }
  } else {
    identityState = fpState;
  }

  const mcuArchVerified =
    identityState === 'conflict' && isaContradiction
      ? 'contradicts_family'
      : classifyMcuArchVerificationWithXref(fingerprint, mcuArch, xref);

  return {
    identity_state: identityState,
    fingerprint,
    mcu_arch: mcuArch,
    mcu_arch_verified: mcuArchVerified,
    rom_len: romLen,
    identity_verification: identityVerification,
    conflicts,
  };
}

export function allowsRequirement(
  ctx: ClassifierIdentityContext,
  req: IdentityRequirement
): string | null {
  switch (ctx.identity_state) {
    case 'confirmed':
      return null;
    case 'family_match_unverified':
      return req === 'exact_identity'
        ? 'blocked: rule requires confirmed exact ECU identity (current state: family_match_unverified)'
        : null;
    case 'conflict':
      return `blocked: ECU identity is in conflict (${ctx.conflicts.length === 0 ? 'contradictory ECU signals' : ctx.conflicts.join('; ')})`;
    case 'unknown':
    default:
      if (req === 'structural_only') return null;
      if (req === 'family_level') {
        return 'blocked: rule requires family_level ECU identity (current state: unknown)';
      }
      return 'blocked: rule requires exact ECU identity (current state: unknown)';
  }
}

export function buildIdentityConflictClassification(
  ctx: ClassifierIdentityContext,
  minRegion: ExtremaRegion,
  maxRegion: ExtremaRegion
): MapClassification {
  const summary =
    ctx.conflicts.length === 0
      ? 'ECU identity conflict detected across ROM signals'
      : ctx.conflicts.join('; ');
  return {
    rule_id: 'ecu_identity_conflict',
    group_name: 'Identity Conflict Gate',
    role_name: 'Conflicting ECU Identity',
    category: 'Identity Conflict',
    unit: '',
    equation: 'X',
    factor: 1.0,
    offset: 0.0,
    decimals: 0,
    min_region: minRegion,
    max_region: maxRegion,
    is_proposal: false,
    rationale: `Identity-dependent and fallback proposals withheld: ${summary}`,
    status: 'conflict',
    specificity_tier: 'exact_ecu_identity',
    conflicts: [...ctx.conflicts],
    competing_rule_ids: [],
  };
}

export function matchesEcuFamily(ctx: ClassifierIdentityContext, allowed: string[]): boolean {
  if (
    allowed.length === 0 ||
    (ctx.identity_state !== 'confirmed' && ctx.identity_state !== 'family_match_unverified')
  ) {
    return false;
  }
  const fam = ctx.fingerprint?.family?.trim() ?? '';
  if (!fam || fam.toLowerCase() === 'unclassified binary') return false;
  const famLower = fam.toLowerCase();
  return allowed.some((target) => {
    const t = target.trim();
    return Boolean(t) && t.toLowerCase() === famLower;
  });
}

export function matchesEcuVariant(ctx: ClassifierIdentityContext, allowed: string[]): boolean {
  if (allowed.length === 0 || ctx.identity_state !== 'confirmed') return false;
  const candidates: string[] = [];
  if (ctx.fingerprint) {
    candidates.push(
      ...(ctx.fingerprint.part_numbers ?? []),
      ...(ctx.fingerprint.cal_ids ?? []),
      ...(ctx.fingerprint.hw_numbers ?? []),
      ...(ctx.fingerprint.sw_numbers ?? [])
    );
    if (ctx.fingerprint.variant) candidates.push(ctx.fingerprint.variant);
  }
  if (ctx.identity_verification?.matched_token) {
    candidates.push(ctx.identity_verification.matched_token);
  }

  return allowed.some((rawPat) => {
    const pat = rawPat.trim();
    if (!pat) return false;
    if (pat.includes('*') || pat.includes('?')) {
      if (validateWildcardSignature(pat) !== null) return false;
      const patUp = pat.toUpperCase();
      return candidates.some((c) => boundedGlobMatch(patUp, c.trim().toUpperCase()));
    }
    const patNorm = normaliseToken(pat);
    return candidates.some((cand) => {
      const cTrim = cand.trim();
      return (
        cTrim.toLowerCase() === pat.toLowerCase() ||
        (patNorm.length > 0 && normaliseToken(cTrim) === patNorm)
      );
    });
  });
}
