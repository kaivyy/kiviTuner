//! Extended Datalog (`.xdl`) XML session serializer and validating parser.

use std::collections::HashMap;

use crate::errors::ProtocolError;
use crate::model::{EcuIdentity, TelemetryFrame};
use crate::validation::validate_telemetry_frame;

use super::csv::{flags_from_hex, flags_to_hex, MAX_DATA_ROWS, MAX_PAYLOAD_BYTES};
use super::session::{DatalogSession, SessionMetadata};

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' | '\n' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_xml(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn extract_tag_text(src: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = src.find(&open)? + open.len();
    let end = src[start..].find(&close)? + start;
    Some(unescape_xml(src[start..end].trim()))
}

fn parse_xml_attrs(attr_str: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = attr_str.trim();
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() || rest == "/" {
            break;
        }
        let Some(eq_idx) = rest.find('=') else {
            break;
        };
        let key = rest[..eq_idx].trim().to_ascii_lowercase();
        rest = rest[eq_idx + 1..].trim_start();
        let Some(after_q) = rest.strip_prefix('"') else {
            break;
        };
        let Some(end_q) = after_q.find('"') else {
            break;
        };
        let val = unescape_xml(&after_q[..end_q]);
        map.insert(key, val);
        rest = &after_q[end_q + 1..];
    }
    map
}

fn attr_u64(attrs: &HashMap<String, String>, k: &str, row: usize) -> Result<u64, ProtocolError> {
    let s = attrs
        .get(k)
        .ok_or_else(|| ProtocolError::InvalidFormat(format!("XDL frame {row} missing '{k}'")))?;
    s.parse::<u64>()
        .map_err(|e| ProtocolError::InvalidFormat(format!("XDL frame {row} bad '{k}': {e}")))
}

fn attr_f32(attrs: &HashMap<String, String>, k: &str, row: usize) -> Result<f32, ProtocolError> {
    let s = attrs
        .get(k)
        .ok_or_else(|| ProtocolError::InvalidFormat(format!("XDL frame {row} missing '{k}'")))?;
    let v = s
        .parse::<f32>()
        .map_err(|e| ProtocolError::InvalidFormat(format!("XDL frame {row} bad '{k}': {e}")))?;
    if !v.is_finite() {
        return Err(ProtocolError::InvalidFormat(format!(
            "XDL frame {row} non-finite '{k}'"
        )));
    }
    Ok(v)
}

/// Serializes a [`DatalogSession`] into self-describing `.xdl` XML format.
pub fn serialize_xdl_to_string(session: &DatalogSession) -> Result<String, ProtocolError> {
    let m = &session.metadata;
    let mut out = String::with_capacity(session.frames.len() * 140 + 512);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<XDLFORMAT version=\"1.0\">\n");
    out.push_str("  <XDLHEADER>\n");
    out.push_str(&format!("    <session_id>{}</session_id>\n", escape_xml(&m.session_id)));
    out.push_str(&format!("    <started_at>{}</started_at>\n", escape_xml(&m.started_at_iso)));
    if let Some(ref ended) = m.ended_at_iso {
        out.push_str(&format!("    <ended_at>{}</ended_at>\n", escape_xml(ended)));
    }
    out.push_str(&format!("    <sample_rate_hz>{:.2}</sample_rate_hz>\n", m.sample_rate_hz));
    out.push_str(&format!("    <notes>{}</notes>\n", escape_xml(&m.notes)));
    if let Some(ref ecu) = m.ecu_identity {
        out.push_str(&format!(
            "    <ECU id=\"{}\" vin=\"{}\" sw=\"{}\" hw=\"{}\" proto=\"{}\" simulated=\"{}\" />\n",
            escape_xml(&ecu.ecu_id),
            escape_xml(ecu.vin.as_deref().unwrap_or("")),
            escape_xml(&ecu.software_version),
            escape_xml(&ecu.hardware_version),
            escape_xml(&ecu.protocol_name),
            ecu.is_simulated
        ));
    }
    out.push_str("  </XDLHEADER>\n");
    out.push_str("  <FRAMES>\n");
    for f in &session.frames {
        out.push_str(&format!(
            "    <FRAME ts=\"{}\" seq=\"{}\" rpm=\"{:.2}\" tps=\"{:.2}\" map=\"{:.2}\" ect=\"{:.2}\" iat=\"{:.2}\" vbatt=\"{:.3}\" ign=\"{:.2}\" pw=\"{:.3}\" afr=\"{:.3}\" spd=\"{:.2}\" gear=\"{}\" flags=\"{}\" />\n",
            f.timestamp_ms,
            f.sequence,
            f.rpm,
            f.tps,
            f.map_kpa,
            f.ect_c,
            f.iat_c,
            f.battery_volts,
            f.ignition_advance_deg,
            f.injector_pulse_width_ms,
            f.afr,
            f.speed_kph,
            f.gear,
            flags_to_hex(&f.status_flags)
        ));
    }
    out.push_str("  </FRAMES>\n");
    out.push_str("</XDLFORMAT>\n");
    Ok(out)
}

