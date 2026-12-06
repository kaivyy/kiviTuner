//! Read-only offline telemetry log corroboration for generated definitions.
//!
//! Corroborates axis/table operating envelopes strictly from recorded datalog
//! channels (`SignalRoot::RecordedTelemetryChannel`).
//! Safety invariants:
//! - Pure read-only analysis; zero ECU hardware access, flashing, or writes.
//! - Hard ceiling of [`DefinitionMaturityState::LiveReadOnlyCorroborated`]:
//!   NEVER promotes any entry to [`DefinitionMaturityState::OemAuthenticated`].

use serde::{Deserialize, Serialize};

use kivi_defs::model::AxisProvenance;

use crate::confidence_provenance::{
    sha256_hex, ConfidenceDimension, DimensionConfidence, EvidenceOrigin,
    EvidencePayloadDescriptor, EvidencePolarity, EvidenceRecord, SignalRoot, SourceAuthorityTier,
    TechnicalReproducibility, VerificationStatus,
};
use crate::definition_generator::{
    sync_document_workspace_maps, validate_maturity_transition, AxisPatternHint,
    DefinitionMaturityState, KiviNativeDefinitionDocument, MaturityTransitionBasis,
};
use crate::definition_verifier::{decode_map_physical_envelope, decode_rom_axis_values};

const MIN_CORROBORATING_SAMPLES: usize = 5;

/// Summary envelope extracted from a recorded telemetry log channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryChannelSample {
    pub channel_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub min_value: f64,
    pub max_value: f64,
    pub sample_count: usize,
}

/// Collection of recorded read-only channels from one log session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryCorroborationInput {
    pub log_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at_ms: Option<u64>,
    #[serde(default)]
    pub channels: Vec<TelemetryChannelSample>,
}

/// Per-map telemetry matching record and resulting maturity transition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryCorroborationRecord {
    pub map_id: String,
    pub canonical_key: String,
    pub matched_axis_or_output: String,
    pub log_id: String,
    pub channel_name: String,
    pub coverage_ratio: f64,
    pub maturity_before: DefinitionMaturityState,
    pub maturity_after: DefinitionMaturityState,
    pub note: String,
}

/// Aggregate result of read-only offline telemetry corroboration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryCorroborationReport {
    pub log_count: usize,
    pub matched_map_count: usize,
    pub promoted_map_count: usize,
    pub blocked_or_unchanged_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<TelemetryCorroborationRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

fn channel_matches_pattern(ch_name: &str, hint: Option<AxisPatternHint>) -> bool {
    let lower = ch_name.to_ascii_lowercase();
    match hint {
        Some(AxisPatternHint::MonotonicRpm) => {
            lower.contains("rpm") || lower.contains("engine_speed") || lower.contains("n_eng")
        }
        Some(AxisPatternHint::MonotonicLoad) => {
            lower.contains("load")
                || lower.contains("tps")
                || lower.contains("throttle")
                || lower.contains("maf")
        }
        Some(AxisPatternHint::MonotonicTemp) => {
            lower.contains("temp") || lower.contains("ect") || lower.contains("iat")
        }
        Some(AxisPatternHint::MonotonicPressure) => {
            lower.contains("map")
                || lower.contains("boost")
                || lower.contains("baro")
                || lower.contains("press")
        }
        _ => true,
    }
}

fn envelope_coverage_ratio(
    def_lo: f64,
    def_hi: f64,
    chan_lo: f64,
    chan_hi: f64,
) -> Option<f64> {
    if !def_lo.is_finite() || !def_hi.is_finite() || !chan_lo.is_finite() || !chan_hi.is_finite() {
        return None;
    }
    let def_min = def_lo.min(def_hi);
    let def_max = def_lo.max(def_hi);
    let def_span = def_max - def_min;
    if def_span <= 1e-9 || (chan_hi - chan_lo).abs() <= 1e-9 {
        return None;
    }
    let ov_lo = def_min.max(chan_lo);
    let ov_hi = def_max.min(chan_hi);
    if ov_hi <= ov_lo {
        return None;
    }
    let ratio = (ov_hi - ov_lo) / def_span;
    (ratio >= 0.35 && chan_hi <= def_max * 1.25 + 1.0).then_some(ratio.min(1.0))
}

