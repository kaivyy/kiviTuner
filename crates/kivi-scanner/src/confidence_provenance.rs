//! Authoritative Phase 1D.3 Confidence & Evidence Provenance Engine.
//!
//! Models forensic ECU/map observations separately from raw artifact digests and
//! heuristic detector scores:
//! - Canonical evidence identity preserves semantic distinctions in addresses,
//!   dimensions, layout, axes, data types, signedness/endianness, scaling,
//!   units, interpretations, and polarity.
//! - Transitive `DerivedFrom` ancestry closure and shared `SignalRoot` sets
//!   block direct, indirect, and circular corroboration.
//! - Confidence is tracked strictly independently across twelve explicit
//!   dimensions and six categorical states (`Unknown`..`Contradicted`).
//! - Evidence counts are source counts, never uncalibrated probabilities.


#[path = "confidence_provenance_schema.rs"]
mod schema;
#[path = "confidence_provenance_canonical.rs"]
mod canonical;
#[path = "confidence_provenance_store.rs"]
mod store;
#[path = "confidence_provenance_corroboration.rs"]
mod corroboration;

pub use canonical::{
    normalized_text_sha256, sha256_hex, CanonicalAxisKey, CanonicalEvidenceKey,
    CanonicalMapDeclarationKey, CanonicalScalingKey, EvidencePayloadDescriptor, EvidenceRecord,
};
pub use schema::*;
pub use store::EvidenceStore;

#[cfg(test)]
mod tests {
    use super::*;
    use kivi_core::types::{DType, Endian};

