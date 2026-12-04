//! Core Phase 1D.3 provenance taxonomy enums, artifact descriptors, and 12D profile types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Authoritative schema version for Phase 1D.3 confidence & provenance DTOs.
pub const PROVENANCE_CONTRACT_VERSION: u32 = 1;

/// Physical or logical category of an [`OriginArtifact`].
///
/// Format/extension NEVER grants `TierA` authority on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    RomBinary,
    DefinitionXdf,
    DefinitionA2l,
    DefinitionDamos,
    DefinitionKp,
    DefinitionXml,
    Rulepack,
    ExternalRef,
    HardwareInspection,
    TelemetryLog,
}

/// Authority tier reflecting origin pedigree rather than file extension or hash reproducibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceAuthorityTier {
    /// Verified OEM factory release/service docs or physical silicon PCB markings.
    TierA,
    /// Corpus factory-format A2L/DAMOS, reproducible ISA/XREF walkers, Default Def Signatures, controlled telemetry.
    TierB,
    /// Community XDFs/DBs, filenames, coarse raw detector heuristics, unverified corpora.
    TierC,
}

/// Reproducibility classification orthogonal to [`SourceAuthorityTier`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechnicalReproducibility {
    DeterministicCryptographic,
    DeterministicStructural,
    ManualObservation,
    HeuristicAutomated,
    UnreproducibleOrMissing,
}

/// Origin mode describing how an evidence claim entered the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceOrigin {
    ManualReviewed,
    AutoInferred,
}

/// Six explicit categorical confidence states (distinct from raw heuristic probabilities).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DimensionConfidence {
    #[default]
    Unknown,
    Unverified,
    WeakEvidence,
    Probable,
    Verified,
    Contradicted,
}

impl DimensionConfidence {
    /// Rank used strictly to cap positive evidence ceilings (never for `Contradicted` suppression).
    pub fn positive_rank(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Unverified => 1,
            Self::WeakEvidence => 2,
            Self::Probable => 3,
            Self::Verified => 4,
            Self::Contradicted => 0,
        }
    }

    /// Returns the minimum positive confidence between `self` and `ceiling`.
    pub fn cap_positive(self, ceiling: Self) -> Self {
        if self == Self::Contradicted {
            return Self::Contradicted;
        }
        if self.positive_rank() <= ceiling.positive_rank() {
            self
        } else {
            ceiling
        }
    }
}

/// Twelve independent confidence dimensions enforced by Phase 1D.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceDimension {
    EcuIdentity,
    EcuVariant,
    McuArchitecture,
    DefinitionCompatibility,
    RomAddress,
    DataDimensions,
    DataLayout,
    AxisIdentification,
    DataType,
    SignednessEndianness,
    ConversionScaling,
    SemanticClassification,
}

impl ConfidenceDimension {
    /// Complete canonical ordering of all twelve independent confidence dimensions.
    pub const ALL: [Self; 12] = [
        Self::EcuIdentity,
        Self::EcuVariant,
        Self::McuArchitecture,
        Self::DefinitionCompatibility,
        Self::RomAddress,
        Self::DataDimensions,
        Self::DataLayout,
        Self::AxisIdentification,
        Self::DataType,
        Self::SignednessEndianness,
        Self::ConversionScaling,
        Self::SemanticClassification,
    ];

    /// Stable wire identifier matching snake_case serialization.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EcuIdentity => "ecu_identity",
            Self::EcuVariant => "ecu_variant",
            Self::McuArchitecture => "mcu_architecture",
            Self::DefinitionCompatibility => "definition_compatibility",
            Self::RomAddress => "rom_address",
            Self::DataDimensions => "data_dimensions",
            Self::DataLayout => "data_layout",
            Self::AxisIdentification => "axis_identification",
            Self::DataType => "data_type",
            Self::SignednessEndianness => "signedness_endianness",
            Self::ConversionScaling => "conversion_scaling",
            Self::SemanticClassification => "semantic_classification",
        }
    }
}

/// Polarity of an evidence claim toward its target & dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidencePolarity {
    Supports,
    Contradicts,
    Neutral,
}

/// Technical inspection status of an evidence observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Unverified,
    CheckedValid,
    CheckedFailed,
    NotEvaluated,
}

/// Physical or digital source artifact metadata.
///
/// Timestamps are strictly informational and never grant cryptographic proof unless
/// backed by an externally verified signed manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginArtifact {
    pub artifact_id: String,
    pub artifact_kind: ArtifactKind,
    pub source_ref: String,
    #[serde(default)]
    pub source_dataset_id: Option<String>,
    #[serde(default)]
    pub source_sha256: Option<String>,
    /// Canonical UTF-8 normalized digest (e.g., defeats UTF-16LE vs UTF-8 duplicates).
    #[serde(default)]
    pub normalized_content_sha256: Option<String>,
    pub content_hash_available: bool,
    #[serde(default)]
    pub observed_timestamp: Option<String>,
    /// Informational guard: false unless an actual signed manifest verifies timestamp.
    pub timestamp_is_cryptographic_proof: bool,
}

impl OriginArtifact {
    /// Returns the preferred normalized digest, raw SHA-256, or fallback identifier.
    pub fn canonical_digest(&self) -> Option<&str> {
        self.normalized_content_sha256
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.source_sha256
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
            })
    }
}

