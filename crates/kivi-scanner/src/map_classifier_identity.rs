//! Projected ECU identity context, non-circular MCU verification, and F-01 eligibility gates.

use serde::{Deserialize, Serialize};

use crate::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};
use crate::ecu_fingerprint::{identify_ecu_rom, EcuFingerprint, EcuIdentityStatus};
use crate::mcu_arch::{detect_mcu_arch, McuArch};
use crate::rom_identity::{normalise, IdentityStatus, IdentityVerification};

use super::schema::{
    ClassificationStatus, ClassifierIdentityState, ExtremaRegion, IdentityRequirement,
    MapClassification, McuArchVerificationState, SpecificityTier,
};
use super::signature::{bounded_glob_match, validate_wildcard_signature};

/// Authoritative ECU identity & hardware context constructed from Phase 1D.1 detectors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassifierIdentityContext {
    pub identity_state: ClassifierIdentityState,
    pub fingerprint: Option<EcuFingerprint>,
    pub mcu_arch: McuArch,
    #[serde(default)]
    pub mcu_arch_verified: McuArchVerificationState,
    pub rom_len: Option<usize>,
    pub identity_verification: Option<IdentityVerification>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

impl Default for ClassifierIdentityContext {
    fn default() -> Self {
        Self::unknown(None)
    }
}

fn has_concrete_variant_evidence(fp: &EcuFingerprint) -> bool {
    !fp.part_numbers.is_empty()
        || !fp.cal_ids.is_empty()
        || !fp.hw_numbers.is_empty()
        || !fp.sw_numbers.is_empty()
}

fn project_fingerprint_state(fp: Option<&EcuFingerprint>) -> ClassifierIdentityState {
    let Some(fp) = fp else {
        return ClassifierIdentityState::Unknown;
    };
    if fp.identity_status == EcuIdentityStatus::Conflict || !fp.conflicts.is_empty() {
        return ClassifierIdentityState::Conflict;
    }
    match fp.identity_status {
        EcuIdentityStatus::Confirmed => {
            if has_concrete_variant_evidence(fp) {
                ClassifierIdentityState::Confirmed
            } else {
                ClassifierIdentityState::FamilyMatchUnverified
            }
        }
        EcuIdentityStatus::Tentative => ClassifierIdentityState::FamilyMatchUnverified,
        EcuIdentityStatus::Unknown => ClassifierIdentityState::Unknown,
        EcuIdentityStatus::Conflict => ClassifierIdentityState::Conflict,
    }
}

/// Maps known ECU family names to expected hardware [`McuArch`] architectures.
/// Returns `Some(&[])` for families whose native MCUs (e.g. Honda Keihin H8C/M32R) lie outside
/// the legacy scanner enum so spurious `TriCore`/`C166` hits contradict the family.
pub fn expected_mcu_arches_for_family(family: &str) -> Option<&'static [McuArch]> {
    let fam = family.trim().to_ascii_lowercase();
    if fam.is_empty() || fam == "unclassified binary" {
        return None;
    }
    if fam.contains("shindengen rh850") || fam.contains("suzuki denso rh850") {
        Some(&[McuArch::Rh850])
    } else if fam.contains("shindengen v850") {
        Some(&[McuArch::V850])
    } else if fam.contains("keihin") {
        // Honda Keihin modern builds (e.g. CBR250RR K64) use Renesas SuperH while H8C/M32R sits
        // outside McuArch; spurious TriCore/etc. hits still trigger ContradictsFamily.
        Some(&[McuArch::SuperH])
    } else if fam.contains("edc17")
        || fam.contains("med17")
        || fam.contains("me17")
        || fam.contains("mevd17")
        || fam.contains("pcr2.1")
        || fam.contains("msd80")
        || fam.contains("msd81")
        || fam.contains("msv80")
        || fam.contains("msv90")
        || fam.contains("sim2k-250")
        || fam.contains("sim2k-260")
        || fam.contains("sid208")
        || fam.contains("sid209")
    {
        Some(&[McuArch::TriCore])
    } else if fam.contains("edc15")
        || fam.contains("msa15")
        || fam.contains("me7")
        || fam.contains("m1.5.5")
        || fam.contains("m1.55")
        || fam.contains("ems2000")
        || fam.contains("sid801")
        || fam.contains("sid804")
        || fam.contains("bmw ms41")
        || fam.contains("bmw ms42")
        || fam.contains("bmw ms43")
    {
        Some(&[McuArch::C166])
    } else if fam.contains("m5.x")
        || fam.contains("m3.8")
        || fam.contains("m3.x")
        || fam.contains("mp3.2")
        || fam.contains("mp7.2")
    {
        Some(&[McuArch::C166, McuArch::Mcs51])
    } else if fam.contains("m2.x") || fam.contains("lh-jetronic") || fam.contains("mono") {
        Some(&[McuArch::Mcs51])
    } else if fam.contains("simos") {
        Some(&[McuArch::C166, McuArch::TriCore])
    } else if fam.contains("iaw 4lv")
        || fam.contains("iaw 4mv")
        || fam.contains("iaw 4tv")
        || fam.contains("bmw mss54")
        || fam.contains("gm p01")
        || fam.contains("gm p59")
    {
        Some(&[McuArch::M68k])
    } else if fam.contains("superh")
        || fam.contains("sh705")
        || fam.contains("sh725")
        || fam.contains("dcm3.7")
    {
        Some(&[McuArch::SuperH])
    } else {
        None
    }
}

