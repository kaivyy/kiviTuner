//! Canonical map/evidence keys, payload digests, and text/byte hashing helpers.

use sha2::{Digest, Sha256};

use serde::{Deserialize, Serialize};

use kivi_core::types::{DType, Endian};
use kivi_defs::model::AxisProvenance;

use super::schema::*;

/// Canonical axis declaration key separating distinct axis interpretations at one map address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalAxisKey {
    pub provenance: AxisProvenance,
    pub address: usize,
    pub length: usize,
    pub dtype: DType,
    pub endian: Endian,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub values_digest: Option<String>,
}

/// Canonical scaling specification key preserving unit, formula, and precision differences.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CanonicalScalingKey {
    pub equation: String,
    pub unit: String,
    pub decimals: u8,
}

/// Full 12-field canonical map declaration identity (stage-1 R6 invariant).
///
/// Exact copies (identical fields) collapse into duplicates; distinct axis or
/// dimension interpretations at the same ROM offset remain separate records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalMapDeclarationKey {
    pub definition_digest: String,
    pub translated_rom_address: usize,
    pub rows: usize,
    pub cols: usize,
    pub dtype: DType,
    pub endian: Endian,
    pub column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub x_axis_key: Option<CanonicalAxisKey>,
    pub y_axis_key: Option<CanonicalAxisKey>,
    pub scaling_key: CanonicalScalingKey,
}

impl CanonicalMapDeclarationKey {
    /// Computes a collision-free length-prefixed SHA-256 hex digest of every field.
    pub fn canonical_digest(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_else(|_| format!("{self:?}"));
        sha256_hex(json.as_bytes())
    }
}

/// Canonical 5-tuple evidence identity specified by Slice 1 Section 4.2.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CanonicalEvidenceKey {
    pub evidence_type: String,
    pub producer_id: String,
    pub canonical_artifact_digest: String,
    pub canonical_target_key: String,
    pub normalized_payload_digest: String,
}

impl CanonicalEvidenceKey {
    /// Serializes cleanly into a deterministic collision-free hex key via length-prefixed hashing.
    pub fn stable_hash(&self) -> String {
        let mut hasher = Sha256::new();
        for field in [
            self.evidence_type.as_str(),
            self.producer_id.as_str(),
            self.canonical_artifact_digest.as_str(),
            self.canonical_target_key.as_str(),
            self.normalized_payload_digest.as_str(),
        ] {
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
        format!("{:x}", hasher.finalize())
    }
}

/// Normalized semantic payload fields hashed into `normalized_payload_digest` so semantic
/// variations never collide during canonical deduplication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidencePayloadDescriptor {
    pub dimension: ConfidenceDimension,
    pub polarity: EvidencePolarity,
    #[serde(default)]
    pub addr_range: Option<(usize, usize)>,
    #[serde(default)]
    pub rows_cols: Option<(usize, usize)>,
    #[serde(default)]
    pub layout_tag: Option<String>,
    #[serde(default)]
    pub axis_tag: Option<String>,
    #[serde(default)]
    pub dtype: Option<DType>,
    #[serde(default)]
    pub endian: Option<Endian>,
    #[serde(default)]
    pub signed_tag: Option<bool>,
    #[serde(default)]
    pub equation: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub semantic_label: Option<String>,
    #[serde(default)]
    pub extra_detail: Option<String>,
}

impl EvidencePayloadDescriptor {
    /// Deterministic SHA-256 digest of all normalized semantic attributes.
    pub fn digest(&self) -> String {
        let encoded = serde_json::to_string(self).unwrap_or_else(|_| format!("{self:?}"));
        sha256_hex(encoded.as_bytes())
    }
}

/// Individual evidence observation supporting or contradicting a claim on one dimension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub evidence_id: String,
    pub evidence_type: String,
    pub producer_id: String,
    pub canonical_artifact_digest: String,
    pub canonical_target_key: String,
    pub normalized_payload_digest: String,
    pub dimension: ConfidenceDimension,
    pub polarity: EvidencePolarity,
    pub source_tier: SourceAuthorityTier,
    pub reproducibility: TechnicalReproducibility,
    pub origin: EvidenceOrigin,
    pub origin_artifact_id: String,
    pub source_ref: String,
    #[serde(default)]
    pub ecu_rom_ref: Option<String>,
    #[serde(default)]
    pub definition_ref: Option<String>,
    pub verification_method: String,
    pub verification_status: VerificationStatus,
    pub signal_roots: Vec<SignalRoot>,
    #[serde(default)]
    pub relations: Vec<EvidenceRelation>,
    /// True when the record is derived from another inference/dimension (e.g., family->MCU prior)
    /// and therefore excluded from `direct_independent_source_count`.
    pub derived_only: bool,
    pub max_cap: DimensionConfidence,
    pub summary: String,
    #[serde(default)]
    pub contradictions: Vec<String>,
    #[serde(default)]
    pub duplicate_aliases: Vec<String>,
    #[serde(default)]
    pub provenance_complete: bool,
    #[serde(default)]
    pub benchmark_or_test_ref: Option<String>,
}

impl EvidenceRecord {
    /// Builds a [`CanonicalEvidenceKey`] representing this record's equivalence identity.
    pub fn canonical_key(&self) -> CanonicalEvidenceKey {
        CanonicalEvidenceKey {
            evidence_type: self.evidence_type.trim().to_string(),
            producer_id: self.producer_id.trim().to_string(),
            canonical_artifact_digest: self.canonical_artifact_digest.trim().to_string(),
            canonical_target_key: self.canonical_target_key.trim().to_string(),
            normalized_payload_digest: self.normalized_payload_digest.trim().to_string(),
        }
    }

    /// True when minimum provenance metadata (`artifact_digest`, `target_key`, `payload_digest`,
    /// and valid non-missing `signal_roots`) is intact.
    pub fn has_valid_provenance(&self) -> bool {
        self.provenance_complete
            && !self.canonical_artifact_digest.trim().is_empty()
            && !self.canonical_target_key.trim().is_empty()
            && !self.normalized_payload_digest.trim().is_empty()
            && !self.origin_artifact_id.trim().is_empty()
            && !self.signal_roots.is_empty()
            && !self
                .signal_roots
                .iter()
                .any(|r| matches!(r, SignalRoot::MalformedOrMissing { .. }))
    }

    /// Extracts direct `DerivedFrom` parent record IDs referenced by this record.
    pub fn direct_parents(&self) -> Vec<&str> {
        self.relations
            .iter()
            .filter_map(|r| match r {
                EvidenceRelation::DerivedFrom { parent_evidence_id } => {
                    Some(parent_evidence_id.as_str())
                }
                _ => None,
            })
            .collect()
    }
}

/// Computes lowercase SHA-256 hex digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Normalizes text bytes by transcoding UTF-16 LE/BE (with BOM) into canonical UTF-8
/// before hashing so duplicate XDF encodings (e.g. `32920-41G00.xdf`) deduplicate cleanly.
pub fn normalized_text_sha256(raw: &[u8]) -> String {
    if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let s = String::from_utf16_lossy(&units);
        let norm = s.replace("\r\n", "\n");
        return sha256_hex(norm.as_bytes());
    }
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_be_bytes(c))
            .collect();
        let s = String::from_utf16_lossy(&units);
        let norm = s.replace("\r\n", "\n");
        return sha256_hex(norm.as_bytes());
    }
    let s = String::from_utf8_lossy(raw);
    let trimmed = s.strip_prefix('\u{FEFF}').unwrap_or(&s);
    let norm = trimmed.replace("\r\n", "\n");
    sha256_hex(norm.as_bytes())
}
