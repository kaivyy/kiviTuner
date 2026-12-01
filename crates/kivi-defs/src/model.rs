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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisDef {
    pub address: usize,
    pub length: usize,
    pub dtype: DType,
    pub endian: Endian,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default)]
    pub values: Vec<f64>,
    #[serde(default)]
    pub source: AxisSource,
    #[serde(default)]
    pub link_obj_id: Option<String>,
    #[serde(default)]
    pub major_stride_bits: i32,
    #[serde(default)]
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub labels: Vec<String>,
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
    pub da_link_id: Option<String>,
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
    pub math_vars: Vec<MathVarDef>,
    #[serde(default)]
    pub provenance: AxisProvenance,
    #[serde(default)]
    pub raw_values: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversion_error: Option<String>,
}

impl AxisDef {
    /// Resolves effective axis provenance, deriving a conservative fallback for legacy
    /// `AxisDef` values created via `..Default::default()` where `provenance` wasn't set.
    pub fn effective_provenance(&self) -> AxisProvenance {
        if self.provenance != AxisProvenance::Missing {
            return self.provenance;
        }
        if self.address > 0 {
            AxisProvenance::RomBacked
        } else if !self.labels.is_empty() || !self.values.is_empty() {
            AxisProvenance::Fixed
        } else if matches!(
            self.source,
            AxisSource::InternalPure | AxisSource::LinkedFunction | AxisSource::LinkedTable
        ) {
            AxisProvenance::RomBacked
        } else {
            AxisProvenance::Missing
        }
    }

    /// Returns finite strictly increasing breakpoints suitable for binary-search interpolation.
    pub fn strict_ascending_values(&self) -> Option<&[f64]> {
        let valid = self.values.len() >= 2
            && self.values.iter().all(|v| v.is_finite())
            && self.values.windows(2).all(|w| w[1] > w[0]);
        valid.then_some(self.values.as_slice())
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
            raw_values: Vec::new(),
            state_reason: None,
            conversion_error: None,
        }
    }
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
    #[serde(default)]
    pub column_major: bool,
    /// Row-to-row or major step distance in bits. `0` means packed (`cols * dtype` bits).
    #[serde(default)]
    pub major_stride_bits: i32,
    /// Column-to-column or minor gap distance in bits. `0` means packed.
    #[serde(default)]
    pub minor_stride_bits: i32,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default)]
    pub x_axis: Option<AxisDef>,
    #[serde(default)]
    pub y_axis: Option<AxisDef>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub unique_id: Option<String>,
    #[serde(default)]
    pub kind: MapKind,
    #[serde(default)]
    pub bit_mask: Option<u32>,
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
    pub cell_equations: Vec<ScopedEquation>,
    #[serde(default)]
    pub math_vars: Vec<MathVarDef>,
    #[serde(default)]
    pub da_link_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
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
    pub lookup_ref_id: Option<String>,
    #[serde(default)]
    pub inline_lookup: Option<ValueLookupTableDef>,
    #[serde(default)]
    pub disable_arbitrary_input: bool,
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

/// Single-source-of-truth byte offset of cell `(row, col)` inside `map_def`.
/// Handles packed tables, XDF major/minor strides, negative 1D strides, and column-major layout.
pub fn cell_byte_offset(
    map_def: &MapDef,
    row: usize,
    col: usize,
    bytes_per_elem: usize,
) -> i64 {
    let elem = (bytes_per_elem.max(1) as i64).saturating_mul(8);
    let maj = map_def.major_stride_bits as i64;
    let min = map_def.minor_stride_bits as i64;

    if map_def.rows <= 1 || map_def.cols <= 1 {
        let len = map_def.rows.max(map_def.cols).max(1) as i64;
        let idx = if map_def.rows <= 1 { col } else { row } as i64;
        let step = if maj != 0 {
            maj
        } else if min != 0 {
            min
        } else {
            elem
        };
        let bit_off = if step < 0 {
            let eff_idx = (len - 1 - idx).max(0);
            eff_idx.saturating_mul(step.abs())
        } else {
            idx.saturating_mul(step)
        };
        return (map_def.address as i64)
            .saturating_mul(8)
            .saturating_add(bit_off)
            .div_euclid(8);
    }

    let col_major = map_def.column_major;
    let major_len = (if col_major { map_def.rows } else { map_def.cols }) as i64;
    let major_idx = (if col_major { row } else { col }) as i64;
    let minor_idx = (if col_major { col } else { row }) as i64;

    let (cell_step, line_pitch) = if (maj == 0 && min == 0) || (maj == elem && min == 0) {
        (elem, major_len.saturating_mul(elem))
    } else if maj == 0 && min > 0 {
        if min == elem {
            (elem, major_len.saturating_mul(elem))
        } else {
            (elem, (major_len - 1).saturating_mul(elem).saturating_add(min))
        }
    } else if maj > 0 && min == 0 {
        if maj >= major_len.saturating_mul(elem) {
            (elem, maj)
        } else {
            (maj, major_len.saturating_mul(maj))
        }
    } else if maj > 0 && min > 0 {
        if maj >= major_len.saturating_mul(min) {
            (min, maj)
        } else {
            let gap = if min > elem { min - elem } else { 0 };
            (
                maj,
                (major_len - 1)
                    .saturating_mul(maj)
                    .saturating_add(elem)
                    .saturating_add(gap),
            )
        }
    } else {
        (
            if min == 0 { elem } else { min },
            if maj == 0 {
                major_len.saturating_mul(elem)
            } else {
                maj
            },
        )
    };

    (map_def.address as i64)
        .saturating_mul(8)
        .saturating_add(minor_idx.saturating_mul(line_pitch))
        .saturating_add(major_idx.saturating_mul(cell_step))
        .div_euclid(8)
}

/// Byte offset of element `idx` inside a 1D ROM-embedded `AxisDef` (supports negative strides).
pub fn axis_element_byte_offset(axis: &AxisDef, idx: usize) -> usize {
    let elem = (axis.dtype.byte_size().max(1) as i64).saturating_mul(8);
    let maj = axis.major_stride_bits as i64;
    let min = axis.minor_stride_bits as i64;
    let step = if maj != 0 {
        maj
    } else if min != 0 {
        min
    } else {
        elem
    };
    let bit_off = if step < 0 {
        let eff_idx = axis.length.saturating_sub(1).saturating_sub(idx) as i64;
        eff_idx.saturating_mul(step.abs())
    } else {
        (idx as i64).saturating_mul(step)
    };
    (axis.address as i64)
        .saturating_mul(8)
        .saturating_add(bit_off)
        .div_euclid(8)
        .max(0) as usize
}