/// Maps known ECU family names to expected independent [`CpuArch`] ISAs (including PowerPC variants
/// not present in legacy `McuArch`).
pub fn expected_cpu_arches_for_family(family: &str) -> Option<&'static [CpuArch]> {
    let fam = family.trim().to_ascii_lowercase();
    if fam.is_empty() || fam == "unclassified binary" {
        return None;
    }
    if fam.contains("rh850") || fam.contains("v850") {
        Some(&[CpuArch::Rh850V850])
    } else if fam.contains("mg1") || fam.contains("md1") {
        Some(&[CpuArch::Tricore, CpuArch::PowerPcVle])
    } else if fam.contains("edc16")
        || fam.contains("med9")
        || fam.contains("me9")
        || fam.contains("ms45")
        || fam.contains("ppd1")
        || fam.contains("msv70")
        || fam.contains("mss70")
        || fam.contains("gm e38")
        || fam.contains("gm e39")
        || fam.contains("gm e78")
    {
        Some(&[CpuArch::PowerPcBookE])
    } else if fam.contains("gm e92") {
        Some(&[CpuArch::PowerPcVle])
    } else if fam.contains("edc17")
        || fam.contains("med17")
        || fam.contains("me17")
        || fam.contains("mevd17")
        || fam.contains("pcr2.1")
        || fam.contains("msd80")
        || fam.contains("msd81")
        || fam.contains("msv80")
        || fam.contains("msv90")
        || fam.contains("sim2k-250")
        || fam.contains("sim2k-260")
        || fam.contains("sid208")
        || fam.contains("sid209")
    {
        Some(&[CpuArch::Tricore])
    } else if fam.contains("keihin") {
        // Honda PGM-FI / Keihin spans Renesas SuperH (SH7055/SH7058/SH7254) and PowerPC e200/Book-E (MPC55xx/SPC56)
        Some(&[CpuArch::SuperH, CpuArch::PowerPcVle, CpuArch::PowerPcBookE])
    } else if fam.contains("superh")
        || fam.contains("sh705")
        || fam.contains("sh725")
        || fam.contains("dcm3.7")
    {
        Some(&[CpuArch::SuperH])
    } else if fam.contains("edc15")
        || fam.contains("msa15")
        || fam.contains("me7")
        || fam.contains("ems2000")
        || fam.contains("sid801")
        || fam.contains("sid804")
        || fam.contains("bmw ms41")
        || fam.contains("bmw ms42")
        || fam.contains("bmw ms43")
    {
        Some(&[CpuArch::C166])
    } else if fam.contains("iaw 4lv")
        || fam.contains("iaw 4mv")
        || fam.contains("iaw 4tv")
        || fam.contains("bmw mss54")
        || fam.contains("gm p01")
        || fam.contains("gm p59")
    {
        Some(&[CpuArch::M68k])
    } else {
        None
    }
}

