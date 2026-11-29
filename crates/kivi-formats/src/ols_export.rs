use crate::ols_project::{OlsProject, OlsVersionImage};

const OLS_MAGIC: u32 = 0x0000_000B;
const OLS_SIG: &[u8; 11] = b"WinOLS File";
const MODERN_FMT_MIN: u32 = 200;
const SENTINEL_A: u32 = 0xFADE_CAFE;
const SENTINEL_B: u32 = 0xCAFE_AFFE;
const DATA_START_PRE: usize = 26;
const PROJ_TAG_LEN: usize = 10;
const FRAMING_BYTES: usize = 76;

fn write_cstring(out: &mut Vec<u8>, value: &str, schema: u32) {
    let raw: Vec<u8> = value
        .chars()
        .take(8192)
        .map(|c| {
            let code = c as u32;
            if (32..=255).contains(&code) || code == 9 || code == 10 || code == 13 {
                code as u8
            } else {
                b'?'
            }
        })
        .collect();
    if schema >= 439 {
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&raw);
        return;
    }
    if raw.is_empty() {
        out.extend_from_slice(&0u32.to_le_bytes());
        return;
    }
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&raw);
    out.push(0);
}

fn write_version_segment(out: &mut Vec<u8>, version: &OlsVersionImage) -> Result<(), String> {
    if version.rom_data.is_empty() {
        return Ok(());
    }
    if version.rom_data.len() > 16 * 1024 * 1024 - FRAMING_BYTES {
        return Err(format!(
            "OLS version '{}' length {} exceeds segment size cap",
            version.name,
            version.rom_data.len()
        ));
    }

    out.extend_from_slice(&[0u8; DATA_START_PRE]);

    if version.index == 0 {
        out.extend_from_slice(&[0xAFu8; PROJ_TAG_LEN]);
    } else {
        let mut tag = [b' '; PROJ_TAG_LEN];
        let label = format!("V{}", version.index);
        for (dst, src) in tag.iter_mut().zip(label.as_bytes().iter()) {
            *dst = *src;
        }
        out.extend_from_slice(&tag);
    }
    out.extend_from_slice(&[0u8; 8]);

    let sz = (version.rom_data.len() + FRAMING_BYTES) as u32;
    let fb = version.base_address.saturating_sub(FRAMING_BYTES as u32);
    let fe = fb
        .checked_add(sz - 1)
        .ok_or_else(|| "OLS version flash end address overflow".to_string())?;

    let desc: [u32; 8] = [0, 0, 0, fb, fe, SENTINEL_A, SENTINEL_B, 0];
    for word in desc {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&version.rom_data);
    Ok(())
}

/// Serializes an [`OlsProject`] container cleanly with the standard `.ols` header,
/// schema metadata strings, and embedded version segments that round-trip via `parse_ols`.
pub fn export_ols_project(project: &OlsProject) -> Result<Vec<u8>, String> {
    let schema = project.header.format_version.max(MODERN_FMT_MIN);
    let mut out = Vec::with_capacity(512 + project.versions.iter().map(|v| v.rom_data.len()).sum::<usize>());

    out.extend_from_slice(&OLS_MAGIC.to_le_bytes());
    out.extend_from_slice(OLS_SIG);
    out.push(0);
    out.extend_from_slice(&schema.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let m = &project.metadata;
    for field in [
        &m.make,
        &m.model,
        &m.vehicle_type,
        &m.year,
        &m.output,
        &m.cylinders,
        &m.country,
        &m.drivetrain,
        &m.memory,
        &m.manufacturer,
        &m.ecu_name,
        &m.hw_number,
        &m.sw_number,
        &m.production_no,
        &m.engine_code,
        &m.transmission,
    ] {
        write_cstring(&mut out, field, schema);
    }

    out.extend_from_slice(&m.last_write_time.to_le_bytes());
    write_cstring(&mut out, &m.original_file_name, schema);
    write_cstring(&mut out, &m.tool_version_string, schema);
    write_cstring(&mut out, "", schema);
    write_cstring(&mut out, &m.revision_tag, schema);
    write_cstring(&mut out, "", schema);
    write_cstring(&mut out, "", schema);
    write_cstring(&mut out, "", schema);

    if schema >= 0x6E {
        write_cstring(&mut out, &m.base_address_hex, schema);
    }
    if schema >= 0x30 {
        out.extend_from_slice(&m.build_number.unwrap_or(0).to_le_bytes());
    }
    if schema >= 0x34 {
        out.extend_from_slice(&m.checksum.unwrap_or(0).to_le_bytes());
    }
    if schema >= 0x38 {
        out.extend_from_slice(&m.flags.unwrap_or(0).to_le_bytes());
    }
    if schema >= 0x3E {
        write_cstring(&mut out, &m.import_comment, schema);
    }
    if schema >= 0x3F {
        out.extend_from_slice(&m.post_comment_flag.unwrap_or(0).to_le_bytes());
    }
    if schema >= 0x40 {
        write_cstring(&mut out, &m.tag, schema);
    }
    if schema >= 0x4F {
        out.extend_from_slice(&m.region_count.unwrap_or(0).to_le_bytes());
    }
    if schema >= 0x55 {
        write_cstring(&mut out, &m.notes, schema);
    }

    for version in &project.versions {
        write_version_segment(&mut out, version)?;
    }

    let declared_size = u32::try_from(out.len())
        .map_err(|_| "OLS export exceeded 4 GiB container limit".to_string())?;
    out[0x14..0x18].copy_from_slice(&declared_size.to_le_bytes());
    Ok(out)
}
