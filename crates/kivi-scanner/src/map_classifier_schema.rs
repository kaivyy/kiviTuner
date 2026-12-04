//! Core semantic map classifier AST, rulepack schema, and wire outcome DTOs.

use serde::{Deserialize, Serialize};

use crate::mcu_arch::McuArch as HardwareMcuArch;

/// Supported serialized schema version for [`crate::map_classifier::MapClassifierDb`].
pub const SUPPORTED_RULEPACK_SCHEMA_VERSION: u32 = 1;

/// Projected Phase 1D.1 ECU identity confidence/verification state visible to the rule classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassifierIdentityState {
    Confirmed,
    FamilyMatchUnverified,
    Conflict,
    #[default]
    Unknown,
}

/// Minimum ECU identity guarantee required by a rule or rule group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityRequirement {
    #[default]
    StructuralOnly,
    FamilyLevel,
    ExactIdentity,
}

/// Ordered rule specificity precedence tiers (highest tier wins unless contradicted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SpecificityTier {
    #[default]
    GenericFallback = 0,
    RomStructural = 1,
    McuArchitecture = 2,
    EcuFamily = 3,
    ExactVariant = 4,
    ExactEcuIdentity = 5,
}

impl SpecificityTier {
    /// Returns the canonical snake_case wire/diagnostic identifier matching serialized JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GenericFallback => "generic_fallback",
            Self::RomStructural => "rom_structural",
            Self::McuArchitecture => "mcu_architecture",
            Self::EcuFamily => "ecu_family",
            Self::ExactVariant => "exact_variant",
            Self::ExactEcuIdentity => "exact_ecu_identity",
        }
    }
}

/// Explicit outcome classification status distinguishing valid matches from conflicts/ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassificationStatus {
    #[default]
    Matched,
    Conflict,
    Ambiguous,
}

/// Extracted ASCII token annotated with its byte start offset inside a ROM buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomAsciiToken {
    pub offset: usize,
    pub raw: String,
    pub upper: String,
}

/// Extracted contiguous printable ASCII run (`0x20..=0x7E`) annotated with byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomPrintableRun {
    pub offset: usize,
    pub raw: String,
    pub upper: String,
}

/// Structured strict ROM signature specification supporting all six matching semantics.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct SignatureSpec {
    pub mode: SignatureMatchMode,
    pub pattern: String,
    #[serde(default)]
    pub primary_mode: Option<SignatureMatchMode>,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub normalize_whitespace: bool,
    #[serde(default)]
    pub min_len: Option<usize>,
    #[serde(default)]
    pub max_len: Option<usize>,
    #[serde(default)]
    pub min_occurrences: Option<usize>,
    #[serde(default)]
    pub addr_min: Option<usize>,
    #[serde(default)]
    pub addr_max: Option<usize>,
    #[serde(default)]
    pub min_literal_bytes: Option<usize>,
    #[serde(default)]
    pub context_patterns: Vec<SignatureSpec>,
    #[serde(default)]
    pub context_window_bytes: Option<usize>,
}

/// Detailed classification outcome returned by [`crate::map_classifier::PreparedMapClassifier::classify_detailed`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "data", rename_all = "snake_case")]
pub enum ClassificationDecision {
    Matched(MapClassification),
    Conflict(MapClassification),
    Ambiguous(MapClassification),
    Unmatched { blocked_reasons: Vec<String> },
}

/// Axis ordering expectation for directional axis constraints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisDirectionKind {
    Ascending,
    Descending,
}

/// Signature matching mode distinguishing exact, anchored, wildcard, binary, and contextual rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureMatchMode {
    #[default]
    ExactToken,
    AnchoredPrefix,
    AnchoredSuffix,
    ExplicitWildcard,
    BinaryPattern,
    Contextual,
}

/// Non-circular verification state of raw MCU architecture detection relative to ECU family identity
/// and independent multi-word ISA analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McuArchVerificationState {
    #[serde(alias = "verified_by_family")]
    IndependentlyCorroborated,
    DerivedFromSameSignal,
    UnverifiedRaw,
    ContradictsFamily,
    #[default]
    Unknown,
}