/// Detects strong ISA/geometry contradictions against a raw `identify_ecu_rom` fingerprint
/// (for instance TriCore 8 MiB `MG1CS002` falsely matching `"ME9"`, or PowerPC `GM E39a/E92A`
/// falsely matching `"Denso SuperH"`).
pub fn detect_identity_isa_contradiction(
    fp: Option<&EcuFingerprint>,
    mcu_arch: McuArch,
    xref: Option<&CodeXrefReport>,
    rom_len: Option<usize>,
) -> Option<String> {
    let fp = fp?;
    if fp.identity_status == EcuIdentityStatus::Unknown {
        return None;
    }
    let fam_lc = fp.family.trim().to_ascii_lowercase();
    if fam_lc.is_empty() || fam_lc == "unclassified binary" {
        return None;
    }

    if fam_lc.contains("edc16") || fam_lc.contains("med9") || fam_lc.contains("me9") {
        let tricore_xref = xref.is_some_and(|x| x.arch == CpuArch::Tricore && x.confidence_pairs >= 50);
        let mg1_size = rom_len.is_some_and(|n| n >= 0x70_0000);
        if tricore_xref || (mcu_arch == McuArch::TriCore && mg1_size) {
            return Some(format!(
                "ISA/size contradiction: fingerprint '{}' is PowerPC/MPC5xx-era, inconsistent with TriCore/8MiB binary evidence",
                fp.family
            ));
        }
    }

    if let (Some(expected_cpus), Some(xr)) = (expected_cpu_arches_for_family(&fp.family), xref) {
        if xr.arch != CpuArch::None
            && xr.confidence_pairs >= 50
            && !expected_cpus.contains(&xr.arch)
        {
            return Some(format!(
                "ISA contradiction: independent code_xref {} ({} pairs) conflicts with family '{}'",
                xr.arch.as_label(),
                xr.confidence_pairs,
                fp.family
            ));
        }
    }

    None
}

/// Applies non-circular ISA contradiction downgrade to a raw [`EcuFingerprint`] in unprotected layers.
pub fn reconcile_fingerprint_with_isa(
    mut fp: EcuFingerprint,
    mcu_arch: McuArch,
    xref: Option<&CodeXrefReport>,
    rom_len: Option<usize>,
) -> EcuFingerprint {
    if let Some(reason) = detect_identity_isa_contradiction(Some(&fp), mcu_arch, xref, rom_len) {
        if !fp.conflicts.contains(&reason) {
            fp.conflicts.push(reason);
        }
        fp.identity_status = EcuIdentityStatus::Conflict;
        fp.confidence = fp.confidence.min(0.35);
    }
    fp
}

/// Identifies ECU identity from raw ROM bytes and reconciles it against already computed MCU/`code_xref` reports.
pub fn reconciled_fingerprint_from_rom_with_reports(
    rom: &[u8],
    mcu_arch: McuArch,
    xref: Option<&CodeXrefReport>,
) -> EcuFingerprint {
    let raw = identify_ecu_rom(rom);
    reconcile_fingerprint_with_isa(raw, mcu_arch, xref, Some(rom.len()))
}

/// Computes `identify_ecu_rom`, `detect_mcu_arch`, and `analyze_code_xrefs` and returns the reconciled [`EcuFingerprint`].
pub fn reconciled_fingerprint_from_rom(rom: &[u8]) -> EcuFingerprint {
    let mcu = detect_mcu_arch(rom);
    let xref = analyze_code_xrefs(rom, &[]);
    reconciled_fingerprint_from_rom_with_reports(rom, mcu.arch, Some(&xref))
}

/// True when a raw [`McuArch`] detector relies on the same ROM trailer/ASCII markers as
/// [`crate::ecu_fingerprint::identify_ecu_rom`] rather than independent ISA opcode decoding.
pub fn mcu_arch_is_family_derived_only(mcu_arch: McuArch) -> bool {
    matches!(mcu_arch, McuArch::Rh850 | McuArch::V850)
}

/// True when `mcu_arch` corresponds semantically to an independent multi-word [`CpuArch`] ISA scan.
pub fn mcu_arch_matches_cpu_arch(mcu_arch: McuArch, cpu_arch: CpuArch) -> bool {
    matches!(
        (mcu_arch, cpu_arch),
        (McuArch::TriCore, CpuArch::Tricore)
            | (McuArch::SuperH, CpuArch::SuperH)
            | (McuArch::C166, CpuArch::C166)
            | (McuArch::Rh850 | McuArch::V850, CpuArch::Rh850V850)
            | (McuArch::ArmCortexM | McuArch::ArmCortexR, CpuArch::ArmCortex)
            | (McuArch::M68k, CpuArch::M68k)
    )
}

