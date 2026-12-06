use kivi_core::hex_ingest::{ingest_firmware_sparse, FirmwareSegment};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FirmwareIngestReport {
    /// Detected container format: `IntelHex`, `SRecord`, or `RawBinary`.
    pub format: String,
    /// Lowest record address, or `null` when the input carried no data records
    /// or is a raw binary (which has no inherent address).
    pub base_address: Option<u32>,
    /// Contiguous reconstruction (primary segment cluster when sparse span > 64 MiB); gaps filled with 0xFF.
    pub bytes: Vec<u8>,
    /// Number of parsed data records.
    pub record_count: usize,
    /// Entry point when a valid start-address record supplied one.
    pub entry_point: Option<u32>,
    /// Coalesced sparse segments preserved when multi-region containers exceed flat buffer cap.
    #[serde(default)]
    pub segments: Vec<FirmwareSegment>,
    #[serde(default)]
    pub sparse_truncated_flat: bool,
    #[serde(default)]
    pub omitted_segments: Vec<(u32, usize)>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Detects and parses a firmware container (Intel HEX, S-Record, SP-Daten `.0pa`, or raw BIN).
///
/// **Read-only.** Nothing is written to the ROM, map definitions, or any
/// calibration state; the caller decides what to do with the bytes.
pub fn ingest_firmware_inner(data: &[u8]) -> Result<FirmwareIngestReport, String> {
    let r = ingest_firmware_sparse(data, 0xFF).map_err(|e| e.to_string())?;
    Ok(FirmwareIngestReport {
        format: format!("{:?}", r.format),
        base_address: r.base_address,
        bytes: r.bytes,
        record_count: r.record_count,
        entry_point: r.entry_point,
        segments: r.segments,
        sparse_truncated_flat: r.sparse_truncated_flat,
        omitted_segments: r.omitted_segments,
        warnings: r.warnings,
    })
}


/// One VBF segment as supplied by, or returned to, the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VbfSegmentPayload {
    /// Load address of the segment.
    pub start_address: u32,
    /// Segment bytes.
    pub data: Vec<u8>,
}

/// Serializes segments into a VBF container.
///
/// **Limitation, surfaced to the caller:** this produces the simplified dialect
/// the ported codec supports (ASCII header + length-prefixed segments). It is
/// **not** validated against real OEM VBF files and makes no compatibility claim
/// beyond round-tripping through [`parse_vbf_inner`].
pub fn serialize_vbf_inner(
    sw_part_number: &str,
    segments: &[VbfSegmentPayload],
) -> Result<Vec<u8>, String> {
    let core: Vec<kivi_formats::vbf::FirmwareMemorySegment> = segments
        .iter()
        .map(|s| kivi_formats::vbf::FirmwareMemorySegment {
            start_address: s.start_address,
            data: s.data.clone(),
            crc16_ccitt: 0, // recomputed by the serializer
        })
        .collect();
    Ok(kivi_formats::vbf::serialize_to_vbf(sw_part_number, &core))
}

/// Parses a VBF container into its header and segments.
///
/// Every declared length is validated before slicing, so truncated or hostile
/// input yields an error rather than a panic.
pub fn parse_vbf_inner(vbf_bytes: &[u8]) -> Result<(String, Vec<VbfSegmentPayload>), String> {
    let (header, segments) =
        kivi_formats::vbf::parse_vbf_segments(vbf_bytes).map_err(|e| e.to_string())?;
    Ok((
        header,
        segments
            .into_iter()
            .map(|s| VbfSegmentPayload {
                start_address: s.start_address,
                data: s.data,
            })
            .collect(),
    ))
}


/// Serializable VBF parse result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VbfParseReport {
    /// Raw ASCII header text.
    pub header: String,
    /// Segments in file order.
    pub segments: Vec<VbfSegmentPayload>,
}

// ---------------------------------------------------------------------------
// Wave 4: address translation integration
// ---------------------------------------------------------------------------

/// Result of an address translation, including which rule matched.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddressTranslationReport {
    /// Translated value.
    pub value: u32,
    /// True when no rule matched and the input was returned unchanged.
    pub is_identity_fallback: bool,
    /// Name of the rule that matched, or `null`.
    ///
    /// This is what makes ambiguity visible: the RH850 raw range overlaps the
    /// cached window, so a raw offset there resolves through the *cached* rule.
    /// A caller that sees only `value` would never notice.
    pub matched_rule: Option<String>,
}

/// Translates an address in the requested direction.
///
/// `direction` is `"cpu_to_raw"` or `"raw_to_cpu"`.
///
/// **Not a write-address validator.** This maps between the CPU view and the raw
/// file view for analysis only; it confers no permission to write to a device.
pub fn translate_address_inner(
    direction: &str,
    address: u32,
) -> Result<AddressTranslationReport, String> {
    let translator = kivi_core::address_translation::MemoryAddressTranslator::default();

    let (t, matched) = match direction {
        "cpu_to_raw" => {
            let t = kivi_core::address_translation::cpu_to_raw(&translator, address)?;
            let rule = translator
                .segments
                .iter()
                .find(|s| address >= s.cpu_start_address && address <= s.cpu_end_address)
                .map(|s| s.name.clone());
            (t, rule)
        }
        "raw_to_cpu" => {
            let t = kivi_core::address_translation::raw_to_cpu(&translator, address)?;
            let rule = translator
                .segments
                .iter()
                .find(|s| {
                    let size = s.cpu_end_address - s.cpu_start_address;
                    address >= s.raw_file_offset && address <= s.raw_file_offset + size
                })
                .map(|s| s.name.clone());
            (t, rule)
        }
        other => {
            return Err(format!(
                "Unknown translation direction '{}' (expected 'cpu_to_raw' or 'raw_to_cpu')",
                other
            ))
        }
    };

    Ok(AddressTranslationReport {
        value: t.value,
        is_identity_fallback: t.is_identity_fallback,
        matched_rule: matched,
    })
}

