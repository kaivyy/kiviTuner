use kivi_core::types::{DType, Endian};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scaling {
    pub equation: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default = "default_decimals")]
    pub decimals: u8,
}

fn default_decimals() -> u8 {
    2
}

impl Default for Scaling {
    fn default() -> Self {
        Self {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 2,
        }
    }
}

impl Scaling {
    pub fn raw(dtype: DType) -> Self {
        let decimals = match dtype {
            DType::F32 => 2,
            _ => 0,
        };
        Self {
            equation: "X".to_string(),
            unit: String::new(),
            decimals,
        }
    }
}

/// Source mode of an XDF axis (`<embedinfo type="..." />`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisSource {
    #[default]
    External,
    InternalPure,
    LinkedFunction,
    LinkedTable,
}

/// Explicit provenance and availability classification of a calibration axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisProvenance {
    /// Axis breakpoints are stored in ROM bytes at `address`.
    RomBacked,
    /// Axis breakpoints are fixed/embedded literal values defined in metadata.
    Fixed,
    /// Axis is virtual / synthetic (e.g., index-space or ECU-computed without ROM breakpoints).
    Virtual,
    /// Axis breakpoints were inferred heuristically from raw ROM scanning.
    Inferred,
    /// Axis has no breakpoint definition or ROM data available.
    #[default]
    Missing,
    /// Axis definition or conversion formula could not be evaluated reliably.
    Unsupported,
}

/// Semantic kind of a workspace map/parameter entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapKind {
    #[default]
    Table,
    Constant,
    Flag,
    Function,
}

/// Per-cell / per-row / per-column scoped equation (`<MATH row="r" col="c">`, 0-based).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopedEquation {
    #[serde(default)]
    pub row: Option<usize>,
    #[serde(default)]
    pub col: Option<usize>,
    pub equation: String,
}

/// `<VAR>` binding attached to an XDF `<MATH>` expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathVarDef {
    pub id: String,
    /// `"this"`, `"address"`, or `"link"`.
    pub kind: String,
    #[serde(default)]
    pub address: Option<usize>,
    #[serde(default = "default_var_bits")]
    pub size_bits: u8,
    #[serde(default)]
    pub flags: u32,
    #[serde(default)]
    pub link_id: Option<String>,
}

fn default_var_bits() -> u8 {
    8
}

/// Axis breakpoint or display entry inside an XDF lookup table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueLookupEntry {
    pub input: String,
    pub output: String,
}

/// Global or inline `<XDFLOOKUPTABLE>` mapping numeric keys to text/display strings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueLookupTableDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub flags: u32,
    #[serde(default)]
    pub entries: Vec<ValueLookupEntry>,
}

/// Synchronized parameter group (`<SYNCGROUP><SYNCEDITEM ID="..." /></SYNCGROUP>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncGroupDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub flags: u32,
    #[serde(default)]
    pub member_ids: Vec<String>,
}

/// Modular XDF `<INCLUDE path="..." flags="0x..." />` directive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfIncludeDef {
    pub path: String,
    #[serde(default)]
    pub flags: u32,
}

/// Local override entry (`<INCLUDEOVERRIDE path="..." id="..." srcid="..." />`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfIncludeOverrideDef {
    pub path: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub source_id: String,
}

/// ID mapping entry inside a `<MERGE>` history block (`<MAP kind="..." from="..." to="..." />`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfMergeMapDef {
    #[serde(default)]
    pub kind: u32,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
}

/// Recorded `<MERGE file="..." guid="...">` ancestry block in `<XDFHEADER>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfMergeDef {
    pub file: String,
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub maps: Vec<XdfMergeMapDef>,
}