/// Non-circular MCU verification classifier that splits shared-signal family derivations
/// (`DerivedFromSameSignal`, e.g. `5A5A5A5A`/`32990-`) from disjoint ISA corroboration
/// (`IndependentlyCorroborated` via opcode/vector walkers or `code_xref` instruction pairs).
pub fn classify_mcu_arch_verification_with_xref(
    fp: Option<&EcuFingerprint>,
    mcu_arch: McuArch,
    xref: Option<&CodeXrefReport>,
) -> McuArchVerificationState {
    if detect_identity_isa_contradiction(fp, mcu_arch, xref, None).is_some() {
        return McuArchVerificationState::ContradictsFamily;
    }
    if mcu_arch == McuArch::Unknown {
        return McuArchVerificationState::Unknown;
    }
    let Some(fp) = fp else {
        return McuArchVerificationState::UnverifiedRaw;
    };
    if fp.identity_status == EcuIdentityStatus::Unknown {
        return McuArchVerificationState::UnverifiedRaw;
    }
    match expected_mcu_arches_for_family(&fp.family) {
        Some(expected) => {
            if !expected.contains(&mcu_arch) {
                McuArchVerificationState::ContradictsFamily
            } else if mcu_arch_is_family_derived_only(mcu_arch) {
                let xref_corroborated = xref.is_some_and(|x| {
                    x.confidence_pairs > 0 && mcu_arch_matches_cpu_arch(mcu_arch, x.arch)
                });
                if xref_corroborated {
                    McuArchVerificationState::IndependentlyCorroborated
                } else {
                    McuArchVerificationState::DerivedFromSameSignal
                }
            } else {
                // C166, TriCore, SuperH, M68k, Cortex-M/R, MCS-51/96 use opcode/vector walks
                // disjoint from ecu_fingerprint ASCII/part strings.
                McuArchVerificationState::IndependentlyCorroborated
            }
        }
        None => McuArchVerificationState::UnverifiedRaw,
    }
}

/// Classifies raw Phase 1D.1 `mcu_arch` detection relative to `fingerprint` without `code_xref`.
pub fn classify_mcu_arch_verification(
    fp: Option<&EcuFingerprint>,
    mcu_arch: McuArch,
) -> McuArchVerificationState {
    classify_mcu_arch_verification_with_xref(fp, mcu_arch, None)
}

impl ClassifierIdentityContext {
    /// Builds an unknown identity context without ECU fingerprint or MCU architecture claims.
    pub fn unknown(rom_len: Option<usize>) -> Self {
        Self {
            identity_state: ClassifierIdentityState::Unknown,
            fingerprint: None,
            mcu_arch: McuArch::Unknown,
            mcu_arch_verified: McuArchVerificationState::Unknown,
            rom_len,
            identity_verification: None,
            conflicts: Vec::new(),
        }
    }

    /// Derives identity context directly from ROM bytes using Phase 1D.1 detectors and independent `code_xref`.
    pub fn from_rom(rom: &[u8]) -> Self {
        let fp = identify_ecu_rom(rom);
        let arch = detect_mcu_arch(rom).arch;
        let xref = analyze_code_xrefs(rom, &[]);
        Self::from_parts_with_xref(Some(fp), arch, Some(rom.len()), None, Some(&xref))
    }

    /// Projects a context from precomputed Phase 1D.1 fingerprint, MCU arch, and optional variant verification.
    pub fn from_parts(
        fingerprint: Option<EcuFingerprint>,
        mcu_arch: McuArch,
        rom_len: Option<usize>,
        identity_verification: Option<IdentityVerification>,
    ) -> Self {
        Self::from_parts_with_xref(fingerprint, mcu_arch, rom_len, identity_verification, None)
    }

