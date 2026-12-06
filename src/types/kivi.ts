/**
 * Data contracts and TypeScript interfaces matching kivi-core, kivi-defs, and kivi-project.
 */

export type Endian = 'big' | 'little';

export type DType = 'u8' | 'i8' | 'u16' | 'i16' | 'u32' | 'i32' | 'f32';

export interface BinaryHashes {
  md5: string;
  sha1: string;
  sha256: string;
}

export interface Scaling {
  equation: string;
  unit: string;
  decimals: number;
}

export type AxisSource =
  | 'external'
  | 'internal_pure'
  | 'linked_function'
  | 'linked_table';

export type AxisProvenance =
  | 'rom_backed'
  | 'fixed'
  | 'virtual'
  | 'inferred'
  | 'missing'
  | 'unsupported';

export type MapKind = 'table' | 'constant' | 'flag' | 'function';

export type MapOrigin =
  | 'definition'
  | 'blind_scan'
  | 'blind_v3'
  | 'blind_draft'
  | 'custom'
  | 'zero_xdf'
  | 'diff_inferred';

export interface MapFieldDiff {
  field: string;
  active_value: string;
  other_value: string;
}

export interface MapSourceRecord {
  source_id: string;
  source_name: string;
  source_format: string;
  source_sha256?: string | null;
  imported_at_ms?: number;
  original_id: string;
  original_name: string;
  category?: string;
  address: number;
  rows: number;
  cols: number;
  dtype: DType;
  endian: Endian;
  column_major?: boolean;
  major_stride_bits?: number;
  minor_stride_bits?: number;
  equation?: string;
  unit?: string;
  x_axis_summary?: string | null;
  y_axis_summary?: string | null;
  is_active: boolean;
}

export interface MapConflictRecord {
  conflict_id: string;
  other_map_id: string;
  other_source_id: string;
  other_source_name: string;
  other_source_format: string;
  relationship_kind: string;
  field_diffs?: MapFieldDiff[];
  reason: string;
  resolved: boolean;
  resolved_source_id?: string | null;
}

export interface MapVerificationHistoryEntry {
  rom_revision: number;
  maps_revision: number;
  status: string;
  reason: string;
  verified_at_ms: number;
}

export interface MapVerificationStamp {
  rom_revision: number;
  maps_revision: number;
  rom_sha256?: string | null;
  map_fingerprint?: string | null;
  status: string;
  stale: boolean;
  stale_reasons?: string[];
  invalidated_dimensions?: string[];
  reason?: string | null;
  verified_at_ms: number;
  history?: MapVerificationHistoryEntry[];
}

export interface ScopedEquation {
  row?: number | null;
  col?: number | null;
  equation: string;
}

export interface MathVarDef {
  id: string;
  kind: string;
  address?: number | null;
  size_bits?: number;
  flags?: number;
  link_id?: string | null;
}

export interface ValueLookupEntry {
  input: string;
  output: string;
}

export interface ValueLookupTableDef {
  id: string;
  title?: string;
  flags?: number;
  entries: ValueLookupEntry[];
}

export interface SyncGroupDef {
  name: string;
  description?: string;
  flags?: number;
  member_ids: string[];
}

export interface XdfIncludeDef {
  path: string;
  flags?: number;
}

export interface XdfIncludeOverrideDef {
  path: string;
  id: string;
  source_id: string;
}

export interface XdfMergeMapDef {
  kind: number;
  from: string;
  to: string;
}

export interface XdfMergeDef {
  file: string;
  guid?: string;
  maps: XdfMergeMapDef[];
}

export interface XdfHeaderMeta {
  file_version?: string | null;
  def_guid?: string | null;
  title?: string;
  description?: string;
  author?: string;
  code_page?: number | null;
  base_offset?: number;
  base_subtract?: boolean;
  has_open_password?: boolean;
  has_modify_password?: boolean;
}

export type PatchEntryOp = 'overwrite' | 'lor' | 'land' | 'lxor' | 'lclr';

export interface PatchEntryDef {
  name: string;
  address: number;
  patch_data: number[];
  base_data: number[];
  op?: PatchEntryOp;
}

export interface PatchDef {
  id: string;
  name: string;
  category: string;
  description: string;
  entries: PatchEntryDef[];
  flags?: number;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
  is_default_signature?: boolean;
}

export interface SignatureMatchResult {
  has_signatures: boolean;
  matched: boolean;
  matched_patch_names: string[];
}

export interface XdfChecksumDef {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  data_bits: number;
  sum_bits: number;
  little_endian: boolean;
  calculation_method: string;
  plugin_module_id?: string | null;
  filename?: string | null;
}

