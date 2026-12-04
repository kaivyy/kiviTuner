//! Cross-language golden vector tests shared with `src/lib/phase1d2StrictRuleMatching.test.ts`.
//!
//! Verifies all exported `MapCondition` predicates, 6 signature match modes, rulepack validation
//! branches, conflict/ambiguity gates, `McuArchVerificationState` containment, and diagnostic
//! normalization against `tests/fixtures/phase1d2_parity_vectors.json`.

use serde::Deserialize;

use kivi_scanner::blind_automap::BlindTable;
use kivi_scanner::ecu_fingerprint::EcuFingerprint;
use kivi_scanner::map_classifier::{
    is_accepted_classification, prepare_classifier_with_context, validate_classifier_db,
    validate_signature_spec, validate_wildcard_signature, ClassificationDecision,
    ClassifierIdentityContext, ClassifierIdentityState, MapClassifierDb, McuArchVerificationState,
    SignatureSpec, SpecificityTier,
};
use kivi_scanner::mcu_arch::McuArch;
use kivi_scanner::rom_identity::IdentityVerification;

#[derive(Deserialize)]
struct ParityFixture {
    schema_version: u32,
    wildcard_vectors: Vec<WildcardVector>,
    signature_vectors: Vec<SignatureVector>,
    validation_vectors: Vec<ValidationVector>,
    evaluation_vectors: Vec<EvalVector>,
}

#[derive(Deserialize)]
struct WildcardVector {
    pattern: String,
    expected_valid: bool,
}

#[derive(Deserialize)]
struct SignatureVector {
    spec: SignatureSpec,
    expected_valid: bool,
}

#[derive(Deserialize)]
struct ExpectedValidation {
    is_valid: bool,
    duplicate_rule_ids: Vec<String>,
    rejected_rule_ids: Vec<String>,
    issue_count: usize,
}

#[derive(Deserialize)]
struct ValidationVector {
    name: String,
    db: MapClassifierDb,
    expected: ExpectedValidation,
}