    /// Projects a context from Phase 1D.1 identity parts plus optional independent `code_xref` ISA report.
    pub fn from_parts_with_xref(
        fingerprint: Option<EcuFingerprint>,
        mcu_arch: McuArch,
        rom_len: Option<usize>,
        identity_verification: Option<IdentityVerification>,
        xref: Option<&CodeXrefReport>,
    ) -> Self {
        let mut conflicts = Vec::new();
        if let Some(ref fp) = fingerprint {
            for c in &fp.conflicts {
                if !conflicts.contains(c) {
                    conflicts.push(c.clone());
                }
            }
            if fp.identity_status == EcuIdentityStatus::Conflict && conflicts.is_empty() {
                conflicts.push(format!(
                    "Conflicting ECU signatures detected for {} {}",
                    fp.manufacturer, fp.family
                ));
            }
        }
        if let Some(ref idv) = identity_verification {
            if idv.status == IdentityStatus::Conflict {
                let msg = idv
                    .conflict_detail
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| idv.reason.clone());
                if !conflicts.contains(&msg) {
                    conflicts.push(msg);
                }
            }
        }

        let isa_contradiction = detect_identity_isa_contradiction(
            fingerprint.as_ref(),
            mcu_arch,
            xref,
            rom_len,
        );
        if let Some(reason) = isa_contradiction {
            if !conflicts.contains(&reason) {
                conflicts.push(reason);
            }
        }

        let fp_state = project_fingerprint_state(fingerprint.as_ref());
        let identity_state = if !conflicts.is_empty() || fp_state == ClassifierIdentityState::Conflict {
            ClassifierIdentityState::Conflict
        } else if let Some(ref idv) = identity_verification {
            match idv.status {
                IdentityStatus::Conflict => ClassifierIdentityState::Conflict,
                IdentityStatus::FamilyMatchUnverified => ClassifierIdentityState::FamilyMatchUnverified,
                IdentityStatus::Confirmed => match fp_state {
                    ClassifierIdentityState::Confirmed | ClassifierIdentityState::Unknown => {
                        ClassifierIdentityState::Confirmed
                    }
                    ClassifierIdentityState::FamilyMatchUnverified => {
                        ClassifierIdentityState::FamilyMatchUnverified
                    }
                    ClassifierIdentityState::Conflict => ClassifierIdentityState::Conflict,
                },
                IdentityStatus::Unknown => fp_state,
            }
        } else {
            fp_state
        };

        let mcu_arch_verified = if matches!(identity_state, ClassifierIdentityState::Conflict)
            && detect_identity_isa_contradiction(fingerprint.as_ref(), mcu_arch, xref, rom_len)
                .is_some()
        {
            McuArchVerificationState::ContradictsFamily
        } else {
            classify_mcu_arch_verification_with_xref(fingerprint.as_ref(), mcu_arch, xref)
        };

        Self {
            identity_state,
            fingerprint,
            mcu_arch,
            mcu_arch_verified,
            rom_len,
            identity_verification,
            conflicts,
        }
    }

    /// Enforces F-01 eligibility rules across all four Phase 1D.1 identity states.
    pub fn allows_requirement(&self, req: IdentityRequirement) -> Result<(), String> {
        match self.identity_state {
            ClassifierIdentityState::Confirmed => Ok(()),
            ClassifierIdentityState::FamilyMatchUnverified => match req {
                IdentityRequirement::ExactIdentity => Err(
                    "blocked: rule requires confirmed exact ECU identity (current state: family_match_unverified)"
                        .to_string(),
                ),
                IdentityRequirement::FamilyLevel | IdentityRequirement::StructuralOnly => Ok(()),
            },
            ClassifierIdentityState::Conflict => Err(format!(
                "blocked: ECU identity is in conflict ({})",
                if self.conflicts.is_empty() {
                    "contradictory ECU signals".to_string()
                } else {
                    self.conflicts.join("; ")
                }
            )),
            ClassifierIdentityState::Unknown => match req {
                IdentityRequirement::StructuralOnly => Ok(()),
                IdentityRequirement::FamilyLevel => Err(
                    "blocked: rule requires family_level ECU identity (current state: unknown)"
                        .to_string(),
                ),
                IdentityRequirement::ExactIdentity => Err(
                    "blocked: rule requires exact ECU identity (current state: unknown)".to_string(),
                ),
            },
        }
    }
}