export interface FunctionDef {
  id: string;
  unique_id: string;
  name: string;
  category: string;
  x_axis: AxisDef;
  y_axis: AxisDef;
  description?: string;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
}

export interface AxisDef {
  address: number;
  length: number;
  dtype: DType;
  endian: Endian;
  scaling: Scaling;
  values?: number[];
  source?: AxisSource;
  link_obj_id?: string | null;
  major_stride_bits?: number;
  minor_stride_bits?: number;
  labels?: string[];
  output_type?: number;
  min_val?: number | null;
  max_val?: number | null;
  use_low_range?: boolean;
  use_high_range?: boolean;
  da_link_id?: string | null;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
  fine_step?: number | null;
  coarse_step?: number | null;
  data_type?: number | null;
  unit_type?: number | null;
  math_vars?: MathVarDef[];
  provenance?: AxisProvenance;
  provenance_unverified?: boolean;
  raw_values?: number[];
  state_reason?: string | null;
  conversion_error?: string | null;
  labels_from_rom?: boolean;
}

export interface MapDef {
  id: string;
  name: string;
  category: string;
  address: number;
  rows: number;
  cols: number;
  dtype: DType;
  endian: Endian;
  column_major?: boolean;
  major_stride_bits?: number;
  minor_stride_bits?: number;
  scaling: Scaling;
  x_axis?: AxisDef | null;
  y_axis?: AxisDef | null;
  description?: string;
  unique_id?: string | null;
  kind?: MapKind;
  bit_mask?: number | null;
  output_type?: number;
  min_val?: number | null;
  max_val?: number | null;
  use_low_range?: boolean;
  use_high_range?: boolean;
  cell_equations?: ScopedEquation[];
  math_vars?: MathVarDef[];
  da_link_id?: string | null;
  origin?: MapOrigin;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
  fine_step?: number | null;
  coarse_step?: number | null;
  data_type?: number | null;
  unit_type?: number | null;
  lookup_ref_id?: string | null;
  inline_lookup?: ValueLookupTableDef | null;
  disable_arbitrary_input?: boolean;
  canonical_key?: string | null;
  source_records?: MapSourceRecord[];
  conflict_records?: MapConflictRecord[];
  verification_stamp?: MapVerificationStamp | null;
}

export interface ConstantDef {
  id: string;
  name: string;
  category: string;
  address: number;
  dtype: DType;
  endian: Endian;
  scaling: Scaling;
  unique_id?: string | null;
  description?: string;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
  fine_step?: number | null;
  coarse_step?: number | null;
  data_type?: number | null;
  unit_type?: number | null;
  da_link_id?: string | null;
  lookup_ref_id?: string | null;
  inline_lookup?: ValueLookupTableDef | null;
  disable_arbitrary_input?: boolean;
  output_type?: number;
  min_val?: number | null;
  max_val?: number | null;
  use_low_range?: boolean;
  use_high_range?: boolean;
  math_vars?: MathVarDef[];
}

export interface FlagDef {
  id: string;
  name: string;
  category: string;
  address: number;
  dtype: DType;
  mask: number;
  endian?: Endian;
  unique_id?: string | null;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
}

export interface Definitions {
  maps: MapDef[];
  constants: ConstantDef[];
  flags: FlagDef[];
  patches?: PatchDef[];
  checksums?: XdfChecksumDef[];
  functions?: FunctionDef[];
  header?: XdfHeaderMeta;
  lookup_tables?: ValueLookupTableDef[];
  sync_groups?: SyncGroupDef[];
  includes?: XdfIncludeDef[];
  include_overrides?: XdfIncludeOverrideDef[];
  merges?: XdfMergeDef[];
}

export interface CellDelta {
  address: number;
  old_raw: number;
  new_raw: number;
}

export interface CommitRecord {
  id: number;
  timestamp: number;
  message: string;
  deltas: CellDelta[];
}

export type DiffKind =
  | { type: 'Scalar' }
  | { type: 'Axis1D'; data: { length: number } }
  | { type: 'Table2D'; data: { suggested_rows: number; suggested_cols: number } }
  | { type: 'ChecksumOrRawBlock' };

export interface DiffRegion {
  id: string;
  start_addr: number;
  end_addr: number;
  byte_len: number;
  changed_byte_count: number;
  max_abs_delta: number;
  mean_delta: number;
  inferred_dtype: DType;
  inferred_endian: Endian;
  classification: DiffKind;
}

export interface DetectedMapCandidate {
  id: string;
  name_hint: string;
  category_hint: string;
  start_addr: number;
  end_addr: number;
  rows: number;
  cols: number;
  dtype: DType;
  endian: Endian;
  confidence: number;
  x_axis_addr?: number | null;
  y_axis_addr?: number | null;
}

export type VisFilterMode = 'all' | 'exact' | 'max';