#[derive(Deserialize)]
struct ExpectedEval {
    identity_state: ClassifierIdentityState,
    mcu_arch_verified: McuArchVerificationState,
    validation_is_valid: bool,
    outcome: String,
    rule_id: Option<String>,
    specificity_tier: Option<SpecificityTier>,
    is_proposal: Option<bool>,
    is_accepted: Option<bool>,
    conflicts: Option<Vec<String>>,
    competing_rule_ids: Option<Vec<String>>,
    rationale: Option<String>,
    blocked_reasons: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct EvalVector {
    name: String,
    rom_hex: Option<String>,
    fingerprint: Option<EcuFingerprint>,
    mcu_arch: McuArch,
    rom_len: Option<usize>,
    identity_verification: Option<IdentityVerification>,
    db: MapClassifierDb,
    table: BlindTable,
    expected: ExpectedEval,
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "hex string must have even length");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

#[test]
fn rust_passes_all_shared_phase1d2_parity_vectors() {
    let raw = include_str!("../../../tests/fixtures/phase1d2_parity_vectors.json");
    let fixture: ParityFixture =
        serde_json::from_str(raw).expect("parse shared phase1d2_parity_vectors.json");
    assert_eq!(fixture.schema_version, 1);

    for (idx, wv) in fixture.wildcard_vectors.iter().enumerate() {
        let actual = validate_wildcard_signature(&wv.pattern).is_ok();
        assert_eq!(
            actual, wv.expected_valid,
            "wildcard vector[{idx}] {:?} mismatch",
            wv.pattern
        );
    }

    for (idx, sv) in fixture.signature_vectors.iter().enumerate() {
        let actual = validate_signature_spec(&sv.spec).is_ok();
        assert_eq!(
            actual, sv.expected_valid,
            "signature vector[{idx}] {:?} mismatch",
            sv.spec.pattern
        );
    }

    for vv in &fixture.validation_vectors {
        let rep = validate_classifier_db(&vv.db);
        assert_eq!(
            rep.is_valid, vv.expected.is_valid,
            "validation vector '{}' is_valid mismatch: {:?}",
            vv.name, rep.issues
        );
        assert_eq!(
            rep.duplicate_rule_ids, vv.expected.duplicate_rule_ids,
            "validation vector '{}' duplicate_rule_ids mismatch",
            vv.name
        );
        assert_eq!(
            rep.rejected_rule_ids, vv.expected.rejected_rule_ids,
            "validation vector '{}' rejected_rule_ids mismatch",
            vv.name
        );
        assert_eq!(
            rep.issues.len(),
            vv.expected.issue_count,
            "validation vector '{}' issue_count mismatch: {:?}",
            vv.name,
            rep.issues
        );
    }

    for ev in &fixture.evaluation_vectors {
        let rom_bytes = ev.rom_hex.as_deref().map(decode_hex_bytes);
        let rom_slice = rom_bytes.as_deref();
        let ctx = ClassifierIdentityContext::from_parts(
            ev.fingerprint.clone(),
            ev.mcu_arch,
            ev.rom_len.or_else(|| rom_slice.map(|r| r.len())),
            ev.identity_verification.clone(),
        );
        assert_eq!(
            ctx.identity_state, ev.expected.identity_state,
            "eval vector '{}' identity_state mismatch",
            ev.name
        );
        assert_eq!(
            ctx.mcu_arch_verified, ev.expected.mcu_arch_verified,
            "eval vector '{}' mcu_arch_verified mismatch",
            ev.name
        );

        let prep = prepare_classifier_with_context(rom_slice, &ev.db, ctx);
        assert_eq!(
            prep.validation_report().is_valid,
            ev.expected.validation_is_valid,
            "eval vector '{}' validation_is_valid mismatch",
            ev.name
        );

        let dec = prep.classify_detailed(&ev.table);
        match dec {
            ClassificationDecision::Matched(cls) => {
                assert_eq!(ev.expected.outcome, "matched", "eval '{}'", ev.name);
                if let Some(ref exp_id) = ev.expected.rule_id {
                    assert_eq!(&cls.rule_id, exp_id, "eval '{}' rule_id", ev.name);
                }
                if let Some(exp_tier) = ev.expected.specificity_tier {
                    assert_eq!(cls.specificity_tier, exp_tier, "eval '{}' tier", ev.name);
                }
                if let Some(exp_prop) = ev.expected.is_proposal {
                    assert_eq!(cls.is_proposal, exp_prop, "eval '{}' is_proposal", ev.name);
                }
                if let Some(exp_acc) = ev.expected.is_accepted {
                    assert_eq!(is_accepted_classification(&cls), exp_acc, "eval '{}' is_accepted", ev.name);
                }
                if let Some(ref exp_comp) = ev.expected.competing_rule_ids {
                    assert_eq!(&cls.competing_rule_ids, exp_comp, "eval '{}' competing", ev.name);
                }
                if let Some(ref exp_rat) = ev.expected.rationale {
                    assert_eq!(&cls.rationale, exp_rat, "eval '{}' rationale", ev.name);
                }
            }
            ClassificationDecision::Conflict(cls) => {
                assert_eq!(ev.expected.outcome, "conflict", "eval '{}'", ev.name);
                if let Some(ref exp_id) = ev.expected.rule_id {
                    assert_eq!(&cls.rule_id, exp_id, "eval '{}' rule_id", ev.name);
                }
                if let Some(exp_tier) = ev.expected.specificity_tier {
                    assert_eq!(cls.specificity_tier, exp_tier, "eval '{}' tier", ev.name);
                }
                if let Some(exp_prop) = ev.expected.is_proposal {
                    assert_eq!(cls.is_proposal, exp_prop, "eval '{}' is_proposal", ev.name);
                }
                if let Some(exp_acc) = ev.expected.is_accepted {
                    assert_eq!(is_accepted_classification(&cls), exp_acc, "eval '{}' is_accepted", ev.name);
                }
                if let Some(ref exp_conf) = ev.expected.conflicts {
                    assert_eq!(&cls.conflicts, exp_conf, "eval '{}' conflicts", ev.name);
                }
                if let Some(ref exp_comp) = ev.expected.competing_rule_ids {
                    assert_eq!(&cls.competing_rule_ids, exp_comp, "eval '{}' competing", ev.name);
                }
                if let Some(ref exp_rat) = ev.expected.rationale {
                    assert_eq!(&cls.rationale, exp_rat, "eval '{}' rationale", ev.name);
                }
            }
            ClassificationDecision::Ambiguous(cls) => {
                assert_eq!(ev.expected.outcome, "ambiguous", "eval '{}'", ev.name);
                if let Some(ref exp_id) = ev.expected.rule_id {
                    assert_eq!(&cls.rule_id, exp_id, "eval '{}' rule_id", ev.name);
                }
                if let Some(exp_tier) = ev.expected.specificity_tier {
                    assert_eq!(cls.specificity_tier, exp_tier, "eval '{}' tier", ev.name);
                }
                if let Some(exp_prop) = ev.expected.is_proposal {
                    assert_eq!(cls.is_proposal, exp_prop, "eval '{}' is_proposal", ev.name);
                }
                if let Some(exp_acc) = ev.expected.is_accepted {
                    assert_eq!(is_accepted_classification(&cls), exp_acc, "eval '{}' is_accepted", ev.name);
                }
                if let Some(ref exp_conf) = ev.expected.conflicts {
                    assert_eq!(&cls.conflicts, exp_conf, "eval '{}' conflicts", ev.name);
                }
                if let Some(ref exp_comp) = ev.expected.competing_rule_ids {
                    assert_eq!(&cls.competing_rule_ids, exp_comp, "eval '{}' competing", ev.name);
                }
                if let Some(ref exp_rat) = ev.expected.rationale {
                    assert_eq!(&cls.rationale, exp_rat, "eval '{}' rationale", ev.name);
                }
            }
            ClassificationDecision::Unmatched { blocked_reasons } => {
                assert_eq!(ev.expected.outcome, "unmatched", "eval '{}': got unmatched ({blocked_reasons:?})", ev.name);
                if let Some(ref exp_blocked) = ev.expected.blocked_reasons {
                    assert_eq!(&blocked_reasons, exp_blocked, "eval '{}' blocked_reasons", ev.name);
                }
            }
        }
    }
}