/// Builds an explicit conflict outcome that prevents broad fallback rules from hiding an ECU conflict.
pub fn build_identity_conflict_classification(
    context: &ClassifierIdentityContext,
    min_region: ExtremaRegion,
    max_region: ExtremaRegion,
) -> MapClassification {
    let summary = if context.conflicts.is_empty() {
        "ECU identity conflict detected across ROM signals".to_string()
    } else {
        context.conflicts.join("; ")
    };
    MapClassification {
        rule_id: "ecu_identity_conflict".to_string(),
        group_name: "Identity Conflict Gate".to_string(),
        role_name: "Conflicting ECU Identity".to_string(),
        category: "Identity Conflict".to_string(),
        unit: String::new(),
        equation: "X".to_string(),
        factor: 1.0,
        offset: 0.0,
        decimals: 0,
        min_region,
        max_region,
        is_proposal: false,
        rationale: format!("Identity-dependent and fallback proposals withheld: {summary}"),
        status: ClassificationStatus::Conflict,
        specificity_tier: SpecificityTier::ExactEcuIdentity,
        conflicts: context.conflicts.clone(),
        competing_rule_ids: Vec::new(),
    }
}

/// Strictly matches canonical ECU family strings against Phase 1D.1 fingerprint identity.
pub fn matches_ecu_family(ctx: &ClassifierIdentityContext, allowed: &[String]) -> bool {
    if allowed.is_empty()
        || !matches!(
            ctx.identity_state,
            ClassifierIdentityState::Confirmed | ClassifierIdentityState::FamilyMatchUnverified
        )
    {
        return false;
    }
    let Some(ref fp) = ctx.fingerprint else {
        return false;
    };
    let fam = fp.family.trim();
    if fam.is_empty() || fam.eq_ignore_ascii_case("Unclassified Binary") {
        return false;
    }
    allowed.iter().any(|target| {
        let t = target.trim();
        !t.is_empty() && fam.eq_ignore_ascii_case(t)
    })
}

/// Strictly matches exact/wildcard variant tokens against confirmed primary ECU variant evidence.
///
/// Secondary isolation tokens (`fp.secondary_part_numbers`) are never allowed to match.
pub fn matches_ecu_variant(ctx: &ClassifierIdentityContext, allowed: &[String]) -> bool {
    if allowed.is_empty() || ctx.identity_state != ClassifierIdentityState::Confirmed {
        return false;
    }
    let mut candidates: Vec<&str> = Vec::new();
    if let Some(ref fp) = ctx.fingerprint {
        for s in &fp.part_numbers {
            candidates.push(s.as_str());
        }
        for s in &fp.cal_ids {
            candidates.push(s.as_str());
        }
        for s in &fp.hw_numbers {
            candidates.push(s.as_str());
        }
        for s in &fp.sw_numbers {
            candidates.push(s.as_str());
        }
        if let Some(ref v) = fp.variant {
            candidates.push(v.as_str());
        }
    }
    if let Some(ref idv) = ctx.identity_verification {
        if let Some(ref tok) = idv.matched_token {
            candidates.push(tok.as_str());
        }
    }

    allowed.iter().any(|raw_pat| {
        let pat = raw_pat.trim();
        if pat.is_empty() {
            return false;
        }
        if pat.contains('*') || pat.contains('?') {
            if validate_wildcard_signature(pat).is_err() {
                return false;
            }
            let pat_up = pat.to_ascii_uppercase();
            candidates.iter().any(|cand| {
                let c_up = cand.trim().to_ascii_uppercase();
                bounded_glob_match(pat_up.as_bytes(), c_up.as_bytes(), 0)
            })
        } else {
            let pat_norm = normalise(pat);
            candidates.iter().any(|cand| {
                let c_trim = cand.trim();
                c_trim.eq_ignore_ascii_case(pat)
                    || (!pat_norm.is_empty() && normalise(c_trim) == pat_norm)
            })
        }
    })
}

/// Evaluates `MapCondition::McuArch` while containing raw MCU detections that contradict family identity.
pub fn matches_mcu_arch(ctx: &ClassifierIdentityContext, allowed: &[McuArch]) -> bool {
    ctx.mcu_arch != McuArch::Unknown
        && ctx.mcu_arch_verified != McuArchVerificationState::ContradictsFamily
        && allowed.contains(&ctx.mcu_arch)
}