/// Atomic underlying information origin extracted by an analyzer or human reviewer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SignalRoot {
    RomByteSpan {
        artifact_id: String,
        start: usize,
        end: usize,
        tag: String,
    },
    RomAsciiToken {
        artifact_id: String,
        token: String,
        offset: usize,
    },
    IsaMultiWordPairScan {
        artifact_id: String,
        arch_family: String,
    },
    IsaOpcodeVectorScan {
        artifact_id: String,
        arch_family: String,
    },
    DefinitionHeaderMeta {
        artifact_id: String,
        field: String,
    },
    DefinitionMapSpec {
        artifact_id: String,
        canonical_decl_key: String,
    },
    XdfDefaultSignaturePatch {
        artifact_id: String,
        patch_id: String,
    },
    MemoryRegionPartition {
        artifact_id: String,
        region_kind: String,
    },
    RomXrefPointerArray {
        artifact_id: String,
        xref_class: String,
        target_address: usize,
    },
    PhysicalChipMarking {
        marking_id: String,
    },
    RecordedTelemetryChannel {
        log_id: String,
        signal: String,
    },
    ExternalReferenceDoc {
        ref_id: String,
    },
    /// Explicit non-independent marker used when metadata/provenance is missing or malformed.
    MalformedOrMissing {
        reason: String,
    },
}

/// Explicit relationship edges between evidence records.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvidenceRelation {
    DerivedFrom {
        parent_evidence_id: String,
    },
    SharedOrigin {
        peer_evidence_id: String,
        shared_root: SignalRoot,
    },
    PotentialSharedUpstream {
        peer_evidence_id: String,
        assumption: String,
    },
    DuplicateContentOf {
        canonical_evidence_id: String,
    },
    Contradicts {
        peer_evidence_id: String,
        reason: String,
    },
}

/// Logged event emitted whenever an edge insertion would create a direct or indirect cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CycleRejectionEvent {
    pub attempted_child: String,
    pub attempted_parent: String,
    pub cycle_path: Vec<String>,
    pub dimension: ConfidenceDimension,
    pub reason: String,
}

/// Detailed result of checking whether two evidence records independently corroborate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorroborationDecision {
    pub is_independent: bool,
    pub denial_reasons: Vec<String>,
}

/// Deterministic outcome returned when inserting a record into [`EvidenceStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertRecordOutcome {
    Inserted {
        canonical_id: String,
    },
    DeduplicatedInto {
        canonical_id: String,
        alias_id: String,
    },
    PreservedNonEquivalent {
        record_id: String,
        reason: String,
    },
}

/// Connected-component independent source count & prior breakdown for one dimension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndependentSourceReport {
    pub dimension: ConfidenceDimension,
    pub direct_independent_source_count: usize,
    pub corroborating_disjoint_priors: usize,
    pub total_supporting_records: usize,
    pub direct_supporting_ids: Vec<String>,
    pub cluster_representatives: Vec<String>,
    pub derived_prior_ids: Vec<String>,
    pub excluded_incomplete_provenance_ids: Vec<String>,
    pub contradicting_ids: Vec<String>,
}

/// Per-dimension summary stored in a [`ConfidenceProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DimensionStateEntry {
    pub confidence: DimensionConfidence,
    pub supporting_evidence_ids: Vec<String>,
    pub contradicting_evidence_ids: Vec<String>,
    /// Independent supporting source clusters for THIS dimension ONLY (not a probability).
    pub direct_independent_source_count: usize,
    pub corroborating_disjoint_priors: usize,
    #[serde(default)]
    pub notes: Vec<String>,
}

impl Default for DimensionStateEntry {
    fn default() -> Self {
        Self {
            confidence: DimensionConfidence::Unknown,
            supporting_evidence_ids: Vec::new(),
            contradicting_evidence_ids: Vec::new(),
            direct_independent_source_count: 0,
            corroborating_disjoint_priors: 0,
            notes: Vec::new(),
        }
    }
}

/// Twelve-dimension independent confidence profile for a ROM, definition, or map entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfidenceProfile {
    pub contract_version: u32,
    pub target_key: String,
    pub dimensions: BTreeMap<ConfidenceDimension, DimensionStateEntry>,
}

impl ConfidenceProfile {
    /// Initializes all 12 dimensions to `DimensionConfidence::Unknown`.
    pub fn unknown(target_key: impl Into<String>) -> Self {
        let mut dimensions = BTreeMap::new();
        for dim in ConfidenceDimension::ALL {
            dimensions.insert(dim, DimensionStateEntry::default());
        }
        Self {
            contract_version: PROVENANCE_CONTRACT_VERSION,
            target_key: target_key.into(),
            dimensions,
        }
    }

    /// Returns the categorical confidence state for `dim`.
    pub fn state_of(&self, dim: ConfidenceDimension) -> DimensionConfidence {
        self.dimensions
            .get(&dim)
            .map_or(DimensionConfidence::Unknown, |d| d.confidence)
    }

    /// Returns true if any of the 12 dimensions currently holds an active contradiction.
    pub fn has_any_contradiction(&self) -> bool {
        self.dimensions
            .values()
            .any(|d| d.confidence == DimensionConfidence::Contradicted)
    }
}