/// Extended XDF header metadata (`<XDFHEADER>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfHeaderMeta {
    #[serde(default)]
    pub file_version: Option<String>,
    #[serde(default)]
    pub def_guid: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub code_page: Option<u32>,
    #[serde(default)]
    pub base_offset: i64,
    #[serde(default)]
    pub base_subtract: bool,
    #[serde(default)]
    pub has_open_password: bool,
    #[serde(default)]
    pub has_modify_password: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_size: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_size_raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_start_address: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisDef {
    pub address: usize,
    pub length: usize,
    pub dtype: DType,
    pub endian: Endian,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f64>,
    #[serde(default)]
    pub source: AxisSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_obj_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub major_stride_bits: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub minor_stride_bits: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default)]
    pub output_type: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_val: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_val: Option<f64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub use_low_range: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub use_high_range: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub da_link_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub base_flags: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub vis_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coarse_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_type: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub math_vars: Vec<MathVarDef>,
    #[serde(default)]
    pub provenance: AxisProvenance,
    #[serde(default, skip_serializing_if = "is_false")]
    pub provenance_unverified: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_values: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversion_error: Option<String>,
    /// True only when `labels`/`values` were populated by hydrating ROM bytes from `address > 0`
    /// (as opposed to static `<LABEL>` / user-defined fixed breakpoints).
    #[serde(default, skip_serializing_if = "is_false")]
    pub labels_from_rom: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// Classification of a breakpoint vector's validity for binary-search interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisSequenceIssue {
    Empty,
    SinglePoint,
    NonFinite,
    Constant,
    Decreasing,
    Repeated,
    NonMonotonic,
}

impl std::fmt::Display for AxisSequenceIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self {
            Self::Empty => "axis has no breakpoints",
            Self::SinglePoint => "axis has only a single breakpoint",
            Self::NonFinite => "axis contains non-finite breakpoints",
            Self::Constant => "axis breakpoints are constant (zero span)",
            Self::Decreasing => "axis breakpoints are decreasing instead of strictly ascending",
            Self::Repeated => "axis breakpoints contain repeated adjacent values",
            Self::NonMonotonic => "axis breakpoints are non-monotonic",
        };
        f.write_str(msg)
    }
}

/// Validates that `values` has at least two finite, strictly ascending breakpoints.
pub fn validate_strict_ascending_slice(values: &[f64]) -> Result<(), AxisSequenceIssue> {
    if values.is_empty() {
        return Err(AxisSequenceIssue::Empty);
    }
    if values.len() == 1 {
        return Err(AxisSequenceIssue::SinglePoint);
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(AxisSequenceIssue::NonFinite);
    }
    if values.windows(2).all(|w| w[1] > w[0]) {
        return Ok(());
    }
    if values.windows(2).all(|w| w[1] == w[0]) {
        return Err(AxisSequenceIssue::Constant);
    }
    if values.windows(2).all(|w| w[1] <= w[0]) {
        return Err(AxisSequenceIssue::Decreasing);
    }
    if values.windows(2).all(|w| w[1] >= w[0]) {
        return Err(AxisSequenceIssue::Repeated);
    }
    Err(AxisSequenceIssue::NonMonotonic)
}

impl AxisDef {
    /// Resolves effective axis provenance without silently promoting `Missing`
    /// axes from nonzero addresses or ROM-derived labels.
    ///
    /// Offset `0` is never treated as a valid ROM-backed axis location, regardless of
    /// `source` or explicit `provenance = RomBacked`. Static `Fixed` labels survive
    /// only when `!labels_from_rom`.
    pub fn effective_provenance(&self) -> AxisProvenance {
        if self.provenance == AxisProvenance::RomBacked && self.address == 0 {
            return if !self.labels_from_rom
                && (!self.labels.is_empty() || !self.values.is_empty())
            {
                AxisProvenance::Fixed
            } else {
                AxisProvenance::Missing
            };
        }
        if self.provenance == AxisProvenance::Fixed && self.labels_from_rom {
            return AxisProvenance::Missing;
        }
        self.provenance
    }