/// True only when a classification represents an accepted, non-conflicting, non-ambiguous rule match.
pub fn is_accepted_classification(cls: &MapClassification) -> bool {
    cls.status == ClassificationStatus::Matched && cls.is_proposal
}

/// Severity of a rulepack validation diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleValidationSeverity {
    Error,
}

/// One structured validation failure detected by [`validate_classifier_db`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleValidationIssue {
    pub severity: RuleValidationSeverity,
    pub group_name: String,
    pub rule_id: Option<String>,
    pub message: String,
}

/// Deterministic rulepack validation report identifying duplicate, malformed, or contradictory rules.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RulepackValidationReport {
    pub is_valid: bool,
    pub duplicate_rule_ids: Vec<String>,
    pub rejected_rule_ids: Vec<String>,
    pub issues: Vec<RuleValidationIssue>,
}

/// 3x3 spatial region of a matrix where an extremum value occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ExtremaRegion {
    TopLeft = 0,
    TopEdge = 1,
    TopRight = 2,
    LeftEdge = 3,
    #[default]
    Inner = 4,
    RightEdge = 5,
    BottomLeft = 6,
    BottomEdge = 7,
    BottomRight = 8,
}

impl ExtremaRegion {
    pub fn index(self) -> usize {
        self as usize
    }
}

fn axis_bucket(idx: usize, len: usize) -> usize {
    if len <= 1 {
        1
    } else if idx == 0 {
        0
    } else if idx + 1 == len {
        2
    } else {
        1
    }
}

fn region_from_buckets(row_b: usize, col_b: usize) -> ExtremaRegion {
    match row_b * 3 + col_b {
        0 => ExtremaRegion::TopLeft,
        1 => ExtremaRegion::TopEdge,
        2 => ExtremaRegion::TopRight,
        3 => ExtremaRegion::LeftEdge,
        4 => ExtremaRegion::Inner,
        5 => ExtremaRegion::RightEdge,
        6 => ExtremaRegion::BottomLeft,
        7 => ExtremaRegion::BottomEdge,
        _ => ExtremaRegion::BottomRight,
    }
}

/// Identifies the 3x3 spatial regions of `(min, max)` values inside `matrix`.
pub fn classify_extrema_regions(matrix: &[Vec<f64>]) -> (ExtremaRegion, ExtremaRegion) {
    let rows = matrix.len();
    let cols = matrix.first().map_or(0, Vec::len);
    if rows == 0 || cols == 0 {
        return (ExtremaRegion::Inner, ExtremaRegion::Inner);
    }

    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    let mut min_pos = (0usize, 0usize);
    let mut max_pos = (0usize, 0usize);

    for (r, row) in matrix.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            if !val.is_finite() {
                continue;
            }
            if val < min_v {
                min_v = val;
                min_pos = (r, c);
            }
            if val > max_v {
                max_v = val;
                max_pos = (r, c);
            }
        }
    }

    let min_region = region_from_buckets(
        axis_bucket(min_pos.0, rows),
        axis_bucket(min_pos.1, row_len_at(matrix, min_pos.0)),
    );
    let max_region = region_from_buckets(
        axis_bucket(max_pos.0, rows),
        axis_bucket(max_pos.1, row_len_at(matrix, max_pos.0)),
    );
    (min_region, max_region)
}

#[inline]
fn row_len_at(matrix: &[Vec<f64>], r: usize) -> usize {
    matrix.get(r).map_or(0, Vec::len)
}

/// Target axis selector for [`MapCondition::AxisBounds`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisSelector {
    X,
    Y,
}

