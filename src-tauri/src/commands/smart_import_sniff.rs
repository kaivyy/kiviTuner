use super::{SmartFileCategory, SmartFileKind};
use kivi_core::hex_ingest::{detect_format, sniff_valid_hex_or_srec, FirmwareFormat};
use kivi_formats::ols_project::parse_ols;
use kivi_formats::phf::looks_like_ford_phf;
use kivi_scanner::kp_parse::parse_kp_any;

pub(super) fn file_extension_lower(file_name: &str) -> String {
    std::path::Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

pub(crate) fn decode_utf8_or_latin1(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub(crate) fn category_for_kind(kind: SmartFileKind) -> SmartFileCategory {
    match kind {
        SmartFileKind::RawBinary
        | SmartFileKind::HexSrec
        | SmartFileKind::Vbf
        | SmartFileKind::Phf
        | SmartFileKind::Sgo
        | SmartFileKind::FrfOdx => SmartFileCategory::Rom,
        SmartFileKind::Xdf
        | SmartFileKind::CsvXdf
        | SmartFileKind::A2l
        | SmartFileKind::Damos
        | SmartFileKind::KpPack
        | SmartFileKind::EcuXml
        | SmartFileKind::EcuIni
        | SmartFileKind::KiviDefinitionJson => SmartFileCategory::Definition,
        SmartFileKind::OlsProject | SmartFileKind::KiviProject | SmartFileKind::BinStackerLayout => SmartFileCategory::Project,
        SmartFileKind::DatalogCsv | SmartFileKind::DatalogXdl | SmartFileKind::Adx => SmartFileCategory::Telemetry,
        SmartFileKind::Unknown => SmartFileCategory::Unknown,
    }
}

fn looks_like_datalog_csv(head_text: &str, ext: &str) -> bool {
    let mut lines = head_text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(header) = lines.next() else {
        return false;
    };
    let delim = if header.contains(',') {
        ','
    } else if header.contains(';') {
        ';'
    } else if header.contains('\t') {
        '\t'
    } else {
        return false;
    };
    let cols: Vec<String> = header
        .split(delim)
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    if cols.len() < 2 {
        return false;
    }
    let has_telemetry_col = cols.iter().any(|c| {
        c.contains("time")
            || c.contains("rpm")
            || c.contains("afr")
            || c.contains("lambda")
            || c.contains("tps")
            || c.contains("load")
            || c.contains("boost")
            || c.contains("iat")
            || c.contains("ect")
            || c.contains("maf")
            || c.contains("ign")
            || c.contains("knock")
    });
    if has_telemetry_col {
        return true;
    }
    if matches!(ext, "csv" | "tsv" | "log") {
        if let Some(second) = lines.next() {
            let numeric_cells = second
                .split(delim)
                .filter(|c| c.trim().parse::<f64>().is_ok())
                .count();
            return numeric_cells >= 2;
        }
    }
    false
}

/// Content-first smart format sniffer; uses file extension only as final tie-breaker.
pub fn sniff_file_kind(file_name: &str, bytes: &[u8]) -> (SmartFileKind, f64, String) {
    if bytes.is_empty() {
        return (SmartFileKind::Unknown, 0.0, "File is empty".to_string());
    }
    let ext = file_extension_lower(file_name);

    // 1. Binary container magics first.
    if bytes.len() >= 0x39 && &bytes[0..16] == b"SGML Object File" {
        return (
            SmartFileKind::Sgo,
            0.99,
            "Matched SGML Object File SGO container header".to_string(),
        );
    }
    if bytes.len() >= 24 && bytes[0..4] == 0x0000_000Bu32.to_le_bytes() && parse_ols(bytes).is_ok()
    {
        return (
            SmartFileKind::OlsProject,
            0.99,
            "Matched OLS binary project signature".to_string(),
        );
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return (
            SmartFileKind::Unknown,
            0.99,
            "Compressed ZIP archive — extract contents before loading as an ECU ROM".to_string(),
        );
    }
    if bytes.starts_with(b"Z\r\n\x01") || bytes.starts_with(b"X\r\n\x01") {
        let reason = match kivi_formats::honda_rwd::parse_honda_rwd_summary(bytes) {
            Ok(summary) => format!(
                "Honda HDS .rwd container ({}): encrypted calibration payload requires external K.RWD key ({} B ciphertext)",
                summary.part_numbers.join(", "),
                match summary.payload_status {
                    kivi_formats::honda_rwd::HondaRwdPayloadStatus::EncryptedUnsupported { payload_len, .. } => payload_len,
                }
            ),
            Err(e) => format!("Honda .rwd encrypted container (unsupported offline decrypt): {e}"),
        };
        return (SmartFileKind::Unknown, 0.96, reason);
    }
    if looks_like_ford_phf(bytes) {
        return (
            SmartFileKind::Phf,
            0.98,
            "Matched Ford .phf '$' header and verified binary ':' record".to_string(),
        );
    }

    // 2. Text / XML / structured ASCII signatures (sample first 16 KiB).
    let sample_len = bytes.len().min(16 * 1024);
    let head = decode_utf8_or_latin1(&bytes[..sample_len]);
    let head_lower = head.to_ascii_lowercase();
    let trimmed = head_lower.trim_start();

    if trimmed.starts_with('{')
        && head_lower.contains("\"format_version\"")
        && head_lower.contains("\"original_rom_b64\"")
    {
        return (
            SmartFileKind::KiviProject,
            0.99,
            "Matched kiviTuner portable project manifest".to_string(),
        );
    }

    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && (head_lower.contains("\"kivi_native_definition\"")
            || ((head_lower.contains("\"schemaversion\"")
                || head_lower.contains("\"schema_version\"")
                || head_lower.contains("\"version\""))
                && (head_lower.contains("\"maps\"") || head_lower.contains("\"workspace_maps\"")))
            || (trimmed.starts_with('[')
                && head_lower.contains("\"address\"")
                && head_lower.contains("\"rows\"")))
    {
        return (
            SmartFileKind::KiviDefinitionJson,
            0.97,
            "Matched kiviTuner native JSON calibration definition".to_string(),
        );
    }

    if head_lower.contains("<xdfformat")
        || (ext != "adx" && bytes.starts_with(&[0x05, 0x22, 0x97, 0x00]))
    {
        return (
            SmartFileKind::Xdf,
            0.99,
            "Matched XDFFORMAT calibration definition header".to_string(),
        );
    }

    if head_lower.contains("<adxformat")
        || (ext == "adx" && bytes.starts_with(&[0x05, 0x22, 0x97, 0x00]))
    {
        return (
            SmartFileKind::Adx,
            0.98,
            "Matched ADX telemetry acquisition definition".to_string(),
        );
    }

    if ((head_lower.contains("<rom") || head_lower.contains("<ecuxml"))
        && (head_lower.contains("<table")
            || head_lower.contains("<scaling")
            || head_lower.contains("<romid")))
        || (head_lower.contains("<ecus") && head_lower.contains("<ecu_struct"))
    {
        return (
            SmartFileKind::EcuXml,
            0.98,
            "Matched ECU XML table definition structure".to_string(),
        );
    }

    if head_lower.contains("<odx")
        || (head_lower.contains("<flash") && head_lower.contains("<datablocks"))
    {
        return (
            SmartFileKind::FrfOdx,
            0.98,
            "Matched ODX flash container XML".to_string(),
        );
    }

    if head_lower.contains("vbf_version") && head.contains('{') {
        return (
            SmartFileKind::Vbf,
            0.98,
            "Matched VBF flash container header".to_string(),
        );
    }

    if head.contains("ASAP2_VERSION")
        || (head.contains("/begin MODULE")
            && (head.contains("/begin CHARACTERISTIC") || head.contains("/begin AXIS_PTS")))
    {
        return (
            SmartFileKind::A2l,
            0.99,
            "Matched ASAP2 / A2L definition blocks".to_string(),
        );
    }

    if head.contains("/DMD")
        || head.contains("/SPZ")
        || (head.contains("/UMP") && head.contains("/ECU"))
    {
        return (
            SmartFileKind::Damos,
            0.98,
            "Matched DAMOS record directives (/DMD /SPZ /UMP)".to_string(),
        );
    }

    if matches!(
        sniff_valid_hex_or_srec(bytes),
        FirmwareFormat::IntelHex | FirmwareFormat::SRecord
    ) {
        return (
            SmartFileKind::HexSrec,
            0.99,
            "Verified Intel HEX / Motorola S-Record checksummed frames".to_string(),
        );
    }

    if (head_lower.contains("[megatune]") || head_lower.contains("[tunerstudio]"))
        || (ext == "ini" && (head_lower.contains("[constants]") || head_lower.contains("signature")))
    {
        return (
            SmartFileKind::EcuIni,
            0.96,
            "Matched ECU INI configuration sections".to_string(),
        );
    }

    if parse_kp_any(bytes).is_ok() {
        return (
            SmartFileKind::KpPack,
            0.95,
            "Verified binary or plaintext KP map pack header".to_string(),
        );
    }

    if head_lower.contains("<xdlformat") {
        return (
            SmartFileKind::DatalogXdl,
            0.99,
            "Matched <XDLFORMAT> XML datalog session".to_string(),
        );
    }

    if head_lower.contains("[binstacker]") && (ext == "bsl" || head_lower.contains("blocksize")) {
        return (
            SmartFileKind::BinStackerLayout,
            0.96,
            "Matched [BinStacker] multi-bank layout (.bsl)".to_string(),
        );
    }

    if (head_lower.contains("objtype") && head_lower.contains("zoffset"))
        || (matches!(ext.as_str(), "csv" | "tsv" | "txt")
            && head_lower.contains("zoffsethex")
            && head_lower.contains("name"))
    {
        return (
            SmartFileKind::CsvXdf,
            0.95,
            "Detected delimited CSV/TSV parameter table with ObjType/ZOffsetHex columns".to_string(),
        );
    }

    if looks_like_datalog_csv(&head, &ext) {
        return (
            SmartFileKind::DatalogCsv,
            0.92,
            "Detected delimited telemetry datalog columns".to_string(),
        );
    }

    // 3. Extension tie-breakers for encrypted containers / legacy text variants / raw binaries.
    match ext.as_str() {
        "frf" => (
            SmartFileKind::FrfOdx,
            0.88,
            "Identified FRF encrypted flash archive by extension".to_string(),
        ),
        "odx" | "pdx" => (
            SmartFileKind::FrfOdx,
            0.85,
            "Identified ODX flash file by extension".to_string(),
        ),
        "vbf" => (
            SmartFileKind::Vbf,
            0.85,
            "Identified VBF flash file by extension".to_string(),
        ),
        "phf" => (
            SmartFileKind::Phf,
            0.85,
            "Identified Ford PHF flash file by extension".to_string(),
        ),
        "sgo" => (
            SmartFileKind::Sgo,
            0.85,
            "Identified SGO flash file by extension".to_string(),
        ),
        "xdf" => (
            SmartFileKind::Xdf,
            0.82,
            "Identified XDF definition file by extension".to_string(),
        ),
        "a2l" => (
            SmartFileKind::A2l,
            0.82,
            "Identified A2L definition file by extension".to_string(),
        ),
        "dam" | "damos" => (
            SmartFileKind::Damos,
            0.82,
            "Identified DAMOS definition file by extension".to_string(),
        ),
        "kp" => (
            SmartFileKind::KpPack,
            0.80,
            "Identified KP map pack by extension".to_string(),
        ),
        "ols" => (
            SmartFileKind::OlsProject,
            0.80,
            "Identified OLS project file by extension".to_string(),
        ),
        "kiviproj" => (
            SmartFileKind::KiviProject,
            0.85,
            "Identified kiviTuner project file by extension".to_string(),
        ),
        "kividef" => (
            SmartFileKind::KiviDefinitionJson,
            0.86,
            "Identified kiviTuner native definition file by extension".to_string(),
        ),
        "hex" | "s19" | "s28" | "s37" | "srec" | "mot" => {
            if matches!(detect_format(bytes), FirmwareFormat::RawBinary) {
                (
                    SmartFileKind::RawBinary,
                    0.90,
                    format!(
                        "Raw ROM binary payload inside .{ext} file ({} bytes)",
                        bytes.len()
                    ),
                )
            } else {
                (
                    SmartFileKind::HexSrec,
                    0.78,
                    "Identified text firmware container by extension".to_string(),
                )
            }
        }
        "ini" => (
            SmartFileKind::EcuIni,
            0.75,
            "Identified ECU INI definition by extension".to_string(),
        ),
        "xml" => (
            SmartFileKind::EcuXml,
            0.70,
            "Identified XML file as ECU XML candidate".to_string(),
        ),
        "csv" | "tsv" | "log" => (
            SmartFileKind::DatalogCsv,
            0.72,
            "Identified delimited log file by extension".to_string(),
        ),
        "xdl" => (
            SmartFileKind::DatalogXdl,
            0.82,
            "Identified XML datalog session (.xdl) by extension".to_string(),
        ),
        "bsl" => (
            SmartFileKind::BinStackerLayout,
            0.80,
            "Identified Bin Stacker Layout (.bsl) by extension".to_string(),
        ),
        "adx" => (
            SmartFileKind::Adx,
            0.85,
            "Identified ADX telemetry definition by extension".to_string(),
        ),
        _ => (
            SmartFileKind::RawBinary,
            0.90,
            format!("Raw ROM binary payload ({} bytes)", bytes.len()),
        ),
    }
}