    /// Returns true only when this axis points to a non-zero ROM address and is ROM-backed.
    pub fn is_rom_readable(&self) -> bool {
        self.length > 0
            && self.address > 0
            && self.effective_provenance() == AxisProvenance::RomBacked
    }

    /// Returns true only when this axis is verified ROM-backed at a non-zero address,
    /// writable, and free of hydration bounds/conversion errors.
    pub fn is_rom_editable(&self) -> bool {
        if self.length == 0
            || self.address == 0
            || self.read_only
            || self.provenance_unverified
            || self.conversion_error.is_some()
            || self.state_reason.as_ref().is_some_and(|r| !r.trim().is_empty())
        {
            return false;
        }
        self.effective_provenance() == AxisProvenance::RomBacked
    }

    /// Returns true only when `is_rom_editable()` holds and every breakpoint fits within `rom_len`.
    pub fn is_rom_editable_for_len(&self, rom_len: usize) -> bool {
        if !self.is_rom_editable() {
            return false;
        }
        (0..self.length).all(|idx| checked_axis_element_byte_offset(self, idx, rom_len).is_ok())
    }

    /// Validates whether `values` forms a finite, strictly increasing sequence for interpolation.
    pub fn validate_interpolation_values(&self) -> Result<&[f64], AxisSequenceIssue> {
        validate_strict_ascending_slice(&self.values)?;
        Ok(self.values.as_slice())
    }

    /// Returns finite strictly increasing breakpoints suitable for binary-search interpolation.
    pub fn strict_ascending_values(&self) -> Option<&[f64]> {
        self.validate_interpolation_values().ok()
    }
}

impl Default for AxisDef {
    fn default() -> Self {
        Self {
            address: 0,
            length: 0,
            dtype: DType::U8,
            endian: Endian::Big,
            scaling: Scaling::default(),
            values: Vec::new(),
            source: AxisSource::External,
            link_obj_id: None,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            labels: Vec::new(),
            output_type: 1,
            min_val: None,
            max_val: None,
            use_low_range: false,
            use_high_range: false,
            da_link_id: None,
            base_flags: 0,
            read_only: false,
            vis_level: 0,
            fine_step: None,
            coarse_step: None,
            data_type: None,
            unit_type: None,
            math_vars: Vec::new(),
            provenance: AxisProvenance::Missing,
            provenance_unverified: false,
            raw_values: Vec::new(),
            state_reason: None,
            conversion_error: None,
            labels_from_rom: false,
        }
    }
}

/// Difference between the active canonical workspace interpretation and an alternate source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapFieldDiff {
    pub field: String,
    pub active_value: String,
    pub other_value: String,
}

/// Traceable per-source provenance snapshot attached to a canonical workspace `MapDef`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapSourceRecord {
    pub source_id: String,
    pub source_name: String,
    pub source_format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
    #[serde(default)]
    pub imported_at_ms: u64,
    pub original_id: String,
    pub original_name: String,
    #[serde(default)]
    pub category: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub dtype: DType,
    pub endian: Endian,
    #[serde(default)]
    pub column_major: bool,
    #[serde(default)]
    pub major_stride_bits: i32,
    #[serde(default)]
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub equation: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_summary: Option<String>,
    #[serde(default)]
    pub is_active: bool,
}

/// Explicit non-silent conflict record linking an incompatible alternate interpretation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapConflictRecord {
    pub conflict_id: String,
    pub other_map_id: String,
    pub other_source_id: String,
    pub other_source_name: String,
    pub other_source_format: String,
    pub relationship_kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field_diffs: Vec<MapFieldDiff>,
    pub reason: String,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_source_id: Option<String>,
}

/// Compact verification audit entry preserved across invalidation events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapVerificationHistoryEntry {
    pub rom_revision: u64,
    pub maps_revision: u64,
    pub status: String,
    pub reason: String,
    pub verified_at_ms: u64,
}

