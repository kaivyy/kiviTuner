use kivi_core::types::{DType, Endian};
use kivi_defs::model::AxisProvenance;
use kivi_scanner::confidence_provenance::{
    normalized_text_sha256, sha256_hex, ArtifactKind, CanonicalAxisKey, CanonicalMapDeclarationKey,
    CanonicalScalingKey, ConfidenceDimension, DimensionConfidence, EvidenceOrigin,
    EvidencePayloadDescriptor, EvidencePolarity, EvidenceRecord, EvidenceRelation, EvidenceStore,
    InsertRecordOutcome, OriginArtifact, SignalRoot, SourceAuthorityTier, TechnicalReproducibility,
    VerificationStatus,
};

fn base_artifact(id: &str, kind: ArtifactKind, raw: &[u8]) -> OriginArtifact {
    let sha = sha256_hex(raw);
    OriginArtifact {
        artifact_id: id.to_string(),
        artifact_kind: kind,
        source_ref: format!("{id}.dat"),
        source_dataset_id: Some("corpus_test".to_string()),
        source_sha256: Some(sha.clone()),
        normalized_content_sha256: Some(sha),
        content_hash_available: true,
        observed_timestamp: Some("2026-12-03T12:00:00Z".to_string()),
        timestamp_is_cryptographic_proof: true, // Store must sanitize non-signed timestamps to false!
    }
}

#[allow(clippy::too_many_arguments)]
fn make_rec(
    id: &str,
    producer: &str,
    digest: &str,
    target: &str,
    dim: ConfidenceDimension,
    polarity: EvidencePolarity,
    tier: SourceAuthorityTier,
    status: VerificationStatus,
    root: SignalRoot,
    label: &str,
) -> EvidenceRecord {
    let payload = EvidencePayloadDescriptor {
        dimension: dim,
        polarity,
        addr_range: Some((0x4000, 0x4200)),
        rows_cols: Some((16, 16)),
        layout_tag: Some("Calibration".to_string()),
        axis_tag: Some("RomBacked".to_string()),
        dtype: Some(DType::U16),
        endian: Some(Endian::Little),
        signed_tag: Some(false),
        equation: Some("X*0.1".to_string()),
        unit: Some("deg".to_string()),
        semantic_label: Some(label.to_string()),
        extra_detail: None,
    };
    EvidenceRecord {
        evidence_id: id.to_string(),
        evidence_type: format!("{producer}_obs"),
        producer_id: producer.to_string(),
        canonical_artifact_digest: digest.to_string(),
        canonical_target_key: target.to_string(),
        normalized_payload_digest: payload.digest(),
        dimension: dim,
        polarity,
        source_tier: tier,
        reproducibility: TechnicalReproducibility::DeterministicStructural,
        origin: EvidenceOrigin::AutoInferred,
        origin_artifact_id: format!("art_{digest}"),
        source_ref: format!("{id}_src"),
        ecu_rom_ref: Some("rom".to_string()),
        definition_ref: None,
        verification_method: "unit_check".to_string(),
        verification_status: status,
        signal_roots: vec![root],
        relations: Vec::new(),
        derived_only: false,
        max_cap: DimensionConfidence::Verified,
        summary: format!("{id}:{label}"),
        contradictions: Vec::new(),
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: Some("confidence_provenance_test".to_string()),
    }
}