fn build_telemetry_evidence_record(
    log_id: &str,
    channel: &TelemetryChannelSample,
    target_key: &str,
    map_id: &str,
    address: usize,
    rows: usize,
    cols: usize,
    dimension: ConfidenceDimension,
    summary: String,
) -> EvidenceRecord {
    let payload = EvidencePayloadDescriptor {
        dimension,
        polarity: EvidencePolarity::Supports,
        addr_range: Some((address, address)),
        rows_cols: Some((rows, cols)),
        layout_tag: None,
        axis_tag: Some(channel.channel_name.clone()),
        dtype: None,
        endian: None,
        signed_tag: None,
        equation: None,
        unit: channel.unit.clone(),
        semantic_label: Some(map_id.to_string()),
        extra_detail: Some(format!("log={log_id}")),
    };
    let payload_digest = payload.digest();
    let art_digest = sha256_hex(format!("telemetry:{log_id}:{}", channel.channel_name).as_bytes());
    let evidence_id = format!("ev_telem_{}", &sha256_hex(format!("{target_key}:{art_digest}:{payload_digest}").as_bytes())[..16]);

    EvidenceRecord {
        evidence_id,
        evidence_type: format!("telemetry_corroboration_{}", dimension.as_str()),
        producer_id: "kivi_telemetry_corroborator".to_string(),
        canonical_artifact_digest: art_digest.clone(),
        canonical_target_key: target_key.to_string(),
        normalized_payload_digest: payload_digest,
        dimension,
        polarity: EvidencePolarity::Supports,
        source_tier: SourceAuthorityTier::TierB,
        reproducibility: TechnicalReproducibility::DeterministicStructural,
        origin: EvidenceOrigin::AutoInferred,
        origin_artifact_id: format!("telem_{}", &art_digest[..12]),
        source_ref: log_id.to_string(),
        ecu_rom_ref: None,
        definition_ref: Some(map_id.to_string()),
        verification_method: "read_only_offline_datalog_envelope".to_string(),
        verification_status: VerificationStatus::CheckedValid,
        signal_roots: vec![SignalRoot::RecordedTelemetryChannel {
            log_id: log_id.to_string(),
            signal: channel.channel_name.clone(),
        }],
        relations: Vec::new(),
        derived_only: false,
        max_cap: DimensionConfidence::Probable,
        summary,
        contradictions: Vec::new(),
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: None,
    }
}