/// Revision-aware verification metadata attached to a canonical workspace `MapDef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MapVerificationStamp {
    #[serde(default)]
    pub rom_revision: u64,
    #[serde(default)]
    pub maps_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_fingerprint: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale_reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invalidated_dimensions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default)]
    pub verified_at_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<MapVerificationHistoryEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub dtype: DType,
    pub endian: Endian,
    #[serde(default, skip_serializing_if = "is_false")]
    pub column_major: bool,
    /// Row-to-row or major step distance in bits. `0` means packed (`cols * dtype` bits).
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub major_stride_bits: i32,
    /// Column-to-column or minor gap distance in bits. `0` means packed.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<AxisDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis: Option<AxisDef>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_id: Option<String>,
    #[serde(default)]
    pub kind: MapKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_mask: Option<u32>,
    #[serde(default)]
    pub output_type: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_val: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_val: Option<f64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub use_low_range: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub use_high_range: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cell_equations: Vec<ScopedEquation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub math_vars: Vec<MathVarDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub da_link_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub base_flags: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub vis_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coarse_step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_type: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup_ref_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_lookup: Option<ValueLookupTableDef>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disable_arbitrary_input: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_records: Vec<MapSourceRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflict_records: Vec<MapConflictRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_stamp: Option<MapVerificationStamp>,
}

impl Default for MapDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            category: default_category(),
            address: 0,
            rows: 1,
            cols: 1,
            dtype: DType::U8,
            endian: Endian::Big,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            scaling: Scaling::default(),
            x_axis: None,
            y_axis: None,
            description: String::new(),
            unique_id: None,
            kind: MapKind::Table,
            bit_mask: None,
            output_type: 1,
            min_val: None,
            max_val: None,
            use_low_range: false,
            use_high_range: false,
            cell_equations: Vec::new(),
            math_vars: Vec::new(),
            da_link_id: None,
            origin: None,
            base_flags: 0,
            read_only: false,
            vis_level: 0,
            fine_step: None,
            coarse_step: None,
            data_type: None,
            unit_type: None,
            lookup_ref_id: None,
            inline_lookup: None,
            disable_arbitrary_input: false,
            canonical_key: None,
            source_records: Vec::new(),
            conflict_records: Vec::new(),
            verification_stamp: None,
        }
    }
}

fn default_category() -> String {
    "Other".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstantDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    pub address: usize,
    pub dtype: DType,
    pub endian: Endian,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default)]
    pub unique_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub base_flags: u32,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub vis_level: u8,
    #[serde(default)]
    pub fine_step: Option<f64>,
    #[serde(default)]
    pub coarse_step: Option<f64>,
    #[serde(default)]
    pub data_type: Option<u32>,
    #[serde(default)]
    pub unit_type: Option<u32>,
    #[serde(default)]
    pub da_link_id: Option<String>,
    #[serde(default)]
    pub lookup_ref_id: Option<String>,
    #[serde(default)]
    pub inline_lookup: Option<ValueLookupTableDef>,
    #[serde(default)]
    pub disable_arbitrary_input: bool,
    #[serde(default)]
    pub output_type: u8,
    #[serde(default)]
    pub min_val: Option<f64>,
    #[serde(default)]
    pub max_val: Option<f64>,
    #[serde(default)]
    pub use_low_range: bool,
    #[serde(default)]
    pub use_high_range: bool,
    #[serde(default)]
    pub math_vars: Vec<MathVarDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

impl Default for ConstantDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            category: default_category(),
            address: 0,
            dtype: DType::U8,
            endian: Endian::Big,
            scaling: Scaling::default(),
            unique_id: None,
            description: String::new(),
            base_flags: 0,
            read_only: false,
            vis_level: 0,
            fine_step: None,
            coarse_step: None,
            data_type: None,
            unit_type: None,
            da_link_id: None,
            lookup_ref_id: None,
            inline_lookup: None,
            disable_arbitrary_input: false,
            output_type: 1,
            min_val: None,
            max_val: None,
            use_low_range: false,
            use_high_range: false,
            math_vars: Vec::new(),
            origin: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlagDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    pub address: usize,
    pub dtype: DType,
    pub mask: u32,
    #[serde(default = "default_flag_endian")]
    pub endian: Endian,
    #[serde(default)]
    pub unique_id: Option<String>,
    #[serde(default)]
    pub base_flags: u32,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub vis_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

