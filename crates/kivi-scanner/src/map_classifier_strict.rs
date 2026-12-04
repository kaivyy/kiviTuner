//! Retained test shim for strict classifier unit tests (logic extracted into sibling domain modules).

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::super::resolution::MatchedCandidate;
    use crate::code_xref::{CodeXrefReport, CpuArch};
    use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
    use crate::mcu_arch::McuArch;
    use crate::map_classifier::ClassificationProposal;

    #[test]
    fn identity_context_blocks_exact_on_family_match_unverified_and_blocks_all_on_conflict() {
        let fp = EcuFingerprint {
            manufacturer: "Bosch".to_string(),
            family: "Bosch MED17".to_string(),
            variant: Some("2048 KiB".to_string()),
            cal_ids: Vec::new(),
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.92,
            evidence: vec!["MED17 marker".to_string()],
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        };
        let fam_ctx = ClassifierIdentityContext::from_parts(Some(fp), McuArch::TriCore, Some(0x20_0000), None);
        assert_eq!(fam_ctx.identity_state, ClassifierIdentityState::FamilyMatchUnverified);
        assert!(fam_ctx.allows_requirement(IdentityRequirement::StructuralOnly).is_ok());
        assert!(fam_ctx.allows_requirement(IdentityRequirement::FamilyLevel).is_ok());
        assert!(fam_ctx.allows_requirement(IdentityRequirement::ExactIdentity).is_err());

        let unknown_ctx = ClassifierIdentityContext::unknown(Some(0x10_0000));
        assert!(unknown_ctx.allows_requirement(IdentityRequirement::StructuralOnly).is_ok());
        assert!(unknown_ctx.allows_requirement(IdentityRequirement::FamilyLevel).is_err());
        assert!(unknown_ctx.allows_requirement(IdentityRequirement::ExactIdentity).is_err());

        let conflict_ctx = ClassifierIdentityContext::from_parts(
            Some(EcuFingerprint {
                manufacturer: "Siemens / Bosch".to_string(),
                family: "BMW MS43".to_string(),
                variant: None,
                cal_ids: vec!["430069".to_string()],
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.9,
                evidence: Vec::new(),
                identity_status: EcuIdentityStatus::Conflict,
                secondary_part_numbers: Vec::new(),
                conflicts: vec!["Conflicting Bosch and Siemens markers".to_string()],
            }),
            McuArch::Unknown,
            Some(0x80000),
            None,
        );
        assert_eq!(conflict_ctx.identity_state, ClassifierIdentityState::Conflict);
        assert!(conflict_ctx.allows_requirement(IdentityRequirement::StructuralOnly).is_err());
        assert!(conflict_ctx.allows_requirement(IdentityRequirement::FamilyLevel).is_err());
        assert!(conflict_ctx.allows_requirement(IdentityRequirement::ExactIdentity).is_err());
    }

    #[test]
    fn strict_signature_matcher_enforces_modes_wildcards_binary_and_context() {
        let mut rom = vec![0u8; 0x300];
        rom[0x20..0x28].copy_from_slice(b"MS430069");
        rom[0x40..0x4E].copy_from_slice(b"32990-48L20-EU");
        rom[0x60..0x64].copy_from_slice(&[0xDE, 0xAD, 0x42, 0xEF]);
        rom[0x180..0x187].copy_from_slice(b"CTX_TAG");

        let (tokens, runs) = extract_rom_ascii_index(&rom);

        // ExactToken rejects partial prefix inside MS430069
        let exact_ms43 = SignatureSpec {
            mode: SignatureMatchMode::ExactToken,
            pattern: "MS43".to_string(),
            ..Default::default()
        };
        assert!(!eval_signature_spec(&rom, &tokens, &runs, &exact_ms43));

        // AnchoredPrefix matches 32990-48L20-EU and rejects unanchored 48L20
        let prefix_32990 = SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: "32990-".to_string(),
            ..Default::default()
        };
        assert!(eval_signature_spec(&rom, &tokens, &runs, &prefix_32990));
        let prefix_48l = SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: "48L20".to_string(),
            ..Default::default()
        };
        assert!(!eval_signature_spec(&rom, &tokens, &runs, &prefix_48l));

        // ExplicitWildcard allows 32990-48L??-EU, rejects bridging 329*-48L20
        let valid_wc = SignatureSpec {
            mode: SignatureMatchMode::ExplicitWildcard,
            pattern: "32990-48L??-EU".to_string(),
            ..Default::default()
        };
        assert!(eval_signature_spec(&rom, &tokens, &runs, &valid_wc));
        let bad_wc = SignatureSpec {
            mode: SignatureMatchMode::ExplicitWildcard,
            pattern: "329*-48L20-EU".to_string(),
            ..Default::default()
        };
        assert!(validate_signature_spec(&bad_wc).is_err());
        assert!(!eval_signature_spec(&rom, &tokens, &runs, &bad_wc));

        // BinaryPattern rejects all-wildcard and honors literal pattern + address range
        let all_wild = SignatureSpec {
            mode: SignatureMatchMode::BinaryPattern,
            pattern: "?? ?? ??".to_string(),
            ..Default::default()
        };
        assert!(validate_signature_spec(&all_wild).is_err());
        let ok_bin = SignatureSpec {
            mode: SignatureMatchMode::BinaryPattern,
            pattern: "DE AD ?? EF".to_string(),
            addr_min: Some(0x50),
            addr_max: Some(0x80),
            ..Default::default()
        };
        assert!(eval_signature_spec(&rom, &tokens, &runs, &ok_bin));

        // Contextual window enforcement
        let ctx_ok = SignatureSpec {
            mode: SignatureMatchMode::Contextual,
            primary_mode: Some(SignatureMatchMode::AnchoredPrefix),
            pattern: "32990-".to_string(),
            context_patterns: vec![SignatureSpec {
                mode: SignatureMatchMode::ExactToken,
                pattern: "MS430069".to_string(),
                ..Default::default()
            }],
            context_window_bytes: Some(0x40),
            ..Default::default()
        };
        assert!(eval_signature_spec(&rom, &tokens, &runs, &ctx_ok));

        let ctx_far = SignatureSpec {
            mode: SignatureMatchMode::Contextual,
            primary_mode: Some(SignatureMatchMode::AnchoredPrefix),
            pattern: "32990-".to_string(),
            context_patterns: vec![SignatureSpec {
                mode: SignatureMatchMode::ExactToken,
                pattern: "CTX_TAG".to_string(),
                ..Default::default()
            }],
            context_window_bytes: Some(0x40),
            ..Default::default()
        };
        assert!(!eval_signature_spec(&rom, &tokens, &runs, &ctx_far));
    }

    #[test]
    fn mcu_arch_verification_contains_false_positives_and_never_upgrades_unknown() {
        // 1. Raw MCU arch without family confirmation stays UnverifiedRaw and cannot establish Confirmed/Family identity.
        let unverified = ClassifierIdentityContext::from_parts(None, McuArch::TriCore, Some(0x20_0000), None);
        assert_eq!(unverified.mcu_arch, McuArch::TriCore);
        assert_eq!(unverified.mcu_arch_verified, McuArchVerificationState::UnverifiedRaw);
        assert_eq!(unverified.identity_state, ClassifierIdentityState::Unknown);
        assert!(unverified.allows_requirement(IdentityRequirement::FamilyLevel).is_err());
        assert!(unverified.allows_requirement(IdentityRequirement::ExactIdentity).is_err());
        assert!(matches_mcu_arch(&unverified, &[McuArch::TriCore]));

        // 2. Unknown MCU arch maps to Unknown verification state.
        let unknown = ClassifierIdentityContext::unknown(Some(0x4_0000));
        assert_eq!(unknown.mcu_arch_verified, McuArchVerificationState::Unknown);
        assert!(!matches_mcu_arch(&unknown, &[McuArch::TriCore]));

        // 3. Family-consistent RH850/V850 without independent code_xref stays DerivedFromSameSignal;
        // independent Rh850V850 multi-word pair scan upgrades it to IndependentlyCorroborated.
        let rh850_fp = EcuFingerprint {
            manufacturer: "Shindengen".to_string(),
            family: "Honda PGM-FI / Shindengen RH850".to_string(),
            variant: Some("256 KiB (RH850)".to_string()),
            cal_ids: vec!["KIA-N01".to_string()],
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.96,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        };
        let derived_only = ClassifierIdentityContext::from_parts(
            Some(rh850_fp.clone()),
            McuArch::Rh850,
            Some(0x4_0000),
            None,
        );
        assert_eq!(
            derived_only.mcu_arch_verified,
            McuArchVerificationState::DerivedFromSameSignal
        );
        assert_eq!(derived_only.identity_state, ClassifierIdentityState::Confirmed);
        assert!(matches_mcu_arch(&derived_only, &[McuArch::Rh850]));

        let mut rh_xref = CodeXrefReport::empty();
        rh_xref.arch = CpuArch::Rh850V850;
        rh_xref.confidence_pairs = 24;
        let corroborated_rh = ClassifierIdentityContext::from_parts_with_xref(
            Some(rh850_fp),
            McuArch::Rh850,
            Some(0x4_0000),
            None,
            Some(&rh_xref),
        );
        assert_eq!(
            corroborated_rh.mcu_arch_verified,
            McuArchVerificationState::IndependentlyCorroborated
        );

        let edc17_fp = EcuFingerprint {
            manufacturer: "Bosch".to_string(),
            family: "Bosch EDC17".to_string(),
            variant: Some("2048 KiB TriCore".to_string()),
            cal_ids: Vec::new(),
            hw_numbers: vec!["0281016000".to_string()],
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.92,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        };
        let corroborated_tc = ClassifierIdentityContext::from_parts(
            Some(edc17_fp),
            McuArch::TriCore,
            Some(0x20_0000),
            None,
        );
        assert_eq!(
            corroborated_tc.mcu_arch_verified,
            McuArchVerificationState::IndependentlyCorroborated
        );

        // 4. Honda Keihin + spurious TriCore detection preserves raw mcu_arch as evidence,
        // keeps family identity valid, marks ContradictsFamily, and blocks McuArch([TriCore]).
        let keihin_fp = EcuFingerprint {
            manufacturer: "Keihin".to_string(),
            family: "Honda PGM-FI / Keihin".to_string(),
            variant: Some("256 KiB".to_string()),
            cal_ids: vec!["K61A601".to_string()],
            hw_numbers: Vec::new(),
            sw_numbers: Vec::new(),
            part_numbers: Vec::new(),
            confidence: 0.93,
            evidence: Vec::new(),
            identity_status: EcuIdentityStatus::Confirmed,
            secondary_part_numbers: Vec::new(),
            conflicts: Vec::new(),
        };
        let contradicted =
            ClassifierIdentityContext::from_parts(Some(keihin_fp), McuArch::TriCore, Some(0x4_0000), None);
        assert_eq!(contradicted.mcu_arch, McuArch::TriCore);
        assert_eq!(contradicted.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);
        assert_eq!(contradicted.identity_state, ClassifierIdentityState::Confirmed);
        assert!(!matches_mcu_arch(&contradicted, &[McuArch::TriCore]));
    }

    #[test]
    fn detect_cross_candidate_domain_conflicts_handles_disjoint_and_overlapping_domains() {
        let prop_fuel = ClassificationProposal {
            role_name: "Fuel".to_string(),
            category: "Fuel".to_string(),
            unit: "ms".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 1,
            priority: 100,
        };

        let make_group = |name: &str, cond: MapCondition, id: &str| RuleGroup {
            name: name.to_string(),
            preconditions: vec![ConditionGroup { any_of: vec![cond] }],
            exclusions: Vec::new(),
            identity_requirement: IdentityRequirement::StructuralOnly,
            specificity_tier: Some(SpecificityTier::EcuFamily),
            rules: vec![MapRule {
                id: id.to_string(),
                description: id.to_string(),
                condition_groups: vec![ConditionGroup {
                    any_of: vec![MapCondition::IsCurve(false)],
                }],
                any_of_paths: Vec::new(),
                exclusions: Vec::new(),
                supporting_conditions: Vec::new(),
                mutually_exclusive_with: Vec::new(),
                identity_requirement: Some(IdentityRequirement::StructuralOnly),
                specificity_tier: Some(SpecificityTier::EcuFamily),
                proposal: prop_fuel.clone(),
            }],
        };

        // 1. Disjoint single-condition EcuFamily candidates -> rule_domain_conflict
        let g_bos = make_group("Bosch", MapCondition::EcuFamily(vec!["Bosch EDC17".to_string()]), "r_bosch");
        let g_suz = make_group("Suzuki", MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string()]), "r_suzuki");
        let cands_fam = vec![
            MatchedCandidate {
                group_name: &g_bos.name,
                group: &g_bos,
                rule: &g_bos.rules[0],
                tier: SpecificityTier::EcuFamily,
                supporting_hits: 0,
            },
            MatchedCandidate {
                group_name: &g_suz.name,
                group: &g_suz,
                rule: &g_suz.rules[0],
                tier: SpecificityTier::EcuFamily,
                supporting_hits: 0,
            },
        ];
        match resolve_matched_candidates(&cands_fam, ExtremaRegion::TopLeft, ExtremaRegion::BottomRight) {
            ClassificationDecision::Conflict(cls) => {
                assert_eq!(cls.rule_id, "rule_domain_conflict");
                assert!(!cls.is_proposal);
                assert!(!is_accepted_classification(&cls));
                assert_eq!(cls.competing_rule_ids, vec!["r_bosch", "r_suzuki"]);
                assert!(cls.conflicts.iter().any(|c| c.contains("ECU family")));
            }
            other => panic!("expected Conflict for disjoint families, got {other:?}"),
        }

        // 2. Disjoint single-condition McuArch candidates -> rule_domain_conflict
        let g_tri = make_group("TriCore", MapCondition::McuArch(vec![McuArch::TriCore]), "r_tri");
        let g_rh = make_group("RH850", MapCondition::McuArch(vec![McuArch::Rh850]), "r_rh");
        let cands_arch = vec![
            MatchedCandidate {
                group_name: &g_tri.name,
                group: &g_tri,
                rule: &g_tri.rules[0],
                tier: SpecificityTier::McuArchitecture,
                supporting_hits: 0,
            },
            MatchedCandidate {
                group_name: &g_rh.name,
                group: &g_rh,
                rule: &g_rh.rules[0],
                tier: SpecificityTier::McuArchitecture,
                supporting_hits: 0,
            },
        ];
        match resolve_matched_candidates(&cands_arch, ExtremaRegion::Inner, ExtremaRegion::Inner) {
            ClassificationDecision::Conflict(cls) => {
                assert_eq!(cls.rule_id, "rule_domain_conflict");
                assert!(!cls.is_proposal);
                assert!(cls.conflicts.iter().any(|c| c.contains("MCU architecture")));
            }
            other => panic!("expected Conflict for disjoint arches, got {other:?}"),
        }

        // 3. Disjoint RomSize exact_bytes candidates -> rule_domain_conflict
        let g_256k = make_group(
            "256K",
            MapCondition::RomSize {
                min_bytes: None,
                max_bytes: None,
                exact_bytes: vec![0x4_0000],
            },
            "r_256k",
        );
        let g_2m = make_group(
            "2M",
            MapCondition::RomSize {
                min_bytes: Some(0x10_0000),
                max_bytes: Some(0x40_0000),
                exact_bytes: Vec::new(),
            },
            "r_2m",
        );
        let cands_sz = vec![
            MatchedCandidate {
                group_name: &g_256k.name,
                group: &g_256k,
                rule: &g_256k.rules[0],
                tier: SpecificityTier::RomStructural,
                supporting_hits: 0,
            },
            MatchedCandidate {
                group_name: &g_2m.name,
                group: &g_2m,
                rule: &g_2m.rules[0],
                tier: SpecificityTier::RomStructural,
                supporting_hits: 0,
            },
        ];
        match resolve_matched_candidates(&cands_sz, ExtremaRegion::Inner, ExtremaRegion::Inner) {
            ClassificationDecision::Conflict(cls) => {
                assert_eq!(cls.rule_id, "rule_domain_conflict");
                assert!(!cls.is_proposal);
                assert!(cls.conflicts.iter().any(|c| c.contains("ROM size")));
            }
            other => panic!("expected Conflict for disjoint ROM sizes, got {other:?}"),
        }

        // 4. Overlapping family sets do not false-trigger rule_domain_conflict
        let g_ov1 = make_group(
            "Overlap1",
            MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string(), "Bosch ME7".to_string()]),
            "r_ov1",
        );
        let mut g_ov2 = make_group(
            "Overlap2",
            MapCondition::EcuFamily(vec!["Suzuki Denso RH850".to_string(), "BMW MS43".to_string()]),
            "r_ov2",
        );
        g_ov2.rules[0].proposal.priority = 50;
        let cands_ok = vec![
            MatchedCandidate {
                group_name: &g_ov1.name,
                group: &g_ov1,
                rule: &g_ov1.rules[0],
                tier: SpecificityTier::EcuFamily,
                supporting_hits: 0,
            },
            MatchedCandidate {
                group_name: &g_ov2.name,
                group: &g_ov2,
                rule: &g_ov2.rules[0],
                tier: SpecificityTier::EcuFamily,
                supporting_hits: 0,
            },
        ];
        assert!(matches!(
            resolve_matched_candidates(&cands_ok, ExtremaRegion::TopLeft, ExtremaRegion::BottomRight),
            ClassificationDecision::Matched(ref cls) if cls.rule_id == "r_ov1" && cls.is_proposal
        ));
    }
}