/// Parses and validates an `.xdl` XML datalog string into a [`DatalogSession`].
pub fn parse_xdl_from_str(xdl: &str) -> Result<DatalogSession, ProtocolError> {
    if xdl.len() > MAX_PAYLOAD_BYTES {
        return Err(ProtocolError::InvalidFormat(
            "XDL payload exceeds 50 MB size limit".to_string(),
        ));
    }
    if !xdl.contains("<XDLFORMAT") {
        return Err(ProtocolError::InvalidFormat(
            "Missing <XDLFORMAT root element in .xdl payload".to_string(),
        ));
    }

    let session_id = extract_tag_text(xdl, "session_id").unwrap_or_else(|| "xdl-import".to_string());
    let started_at_iso = extract_tag_text(xdl, "started_at").unwrap_or_default();
    let ended_at_iso = extract_tag_text(xdl, "ended_at");
    let notes = extract_tag_text(xdl, "notes").unwrap_or_default();
    let sample_rate_hz = extract_tag_text(xdl, "sample_rate_hz")
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(20.0);

    let mut ecu_identity: Option<EcuIdentity> = None;
    if let Some(ecu_start) = xdl.find("<ECU ") {
        if let Some(rel_end) = xdl[ecu_start..].find("/>") {
            let attrs = parse_xml_attrs(&xdl[ecu_start + 5..ecu_start + rel_end]);
            ecu_identity = Some(EcuIdentity {
                ecu_id: attrs.get("id").cloned().unwrap_or_default(),
                vin: attrs.get("vin").filter(|v| !v.is_empty()).cloned(),
                software_version: attrs.get("sw").cloned().unwrap_or_default(),
                hardware_version: attrs.get("hw").cloned().unwrap_or_default(),
                protocol_name: attrs.get("proto").cloned().unwrap_or_default(),
                is_simulated: attrs.get("simulated").is_some_and(|v| v == "true"),
            });
        }
    }

    let mut frames = Vec::new();
    let mut search_from = 0usize;
    while let Some(pos) = xdl[search_from..].find("<FRAME ") {
        if frames.len() >= MAX_DATA_ROWS {
            return Err(ProtocolError::InvalidFormat(
                "XDL frame count exceeds 500,000 limit".to_string(),
            ));
        }
        let abs = search_from + pos + 7;
        let Some(rel_end) = xdl[abs..].find("/>") else {
            return Err(ProtocolError::InvalidFormat(
                "Unterminated <FRAME .../> element in XDL".to_string(),
            ));
        };
        let attrs = parse_xml_attrs(&xdl[abs..abs + rel_end]);
        let row = frames.len() + 1;
        let gear = attrs
            .get("gear")
            .ok_or_else(|| ProtocolError::InvalidFormat(format!("XDL frame {row} missing 'gear'")))?
            .parse::<u8>()
            .map_err(|e| ProtocolError::InvalidFormat(format!("XDL frame {row} bad 'gear': {e}")))?;
        let flags_hex = attrs.get("flags").map(String::as_str).unwrap_or("0x00");
        let frame = TelemetryFrame {
            timestamp_ms: attr_u64(&attrs, "ts", row)?,
            sequence: attr_u64(&attrs, "seq", row)?,
            is_simulated: false,
            rpm: attr_f32(&attrs, "rpm", row)?,
            tps: attr_f32(&attrs, "tps", row)?,
            map_kpa: attr_f32(&attrs, "map", row)?,
            ect_c: attr_f32(&attrs, "ect", row)?,
            iat_c: attr_f32(&attrs, "iat", row)?,
            battery_volts: attr_f32(&attrs, "vbatt", row)?,
            ignition_advance_deg: attr_f32(&attrs, "ign", row)?,
            injector_pulse_width_ms: attr_f32(&attrs, "pw", row)?,
            afr: attr_f32(&attrs, "afr", row)?,
            speed_kph: attr_f32(&attrs, "spd", row)?,
            gear,
            status_flags: flags_from_hex(flags_hex)?,
        };
        let report = validate_telemetry_frame(&frame);
        if !report.is_valid() {
            let errs = report
                .errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(ProtocolError::InvalidFormat(format!(
                "XDL frame {row} out of range: {errs}"
            )));
        }
        frames.push(frame);
        search_from = abs + rel_end + 2;
    }

    let mut metadata = SessionMetadata::new(session_id, started_at_iso);
    metadata.ended_at_iso = ended_at_iso;
    metadata.sample_rate_hz = sample_rate_hz;
    metadata.ecu_identity = ecu_identity;
    metadata.total_samples_recorded = frames.len();
    metadata.notes = notes;
    Ok(DatalogSession::new(metadata, frames))
}