    fn mk_artifact(id: &str, kind: ArtifactKind, sha: &str) -> OriginArtifact {
        OriginArtifact {
            artifact_id: id.to_string(),
            artifact_kind: kind,
            source_ref: format!("{id}.bin"),
            source_dataset_id: Some("test_corpus".to_string()),
            source_sha256: Some(sha.to_string()),
            normalized_content_sha256: Some(sha.to_string()),
            content_hash_available: true,
            observed_timestamp: Some("2026-12-03T00:00:00Z".to_string()),
            timestamp_is_cryptographic_proof: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mk_record(
        id: &str,
        producer: &str,
        art_digest: &str,
        target: &str,
        dim: ConfidenceDimension,
        tier: SourceAuthorityTier,
        root: SignalRoot,
        payload: EvidencePayloadDescriptor,
    ) -> EvidenceRecord {
        EvidenceRecord {
            evidence_id: id.to_string(),
            evidence_type: format!("{producer}_{}", dim.as_str()),
            producer_id: producer.to_string(),
            canonical_artifact_digest: art_digest.to_string(),
            canonical_target_key: target.to_string(),
            normalized_payload_digest: payload.digest(),
            dimension: dim,
            polarity: EvidencePolarity::Supports,
            source_tier: tier,
            reproducibility: TechnicalReproducibility::DeterministicStructural,
            origin: EvidenceOrigin::AutoInferred,
            origin_artifact_id: format!("art_{art_digest}"),
            source_ref: format!("{id}_src"),
            ecu_rom_ref: Some("rom_ref".to_string()),
            definition_ref: None,
            verification_method: "test_method".to_string(),
            verification_status: VerificationStatus::CheckedValid,
            signal_roots: vec![root],
            relations: Vec::new(),
            derived_only: false,
            max_cap: DimensionConfidence::Verified,
            summary: format!("{producer} observation"),
            contradictions: Vec::new(),
            duplicate_aliases: Vec::new(),
            provenance_complete: true,
            benchmark_or_test_ref: None,
        }
    }

    #[test]
    fn canonical_dedup_is_idempotent_order_independent_and_preserves_semantic_differences() {
        let payload_a = EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::RomAddress,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((0x1EA76, 0x1EBF6)),
            rows_cols: Some((16, 12)),
            layout_tag: Some("row_major".to_string()),
            axis_tag: Some("rom_backed_u16_le".to_string()),
            dtype: Some(DType::U16),
            endian: Some(Endian::Little),
            signed_tag: Some(false),
            equation: Some("X*0.75".to_string()),
            unit: Some("deg".to_string()),
            semantic_label: Some("Ignition Advance".to_string()),
            extra_detail: None,
        };
        let mut payload_b = payload_a.clone();
        payload_b.rows_cols = Some((12, 16)); // Same address, different dims -> MUST NOT collapse!
        let mut payload_c = payload_a.clone();
        payload_c.equation = Some("X*0.5".to_string()); // Different conversion -> MUST NOT collapse!
        let mut payload_d = payload_a.clone();
        payload_d.unit = Some("ms".to_string()); // Different unit -> MUST NOT collapse!
        let mut payload_e = payload_a.clone();
        payload_e.endian = Some(Endian::Big); // Different endianness -> MUST NOT collapse!

        let r1 = mk_record(
            "rec_b",
            "xdf_decl",
            "sha_xdf_1",
            "map_0x1EA76",
            ConfidenceDimension::RomAddress,
            SourceAuthorityTier::TierB,
            SignalRoot::DefinitionMapSpec {
                artifact_id: "art_xdf_1".to_string(),
                canonical_decl_key: "k1".to_string(),
            },
            payload_a.clone(),
        );
        let mut r2 = r1.clone();
        r2.evidence_id = "rec_a".to_string(); // Exact duplicate copy with different ID

        let r_dims = mk_record(
            "rec_dims",
            "xdf_decl",
            "sha_xdf_1",
            "map_0x1EA76",
            ConfidenceDimension::RomAddress,
            SourceAuthorityTier::TierB,
            SignalRoot::DefinitionMapSpec {
                artifact_id: "art_xdf_1".to_string(),
                canonical_decl_key: "k2".to_string(),
            },
            payload_b,
        );
        let r_scale = mk_record(
            "rec_scale",
            "xdf_decl",
            "sha_xdf_1",
            "map_0x1EA76",
            ConfidenceDimension::RomAddress,
            SourceAuthorityTier::TierB,
            SignalRoot::DefinitionMapSpec {
                artifact_id: "art_xdf_1".to_string(),
                canonical_decl_key: "k3".to_string(),
            },
            payload_c,
        );
        let r_unit = mk_record(
            "rec_unit",
            "xdf_decl",
            "sha_xdf_1",
            "map_0x1EA76",
            ConfidenceDimension::RomAddress,
            SourceAuthorityTier::TierB,
            SignalRoot::DefinitionMapSpec {
                artifact_id: "art_xdf_1".to_string(),
                canonical_decl_key: "k4".to_string(),
            },
            payload_d,
        );
        let r_endian = mk_record(
            "rec_endian",
            "xdf_decl",
            "sha_xdf_1",
            "map_0x1EA76",
            ConfidenceDimension::RomAddress,
            SourceAuthorityTier::TierB,
            SignalRoot::DefinitionMapSpec {
                artifact_id: "art_xdf_1".to_string(),
                canonical_decl_key: "k5".to_string(),
            },
            payload_e,
        );

        let mut store_fwd = EvidenceStore::new();
        for rec in [
            r1.clone(),
            r2.clone(),
            r_dims.clone(),
            r_scale.clone(),
            r_unit.clone(),
            r_endian.clone(),
        ] {
            store_fwd.insert_record(rec);
        }
        let mut store_rev = EvidenceStore::new();
        for rec in [r_endian, r_unit, r_scale, r_dims, r2, r1] {
            store_rev.insert_record(rec);
        }

        // Exact duplicate ("rec_a" vs "rec_b") collapsed deterministically into "rec_a" regardless of order!
        assert_eq!(store_fwd.records.len(), 5);
        assert_eq!(store_fwd.records, store_rev.records);
        assert_eq!(
            store_fwd.records["rec_a"].duplicate_aliases,
            vec!["rec_b".to_string()]
        );
    }

    #[test]
    fn ancestry_indirect_cycles_and_shared_roots_block_false_corroboration() {
        let mut store = EvidenceStore::new();
        store.register_artifact(mk_artifact("rom1", ArtifactKind::RomBinary, "abcd"));
        let p = |d| EvidencePayloadDescriptor {
            dimension: d,
            polarity: EvidencePolarity::Supports,
            addr_range: None,
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: None,
            unit: None,
            semantic_label: Some("RH850".to_string()),
            extra_detail: None,
        };

        // Shared SignalRoot (`SH850` ASCII) across different producers/IDs -> NOT independent!
        let r_fp = mk_record(
            "ev_fp",
            "ecu_fingerprint",
            "abcd",
            "ecu_rom",
            ConfidenceDimension::McuArchitecture,
            SourceAuthorityTier::TierC,
            SignalRoot::RomAsciiToken {
                artifact_id: "rom1".to_string(),
                token: "SH850".to_string(),
                offset: 0x100,
            },
            p(ConfidenceDimension::McuArchitecture),
        );
        let r_mcu = mk_record(
            "ev_mcu",
            "mcu_arch",
            "abcd",
            "ecu_rom",
            ConfidenceDimension::McuArchitecture,
            SourceAuthorityTier::TierC,
            SignalRoot::RomAsciiToken {
                artifact_id: "rom1".to_string(),
                token: "SH850".to_string(),
                offset: 0x100,
            },
            p(ConfidenceDimension::McuArchitecture),
        );
        // Orthogonal multi-word ISA scan from `code_xref` on same ROM -> IS independent!
        let r_xref = mk_record(
            "ev_xref",
            "code_xref",
            "abcd",
            "ecu_rom",
            ConfidenceDimension::McuArchitecture,
            SourceAuthorityTier::TierB,
            SignalRoot::IsaMultiWordPairScan {
                artifact_id: "rom1".to_string(),
                arch_family: "Rh850V850".to_string(),
            },
            p(ConfidenceDimension::McuArchitecture),
        );
        store.insert_record(r_fp);
        store.insert_record(r_mcu);
        store.insert_record(r_xref);

        assert!(!store.can_corroborate("ev_fp", "ev_mcu").is_independent);
        assert!(store.can_corroborate("ev_fp", "ev_xref").is_independent);
        // Indirect cycle A -> B -> C -> A rejected cleanly!
        assert!(store.add_derivation_edge("ev_mcu", "ev_fp").is_ok());
        let err = store
            .add_derivation_edge("ev_fp", "ev_mcu")
            .expect_err("indirect/2-hop cycle must be blocked");
        assert_eq!(err.attempted_child, "ev_fp");
        assert_eq!(store.cycle_rejections.len(), 1);

        let report =
            store.independent_source_count(Some("ecu_rom"), ConfidenceDimension::McuArchitecture);
        assert_eq!(report.direct_independent_source_count, 2); // {ev_fp+ev_mcu} and {ev_xref}
    }

    #[test]
    fn preserves_all_12_dimensions_independently_and_never_suppresses_contradictions() {
        let mut store = EvidenceStore::new();
        let mut r_id = mk_record(
            "ev_id",
            "rom_identity",
            "k61",
            "k61_target",
            ConfidenceDimension::EcuIdentity,
            SourceAuthorityTier::TierB,
            SignalRoot::RomAsciiToken {
                artifact_id: "rom_k61".to_string(),
                token: "K61A601".to_string(),
                offset: 0x2000,
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::EcuIdentity,
                polarity: EvidencePolarity::Supports,
                addr_range: None,
                rows_cols: None,
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some("Honda Keihin".to_string()),
                extra_detail: None,
            },
        );
        r_id.verification_status = VerificationStatus::CheckedValid;

        let mut r_tc_raw = mk_record(
            "ev_tc_raw",
            "mcu_arch",
            "k61",
            "k61_target",
            ConfidenceDimension::McuArchitecture,
            SourceAuthorityTier::TierC,
            SignalRoot::RomByteSpan {
                artifact_id: "rom_k61".to_string(),
                start: 0,
                end: 262_144,
                tag: "tc_pflash_refs".to_string(),
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::McuArchitecture,
                polarity: EvidencePolarity::Supports,
                addr_range: None,
                rows_cols: None,
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some("TriCore".to_string()),
                extra_detail: Some("0.91".to_string()),
            },
        );
        r_tc_raw.verification_status = VerificationStatus::Unverified;

        let mut r_tc_contra = r_tc_raw.clone();
        r_tc_contra.evidence_id = "ev_tc_contra".to_string();
        r_tc_contra.polarity = EvidencePolarity::Contradicts;
        r_tc_contra.verification_status = VerificationStatus::CheckedFailed;
        r_tc_contra.summary = "Zero BMHD and incompatible with Honda PGM-FI / Keihin".to_string();
        r_tc_contra.normalized_payload_digest = sha256_hex(b"contradict_tricore");

        store.insert_record(r_id);
        store.insert_record(r_tc_raw);
        store.insert_record(r_tc_contra);

        let profile = store.build_profile("k61_target");
        assert_eq!(profile.dimensions.len(), 12);
        assert_eq!(
            profile.state_of(ConfidenceDimension::EcuIdentity),
            DimensionConfidence::Verified
        );
        assert_eq!(
            profile.state_of(ConfidenceDimension::McuArchitecture),
            DimensionConfidence::Contradicted
        );
        assert_eq!(
            profile.state_of(ConfidenceDimension::EcuVariant),
            DimensionConfidence::Unknown
        );
        assert_eq!(
            profile.state_of(ConfidenceDimension::SemanticClassification),
            DimensionConfidence::Unknown
        );
        assert!(profile.has_any_contradiction());
    }
}
