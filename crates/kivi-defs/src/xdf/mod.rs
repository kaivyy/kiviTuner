mod attrs;
pub mod crypto;
mod finalize;
mod hydrate;
mod legacy_v111;
mod merge;
mod parser;
mod parser_end;
pub(crate) mod types;

pub use finalize::{definitions_to_workspace_maps, maps_to_definitions};
pub use hydrate::{hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom};
pub use merge::{
    apply_xdf_merge, find_sync_group_peers, preview_xdf_merge, resolve_xdf_includes,
    XdfMergeAction, XdfMergePreviewEntry,
};
pub use parser::{
    parse_xdf, parse_xdf_full, parse_xdf_full_bytes, parse_xdf_full_with_password,
    parse_xdf_full_with_warnings, XdfParseOutcome,
};
pub use types::{XdfError, MAX_AXIS_POINTS, MAX_LINK_DEPTH, MAX_TABLE_CELLS};