fn default_flag_endian() -> Endian {
    Endian::Little
}

impl Default for FlagDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            category: default_category(),
            address: 0,
            dtype: DType::U8,
            mask: 1,
            endian: Endian::Little,
            unique_id: None,
            base_flags: 0,
            read_only: false,
            vis_level: 0,
            origin: None,
        }
    }
}

/// 2D lookup/normalizer transfer curve (`<XDFFUNCTION>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionDef {
    pub id: String,
    pub unique_id: String,
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub x_axis: AxisDef,
    #[serde(default)]
    pub y_axis: AxisDef,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub base_flags: u32,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub vis_level: u8,
}

impl Default for FunctionDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            unique_id: String::new(),
            name: String::new(),
            category: default_category(),
            x_axis: AxisDef::default(),
            y_axis: AxisDef::default(),
            description: String::new(),
            base_flags: 0,
            read_only: false,
            vis_level: 0,
        }
    }
}

/// Patch write operation mode matching `<XDFPATCHENTRY op="..." />`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchEntryOp {
    /// Replaces destination bytes verbatim (`op="1"`, default).
    #[default]
    Overwrite,
    /// Bitwise OR onto existing ROM bytes (`op="2"` / `LOR`).
    Lor,
    /// Bitwise AND onto existing ROM bytes (`op="3"` / `LAND`).
    Land,
    /// Bitwise XOR onto existing ROM bytes (`op="4"` / `LXOR`).
    Lxor,
    /// Bitwise Clear (`dst &= !mask`) using `patch_data` bits (`op="5"` / `LCLR`).
    Lclr,
}

