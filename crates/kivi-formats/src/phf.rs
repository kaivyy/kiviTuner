//! Ford `.phf` calibration container adapter in `kivi-formats`.
//!
//! Delegates parsing and serialization directly to `kivi_core::phf` so no
//! record codec logic is duplicated across crates.

pub use kivi_core::phf::{
    looks_like_ford_phf, parse_ford_phf_binary_records, parse_ford_phf_container,
    serialize_ford_phf_binary_records, ParsedPhfContainer,
};

/// Parses a Ford `.phf` container buffer into its ASCII header and physical
/// memory segments.
pub fn parse_ford_phf(bytes: &[u8]) -> Result<ParsedPhfContainer, String> {
    parse_ford_phf_container(bytes)
}