#[test]
fn utf16le_vs_utf8_normalized_digest_and_canonical_map_key_distinctions() {
    let xml = "<XDFFORMAT version=\"1.60\">\r\n  <title>32920-41G00</title>\r\n</XDFFORMAT>";
    let mut utf16le_with_bom = vec![0xFFu8, 0xFE];
    for u in xml.encode_utf16() {
        utf16le_with_bom.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(
        normalized_text_sha256(xml.as_bytes()),
        normalized_text_sha256(&utf16le_with_bom),
        "UTF-16LE BOM vs UTF-8 CRLF copy must produce identical canonical digest"
    );

    // Volvo 50GPHJ 0x1EA76 distinction: 16x12 vs 12x16 at the identical ROM offset stay distinct.
    let k_16x12 = CanonicalMapDeclarationKey {
        definition_digest: "50gphj_sha".to_string(),
        translated_rom_address: 0x1EA76,
        rows: 16,
        cols: 12,
        dtype: DType::U16,
        endian: Endian::Big,
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        x_axis_key: Some(CanonicalAxisKey {
            provenance: AxisProvenance::RomBacked,
            address: 0x1EA5E,
            length: 12,
            dtype: DType::U16,
            endian: Endian::Big,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            values_digest: None,
        }),
        y_axis_key: None,
        scaling_key: CanonicalScalingKey {
            equation: "X*0.75".to_string(),
            unit: "deg".to_string(),
            decimals: 2,
        },
    };
    let mut k_12x16 = k_16x12.clone();
    k_12x16.rows = 12;
    k_12x16.cols = 16;
    assert_ne!(k_16x12.canonical_digest(), k_12x16.canonical_digest());

    let mut store = EvidenceStore::new();
    let art = base_artifact("xdf_utf8", ArtifactKind::DefinitionXdf, xml.as_bytes());
    let art_id = art.artifact_id.clone();
    store.register_artifact(art);
    assert!(
        !store.artifacts[&art_id].timestamp_is_cryptographic_proof,
        "timestamps without signed manifest must remain informational"
    );
}

#[test]
fn multi_hop_cycle_detection_shared_upstream_and_missing_provenance_guards() {
    let mut store = EvidenceStore::new();
    let r_a = make_rec(
        "ev_a",
        "damos_parser",
        "sha_damos",
        "audi_map_kfzw",
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::DefinitionMapSpec {
            artifact_id: "damos".to_string(),
            canonical_decl_key: "kfzw".to_string(),
        },
        "KFZW",
    );
    let r_b = make_rec(
        "ev_b",
        "xdf_parser",
        "sha_xdf",
        "audi_map_kfzw",
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierC,
        VerificationStatus::CheckedValid,
        SignalRoot::DefinitionMapSpec {
            artifact_id: "xdf".to_string(),
            canonical_decl_key: "kfzw".to_string(),
        },
        "KFZW",
    );
    let r_c = make_rec(
        "ev_c",
        "derived_stage",
        "sha_c",
        "audi_map_kfzw",
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::RomXrefPointerArray {
            artifact_id: "rom".to_string(),
            xref_class: "ValidatedStructuralXref".to_string(),
            target_address: 0x4000,
        },
        "KFZW",
    );

    store.insert_record(r_a);
    store.insert_record(r_b);
    store.insert_record(r_c);

    // Different hashes & formats (XDF vs DAMOS) with PotentialSharedUpstream must NOT count as 2!
    store
        .add_relation(
            "ev_b",
            EvidenceRelation::PotentialSharedUpstream {
                peer_evidence_id: "ev_a".to_string(),
                assumption: "ME7 community XDF derived from factory DAMOS offsets".to_string(),
            },
        )
        .unwrap();
    assert!(!store.can_corroborate("ev_a", "ev_b").is_independent);

    // Build 3-node chain C -> B -> A and verify closing A -> C is rejected!
    store.add_derivation_edge("ev_c", "ev_b").unwrap();
    store.add_derivation_edge("ev_b", "ev_a").unwrap();
    let cyc = store
        .add_derivation_edge("ev_a", "ev_c")
        .expect_err("3-hop indirect cycle must be rejected");
    assert_eq!(cyc.attempted_child, "ev_a");
    assert_eq!(cyc.attempted_parent, "ev_c");
    assert!(!store.can_corroborate("ev_c", "ev_a").is_independent);

    // Missing / malformed metadata records NEVER merge and NEVER count as independent sources.
    let mut bad1 = make_rec(
        "bad_1",
        "unknown_src",
        "",
        "audi_map_kfzw",
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::MalformedOrMissing {
            reason: "missing sha256".to_string(),
        },
        "KFZW",
    );
    bad1.provenance_complete = false;
    let mut bad2 = bad1.clone();
    bad2.evidence_id = "bad_2".to_string();

    assert!(matches!(
        store.insert_record(bad1),
        InsertRecordOutcome::PreservedNonEquivalent { .. }
    ));
    assert!(matches!(
        store.insert_record(bad2),
        InsertRecordOutcome::PreservedNonEquivalent { .. }
    ));
    assert!(!store.can_corroborate("bad_1", "bad_2").is_independent);

    // Empty evidence_id handled safely without panic or silent merge.
    let mut empty_id = make_rec(
        "   ",
        "broken",
        "digest",
        "audi_map_kfzw",
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierC,
        VerificationStatus::Unverified,
        SignalRoot::DefinitionHeaderMeta {
            artifact_id: "x".to_string(),
            field: "title".to_string(),
        },
        "KFZW",
    );
    empty_id.provenance_complete = true;
    assert!(matches!(
        store.insert_record(empty_id),
        InsertRecordOutcome::PreservedNonEquivalent { .. }
    ));

    let src_report =
        store.independent_source_count(Some("audi_map_kfzw"), ConfidenceDimension::RomAddress);
    assert_eq!(src_report.direct_independent_source_count, 1);
    assert!(src_report.excluded_incomplete_provenance_ids.len() >= 3);
}

#[test]
fn exercises_all_six_states_twelve_dimensions_and_ms43_disjoint_priors() {
    let mut store = EvidenceStore::new();
    let tk = "ms43_430069_map";

    // 1. Verified: EcuIdentity (Tier B CheckedValid)
    store.insert_record(make_rec(
        "id_ok",
        "rom_identity",
        "rom_ms43",
        tk,
        ConfidenceDimension::EcuIdentity,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::RomAsciiToken {
            artifact_id: "rom_ms43".to_string(),
            token: "MS43".to_string(),
            offset: 0x100,
        },
        "BMW MS43",
    ));

    // 2. Probable: SemanticClassification capped by Tier C community XDF
    let mut sem_prob = make_rec(
        "sem_xdf",
        "community_xdf",
        "xdf_ms43",
        tk,
        ConfidenceDimension::SemanticClassification,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierC,
        VerificationStatus::CheckedValid,
        SignalRoot::DefinitionMapSpec {
            artifact_id: "xdf_ms43".to_string(),
            canonical_decl_key: tk.to_string(),
        },
        "Main Spark",
    );
    sem_prob.max_cap = DimensionConfidence::Probable;
    store.insert_record(sem_prob);

    // 3. WeakEvidence: Tier C unverified DataDimensions heuristic
    store.insert_record(make_rec(
        "dim_weak",
        "blind_shape",
        "rom_ms43",
        tk,
        ConfidenceDimension::DataDimensions,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierC,
        VerificationStatus::Unverified,
        SignalRoot::RomByteSpan {
            artifact_id: "rom_ms43".to_string(),
            start: 0x2000,
            end: 0x2200,
            tag: "shape_only".to_string(),
        },
        "16x16",
    ));

    // 4. Unverified: Missing provenance record on DataType
    let mut dtype_unver = make_rec(
        "dt_unver",
        "heuristic",
        "",
        tk,
        ConfidenceDimension::DataType,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::Unverified,
        SignalRoot::MalformedOrMissing {
            reason: "no artifact sha".to_string(),
        },
        "U16",
    );
    dtype_unver.provenance_complete = false;
    store.insert_record(dtype_unver);

    // 5. Contradicted: SignednessEndianness has 3 positive Tier B records + 1 Contradicts -> Contradicted!
    for i in 0..3 {
        store.insert_record(make_rec(
            &format!("end_sup_{i}"),
            &format!("prod_{i}"),
            &format!("art_{i}"),
            tk,
            ConfidenceDimension::SignednessEndianness,
            EvidencePolarity::Supports,
            SourceAuthorityTier::TierB,
            VerificationStatus::CheckedValid,
            SignalRoot::RomByteSpan {
                artifact_id: format!("art_{i}"),
                start: i * 16,
                end: i * 16 + 8,
                tag: "le_roughness".to_string(),
            },
            "Little",
        ));
    }
    store.insert_record(make_rec(
        "end_contra",
        "xdf_header",
        "xdf_ms43",
        tk,
        ConfidenceDimension::SignednessEndianness,
        EvidencePolarity::Contradicts,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedFailed,
        SignalRoot::DefinitionHeaderMeta {
            artifact_id: "xdf_ms43".to_string(),
            field: "endian".to_string(),
        },
        "Big vs Little conflict",
    ));

    // 6. Unknown: remaining dimensions never touched stay Unknown.
    // MS43 McuArchitecture: 1 direct ISA scan + 1 derived family prior with disjoint SignalRoot!
    store.insert_record(make_rec(
        "mcu_isa",
        "code_xref",
        "rom_ms43",
        tk,
        ConfidenceDimension::McuArchitecture,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::IsaMultiWordPairScan {
            artifact_id: "rom_ms43".to_string(),
            arch_family: "C166".to_string(),
        },
        "C166",
    ));
    let mut fam_prior = make_rec(
        "mcu_fam_prior",
        "family_prior",
        "rom_ms43",
        tk,
        ConfidenceDimension::McuArchitecture,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        VerificationStatus::CheckedValid,
        SignalRoot::RomAsciiToken {
            artifact_id: "rom_ms43".to_string(),
            token: "MS43".to_string(),
            offset: 0x100,
        },
        "C166",
    );
    fam_prior.derived_only = true;
    fam_prior.max_cap = DimensionConfidence::WeakEvidence;
    fam_prior.relations.push(EvidenceRelation::DerivedFrom {
        parent_evidence_id: "id_ok".to_string(),
    });
    store.insert_record(fam_prior);

    let prof = store.build_profile(tk);
    assert_eq!(prof.dimensions.len(), 12);
    assert_eq!(
        prof.state_of(ConfidenceDimension::EcuIdentity),
        DimensionConfidence::Verified
    );
    assert_eq!(
        prof.state_of(ConfidenceDimension::SemanticClassification),
        DimensionConfidence::Probable
    );
    assert_eq!(
        prof.state_of(ConfidenceDimension::DataDimensions),
        DimensionConfidence::WeakEvidence
    );
    assert_eq!(
        prof.state_of(ConfidenceDimension::DataType),
        DimensionConfidence::Unverified
    );
    assert_eq!(
        prof.state_of(ConfidenceDimension::SignednessEndianness),
        DimensionConfidence::Contradicted
    );
    assert_eq!(
        prof.state_of(ConfidenceDimension::ConversionScaling),
        DimensionConfidence::Unknown
    );

    let mcu_entry = &prof.dimensions[&ConfidenceDimension::McuArchitecture];
    assert_eq!(mcu_entry.confidence, DimensionConfidence::Verified);
    assert_eq!(mcu_entry.direct_independent_source_count, 1);
    assert_eq!(mcu_entry.corroborating_disjoint_priors, 1);

    // Profile key ordering matches ConfidenceDimension::ALL deterministically.
    let keys: Vec<ConfidenceDimension> = prof.dimensions.keys().copied().collect();
    assert_eq!(keys, ConfidenceDimension::ALL);
}