impl PatchEntryOp {
    pub fn from_xdf_attr(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "2" | "LOR" | "OR" => Self::Lor,
            "3" | "LAND" | "AND" => Self::Land,
            "4" | "LXOR" | "XOR" => Self::Lxor,
            "5" | "LCLR" | "CLR" | "CLEAR" => Self::Lclr,
            _ => Self::Overwrite,
        }
    }

    pub fn to_xdf_code(self) -> Option<u8> {
        match self {
            Self::Overwrite => None,
            Self::Lor => Some(2),
            Self::Land => Some(3),
            Self::Lxor => Some(4),
            Self::Lclr => Some(5),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchEntryDef {
    pub name: String,
    pub address: usize,
    pub patch_data: Vec<u8>,
    pub base_data: Vec<u8>,
    #[serde(default)]
    pub op: PatchEntryOp,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchDef {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub entries: Vec<PatchEntryDef>,
    #[serde(default)]
    pub flags: u32,
    #[serde(default)]
    pub base_flags: u32,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub vis_level: u8,
    #[serde(default)]
    pub is_default_signature: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfChecksumDef {
    pub id: String,
    pub name: String,
    pub start_address: usize,
    pub end_address: usize,
    pub store_address: usize,
    pub data_bits: u8,
    pub sum_bits: u8,
    pub little_endian: bool,
    pub calculation_method: String,
    #[serde(default)]
    pub plugin_module_id: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Definitions {
    #[serde(default)]
    pub maps: Vec<MapDef>,
    #[serde(default)]
    pub constants: Vec<ConstantDef>,
    #[serde(default)]
    pub flags: Vec<FlagDef>,
    #[serde(default)]
    pub patches: Vec<PatchDef>,
    #[serde(default)]
    pub checksums: Vec<XdfChecksumDef>,
    #[serde(default)]
    pub functions: Vec<FunctionDef>,
    #[serde(default)]
    pub header: XdfHeaderMeta,
    #[serde(default)]
    pub lookup_tables: Vec<ValueLookupTableDef>,
    #[serde(default)]
    pub sync_groups: Vec<SyncGroupDef>,
    #[serde(default)]
    pub includes: Vec<XdfIncludeDef>,
    #[serde(default)]
    pub include_overrides: Vec<XdfIncludeOverrideDef>,
    #[serde(default)]
    pub merges: Vec<XdfMergeDef>,
    #[serde(default)]
    pub categories: Vec<(usize, String)>,
}

fn compute_cell_bit_offset_i128(
    map_def: &MapDef,
    row: usize,
    col: usize,
    bytes_per_elem: usize,
) -> Option<i128> {
    let elem = (bytes_per_elem.max(1) as i128).checked_mul(8)?;
    let maj = map_def.major_stride_bits as i128;
    let min = map_def.minor_stride_bits as i128;
    let base_bits = (map_def.address as i128).checked_mul(8)?;

    if map_def.rows <= 1 || map_def.cols <= 1 {
        let len = map_def.rows.max(map_def.cols).max(1) as i128;
        let idx = if map_def.rows <= 1 { col } else { row } as i128;
        let step = if maj != 0 {
            maj
        } else if min != 0 {
            min
        } else {
            elem
        };
        let bit_off = if step < 0 {
            let eff_idx = (len - 1 - idx).max(0);
            eff_idx.checked_mul(step.abs())?
        } else {
            idx.checked_mul(step)?
        };
        return base_bits.checked_add(bit_off);
    }

    let col_major = map_def.column_major;
    let major_len = (if col_major { map_def.rows } else { map_def.cols }) as i128;
    let major_idx = (if col_major { row } else { col }) as i128;
    let minor_idx = (if col_major { col } else { row }) as i128;

    let (cell_step, line_pitch) = if (maj == 0 && min == 0) || (maj == elem && min == 0) {
        (elem, major_len.checked_mul(elem)?)
    } else if maj == 0 && min > 0 {
        if min == elem {
            (elem, major_len.checked_mul(elem)?)
        } else {
            (
                elem,
                (major_len - 1).checked_mul(elem)?.checked_add(min)?,
            )
        }
    } else if maj > 0 && min == 0 {
        if maj >= major_len.checked_mul(elem)? {
            (elem, maj)
        } else {
            (maj, major_len.checked_mul(maj)?)
        }
    } else if maj > 0 && min > 0 {
        if maj >= major_len.checked_mul(min)? {
            (min, maj)
        } else {
            let gap = if min > elem { min - elem } else { 0 };
            (
                maj,
                (major_len - 1)
                    .checked_mul(maj)?
                    .checked_add(elem)?
                    .checked_add(gap)?,
            )
        }
    } else {
        (
            if min == 0 { elem } else { min },
            if maj == 0 {
                major_len.checked_mul(elem)?
            } else {
                maj
            },
        )
    };

    base_bits
        .checked_add(minor_idx.checked_mul(line_pitch)?)?
        .checked_add(major_idx.checked_mul(cell_step)?)
}

/// Single-source-of-truth byte offset of cell `(row, col)` inside `map_def`.
/// Handles packed tables, XDF major/minor strides, negative 1D strides, and column-major layout.
pub fn cell_byte_offset(
    map_def: &MapDef,
    row: usize,
    col: usize,
    bytes_per_elem: usize,
) -> i64 {
    compute_cell_bit_offset_i128(map_def, row, col, bytes_per_elem)
        .map(|bits| bits.div_euclid(8).clamp(i64::MIN as i128, i64::MAX as i128) as i64)
        .unwrap_or(-1)
}

/// Checked cell byte offset within `0..rom_len`, rejecting out-of-bounds indices, negative
/// bit offsets, overflow, or truncated trailing bytes instead of clamping to `0`.
pub fn checked_cell_byte_offset(
    map_def: &MapDef,
    row: usize,
    col: usize,
    rom_len: usize,
) -> Result<usize, String> {
    if row >= map_def.rows || col >= map_def.cols {
        return Err(format!(
            "Cell ({row},{col}) is outside map bounds ({}x{})",
            map_def.rows, map_def.cols
        ));
    }
    let elem_bytes = map_def.dtype.byte_size().max(1);
    let bit_off = compute_cell_bit_offset_i128(map_def, row, col, elem_bytes)
        .ok_or_else(|| format!("Map cell ({row},{col}) overflows offset arithmetic"))?;
    if bit_off < 0 {
        return Err(format!(
            "Map cell ({row},{col}) resolves to negative offset; check the declared stride"
        ));
    }
    let byte_off = usize::try_from(bit_off.div_euclid(8))
        .map_err(|_| format!("Map cell ({row},{col}) offset exceeds usize range"))?;
    let end = byte_off
        .checked_add(elem_bytes)
        .ok_or_else(|| format!("Map cell ({row},{col}) offset overflows ROM bounds"))?;
    if end > rom_len {
        return Err(format!(
            "Cell ({row},{col}) at 0x{byte_off:X} exceeds ROM length 0x{rom_len:X}"
        ));
    }
    Ok(byte_off)
}

fn compute_axis_bit_offset_i128(axis: &AxisDef, idx: usize) -> Option<i128> {
    let elem = (axis.dtype.byte_size().max(1) as i128).checked_mul(8)?;
    let maj = axis.major_stride_bits as i128;
    let min = axis.minor_stride_bits as i128;
    let step = if maj != 0 {
        maj
    } else if min != 0 {
        min
    } else {
        elem
    };
    let bit_off = if step < 0 {
        let len = i128::try_from(axis.length).ok()?;
        let eff_idx = len.checked_sub(1)?.checked_sub(i128::try_from(idx).ok()?)?;
        eff_idx.checked_mul(step.abs())?
    } else {
        i128::try_from(idx).ok()?.checked_mul(step)?
    };
    let base_bits = (axis.address as i128).checked_mul(8)?;
    base_bits.checked_add(bit_off)
}

/// Byte offset of element `idx` inside a 1D ROM-embedded `AxisDef` (supports negative strides).
pub fn axis_element_byte_offset(axis: &AxisDef, idx: usize) -> usize {
    compute_axis_bit_offset_i128(axis, idx)
        .map(|bits| bits.div_euclid(8).max(0).min(usize::MAX as i128) as usize)
        .unwrap_or(usize::MAX)
}

/// Checked byte offset of axis breakpoint `idx` within `0..rom_len`, rejecting invalid indices,
/// negative bit offsets, overflow, or truncated elements rather than clamping to `0`.
pub fn checked_axis_element_byte_offset(
    axis: &AxisDef,
    idx: usize,
    rom_len: usize,
) -> Result<usize, String> {
    if axis.length == 0 || idx >= axis.length {
        return Err(format!(
            "axis breakpoint[{idx}] is outside axis length {}",
            axis.length
        ));
    }
    let elem_bytes = axis.dtype.byte_size().max(1);
    let bit_off = compute_axis_bit_offset_i128(axis, idx)
        .ok_or_else(|| format!("axis breakpoint[{idx}] overflows offset arithmetic"))?;
    if bit_off < 0 {
        return Err(format!(
            "axis breakpoint[{idx}] resolves to negative byte offset; check axis stride"
        ));
    }
    let byte_off = usize::try_from(bit_off.div_euclid(8))
        .map_err(|_| format!("axis breakpoint[{idx}] exceeds usize range"))?;
    let end = byte_off
        .checked_add(elem_bytes)
        .ok_or_else(|| format!("axis breakpoint[{idx}] exceeds ROM bounds ({rom_len} B)"))?;
    if end > rom_len {
        return Err(format!(
            "axis breakpoint[{idx}] at 0x{byte_off:X} exceeds ROM bounds ({rom_len} B)"
        ));
    }
    Ok(byte_off)
}