/// Atomic classification predicate evaluated against a [`BlindTable`] and optional ROM bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum MapCondition {
    Dimensions {
        min_rows: Option<usize>,
        max_rows: Option<usize>,
        min_cols: Option<usize>,
        max_cols: Option<usize>,
    },
    CellBits(Vec<u16>),
    RawRange {
        min_lo: Option<f64>,
        min_hi: Option<f64>,
        max_lo: Option<f64>,
        max_hi: Option<f64>,
    },
    AxisBounds {
        axis: AxisSelector,
        first_min: Option<f64>,
        first_max: Option<f64>,
        last_min: Option<f64>,
        last_max: Option<f64>,
    },
    MaxPositionMask([bool; 9]),
    MinPositionMask([bool; 9]),
    RomPatternPresent(String),
    RomAsciiContains(String),
    Signature(SignatureSpec),
    EcuFamily(Vec<String>),
    EcuVariant(Vec<String>),
    McuArch(Vec<HardwareMcuArch>),
    RomSize {
        min_bytes: Option<usize>,
        max_bytes: Option<usize>,
        #[serde(default)]
        exact_bytes: Vec<usize>,
    },
    AddressRange {
        min_addr: Option<usize>,
        max_addr: Option<usize>,
    },
    Endianness {
        little_endian: bool,
    },
    Signedness {
        is_signed: bool,
    },
    FloatData {
        is_float: bool,
    },
    AxisDirection {
        axis: AxisSelector,
        direction: AxisDirectionKind,
    },
    IsCurve(bool),
    Not(Box<MapCondition>),
}

/// OR-disjunction of conditions; all conditions inside [`any_of`] are ORed together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionGroup {
    pub any_of: Vec<MapCondition>,
}

/// Semantic role & physical display proposal attached when a [`MapRule`] matches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClassificationProposal {
    pub role_name: String,
    pub category: String,
    pub unit: String,
    pub factor: f64,
    pub offset: f64,
    pub decimals: u8,
    pub priority: u32,
}

/// One classification rule: matches when every [`ConditionGroup`] in [`condition_groups`] holds
/// and at least one [`any_of_paths`] path holds (when provided) while [`exclusions`] do not match.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MapRule {
    pub id: String,
    pub description: String,
    pub condition_groups: Vec<ConditionGroup>,
    pub proposal: ClassificationProposal,
    #[serde(default)]
    pub identity_requirement: Option<IdentityRequirement>,
    #[serde(default)]
    pub specificity_tier: Option<SpecificityTier>,
    #[serde(default)]
    pub exclusions: Vec<ConditionGroup>,
    #[serde(default)]
    pub supporting_conditions: Vec<ConditionGroup>,
    #[serde(default)]
    pub any_of_paths: Vec<Vec<ConditionGroup>>,
    #[serde(default)]
    pub mutually_exclusive_with: Vec<String>,
}

/// Named collection of rules guarded by group-level [`preconditions`] and [`exclusions`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RuleGroup {
    pub name: String,
    pub preconditions: Vec<ConditionGroup>,
    pub rules: Vec<MapRule>,
    #[serde(default)]
    pub identity_requirement: IdentityRequirement,
    #[serde(default)]
    pub specificity_tier: Option<SpecificityTier>,
    #[serde(default)]
    pub exclusions: Vec<ConditionGroup>,
}

/// Serializable rule database for semantic blind-map hints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapClassifierDb {
    pub schema_version: u32,
    pub groups: Vec<RuleGroup>,
}

impl Default for MapClassifierDb {
    fn default() -> Self {
        Self {
            schema_version: SUPPORTED_RULEPACK_SCHEMA_VERSION,
            groups: Vec::new(),
        }
    }
}

/// Classification outcome emitted by [`classify_blind_table`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MapClassification {
    pub rule_id: String,
    pub group_name: String,
    pub role_name: String,
    pub category: String,
    pub unit: String,
    pub equation: String,
    pub factor: f64,
    pub offset: f64,
    pub decimals: u8,
    pub min_region: ExtremaRegion,
    pub max_region: ExtremaRegion,
    pub is_proposal: bool,
    pub rationale: String,
    #[serde(default)]
    pub status: ClassificationStatus,
    #[serde(default)]
    pub specificity_tier: SpecificityTier,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub competing_rule_ids: Vec<String>,
}

impl MapClassifierDb {
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json_str(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}