/// Corroborates generated map drafts strictly offline using recorded datalog channels.
///
/// Promotes eligible maps at most to [`DefinitionMaturityState::LiveReadOnlyCorroborated`]
/// and records [`SignalRoot::RecordedTelemetryChannel`] provenance.
pub fn corroborate_definition_with_recorded_telemetry(
    doc: &mut KiviNativeDefinitionDocument,
    rom: &[u8],
    inputs: &[TelemetryCorroborationInput],
) -> TelemetryCorroborationReport {
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    let mut matched_map_count = 0usize;
    let mut promoted_map_count = 0usize;
    let mut blocked_or_unchanged_count = 0usize;

    if inputs.is_empty() {
        warnings.push("No recorded telemetry logs provided; map maturity unchanged.".to_string());
    }

    for draft in &mut doc.maps {
        let before = draft.maturity;
        if before == DefinitionMaturityState::RejectedOrConflicting {
            blocked_or_unchanged_count += 1;
            continue;
        }
        let m = &draft.map_def;
        let Ok((map_lo, map_hi, _)) = decode_map_physical_envelope(m, rom) else {
            blocked_or_unchanged_count += 1;
            continue;
        };

        let x_env = m.x_axis.as_ref().and_then(|ax| {
            if ax.effective_provenance() == AxisProvenance::RomBacked {
                decode_rom_axis_values(ax, rom).ok().and_then(|vals| {
                    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    (vals.len() >= 2 && lo.is_finite() && hi.is_finite()).then_some((lo, hi))
                })
            } else {
                draft
                    .x_axis_inference
                    .as_ref()
                    .and_then(|inf| inf.min_raw.zip(inf.max_raw))
            }
        });
        let x_hint = draft.x_axis_inference.as_ref().map(|inf| inf.pattern_hint);

        let mut best: Option<(String, &TelemetryChannelSample, String, f64, ConfidenceDimension)> = None;
        for input in inputs {
            for ch in &input.channels {
                if ch.sample_count < MIN_CORROBORATING_SAMPLES {
                    continue;
                }
                if let Some((ax_lo, ax_hi)) = x_env {
                    if channel_matches_pattern(&ch.channel_name, x_hint) {
                        if let Some(cov) = envelope_coverage_ratio(ax_lo, ax_hi, ch.min_value, ch.max_value) {
                            if best.as_ref().is_none_or(|b| cov > b.3) {
                                best = Some((
                                    input.log_id.clone(),
                                    ch,
                                    "x_axis".to_string(),
                                    cov,
                                    ConfidenceDimension::AxisIdentification,
                                ));
                            }
                        }
                    }
                }
                if best.is_none() {
                    if let Some(cov) = envelope_coverage_ratio(map_lo, map_hi, ch.min_value, ch.max_value) {
                        best = Some((
                            input.log_id.clone(),
                            ch,
                            "map_output".to_string(),
                            cov,
                            ConfidenceDimension::ConversionScaling,
                        ));
                    }
                }
            }
        }

        let Some((log_id, ch, target_part, coverage_ratio, dim)) = best else {
            blocked_or_unchanged_count += 1;
            continue;
        };

        matched_map_count += 1;
        let summary = format!(
            "Read-only telemetry log '{}' channel '{}' [{:.2}..{:.2}] ({} samples) covers {:.0}% of {} envelope",
            log_id,
            ch.channel_name,
            ch.min_value,
            ch.max_value,
            ch.sample_count,
            coverage_ratio * 100.0,
            target_part
        );
        let ev = build_telemetry_evidence_record(
            &log_id,
            ch,
            &draft.canonical_identity.canonical_key,
            &m.id,
            m.address,
            m.rows,
            m.cols,
            dim,
            summary.clone(),
        );
        if !draft.evidence_records.iter().any(|existing| existing.evidence_id == ev.evidence_id) {
            draft.evidence_records.push(ev);
        }

        let after = if before == DefinitionMaturityState::OemAuthenticated {
            DefinitionMaturityState::OemAuthenticated
        } else {
            validate_maturity_transition(
                before,
                DefinitionMaturityState::LiveReadOnlyCorroborated,
                MaturityTransitionBasis::RecordedReadOnlyTelemetry,
            )
            .unwrap_or(before)
        };
        if after != before && after == DefinitionMaturityState::LiveReadOnlyCorroborated {
            promoted_map_count += 1;
        }
        draft.maturity = after;

        records.push(TelemetryCorroborationRecord {
            map_id: m.id.clone(),
            canonical_key: draft.canonical_identity.canonical_key.clone(),
            matched_axis_or_output: target_part,
            log_id,
            channel_name: ch.channel_name.clone(),
            coverage_ratio,
            maturity_before: before,
            maturity_after: after,
            note: summary,
        });
    }

    sync_document_workspace_maps(doc);
    TelemetryCorroborationReport {
        log_count: inputs.len(),
        matched_map_count,
        promoted_map_count,
        blocked_or_unchanged_count,
        records,
        warnings,
    }
}
