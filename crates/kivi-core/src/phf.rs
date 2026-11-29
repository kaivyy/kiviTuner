//! Ford `.phf` binary container parser and serializer.
//!
//! Ford `.phf` files begin with an ASCII metadata header terminated by `$`
//! (`0x24`), followed by raw binary Intel-HEX-like records prefixed with `:`
//! (`0x3A`): `[len, addr_hi, addr_lo, rec_type, data[len], checksum8]`.
//! The two's-complement 8-bit sum across `[len .. checksum8]` equals `0x00`.

/// Decoded contents of a Ford `.phf` binary container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPhfContainer {
    pub header_text: String,
    pub segments: Vec<(u32, Vec<u8>)>,
}

/// Returns `true` when `bytes` begins with an ASCII header delimited by `$` and
/// at least one checksum-verified binary `:` record.
pub fn looks_like_ford_phf(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let Some(dollar_pos) = head.iter().position(|&b| b == b'$') else {
        return false;
    };
    if !bytes[..dollar_pos]
        .iter()
        .all(|&b| b == b'\r' || b == b'\n' || b == b'\t' || (0x20..=0x7E).contains(&b))
    {
        return false;
    }
    let mut pos = dollar_pos + 1;
    while pos < bytes.len() && bytes[pos] != b':' && pos - dollar_pos <= 64 {
        pos += 1;
    }
    validate_record_at(bytes, pos).is_some()
}

fn validate_record_at(phf: &[u8], pos: usize) -> Option<(usize, usize, u32, u8)> {
    if phf.get(pos) != Some(&b':') {
        return None;
    }
    if pos.checked_add(5)? >= phf.len() {
        return None;
    }
    let rec_len = *phf.get(pos + 1)? as usize;
    let total_rec_bytes = rec_len + 5;
    let end = pos.checked_add(1)?.checked_add(total_rec_bytes)?;
    let rec_slice = phf.get(pos + 1..end)?;
    let sum8 = rec_slice.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    if sum8 != 0 {
        return None;
    }
    let addr16 = ((rec_slice[1] as u32) << 8) | (rec_slice[2] as u32);
    let rec_type = rec_slice[3];
    if !matches!(rec_type, 0x00 | 0x01 | 0x02 | 0x04) {
        return None;
    }
    Some((end, rec_len, addr16, rec_type))
}

/// Parses a Ford `.phf` container into its ASCII header text and coalesced
/// physical memory segments.
pub fn parse_ford_phf_container(phf: &[u8]) -> Result<ParsedPhfContainer, String> {
    let dollar_pos = phf
        .iter()
        .position(|&b| b == b'$')
        .ok_or_else(|| "Missing '$' header terminator in Ford .phf container".to_string())?;
    let header_text = String::from_utf8_lossy(&phf[..dollar_pos]).to_string();

    let mut pos = dollar_pos + 1;
    while pos < phf.len() && phf[pos] != b':' {
        pos += 1;
    }
    if pos >= phf.len() {
        return Err("No ':' binary record marker found in Ford .phf container".to_string());
    }

    let mut upper_addr = 0u32;
    let mut seg_addr = 0u32;
    let mut segments: Vec<(u32, Vec<u8>)> = Vec::new();

    while pos < phf.len() {
        if phf[pos] != b':' {
            break;
        }
        if pos.checked_add(5).is_none_or(|n| n >= phf.len()) {
            return Err("Truncated binary record header in Ford .phf container".to_string());
        }
        let rec_len = phf[pos + 1] as usize;
        let total_rec_bytes = rec_len + 5;
        let end = pos
            .checked_add(1)
            .and_then(|v| v.checked_add(total_rec_bytes))
            .filter(|&e| e <= phf.len())
            .ok_or_else(|| "Truncated binary record payload in Ford .phf container".to_string())?;

        let rec_slice = &phf[pos + 1..end];
        let sum8 = rec_slice.iter().fold(0u8, |a, &b| a.wrapping_add(b));
        if sum8 != 0 {
            return Err(format!(
                "Ford .phf record checksum mismatch at offset 0x{:X} (sum=0x{:02X})",
                pos, sum8
            ));
        }
        let addr16 = ((rec_slice[1] as u32) << 8) | (rec_slice[2] as u32);
        let rec_type = rec_slice[3];
        let data = &rec_slice[4..4 + rec_len];

        match rec_type {
            0x00 => {
                let phys_addr = upper_addr.wrapping_add(seg_addr).wrapping_add(addr16);
                if let Some(last) = segments.last_mut() {
                    if u32::try_from(last.1.len())
                        .ok()
                        .and_then(|l| last.0.checked_add(l))
                        == Some(phys_addr)
                    {
                        last.1.extend_from_slice(data);
                    } else {
                        segments.push((phys_addr, data.to_vec()));
                    }
                } else {
                    segments.push((phys_addr, data.to_vec()));
                }
            }
            0x01 => break,
            0x02 => {
                if rec_len != 2 {
                    return Err(
                        "Invalid length for .phf Extended Segment Address record (0x02)".to_string(),
                    );
                }
                seg_addr = (((data[0] as u32) << 8) | (data[1] as u32)) << 4;
            }
            0x04 => {
                if rec_len != 2 {
                    return Err(
                        "Invalid length for .phf Extended Linear Address record (0x04)".to_string(),
                    );
                }
                upper_addr = ((data[0] as u32) << 24) | ((data[1] as u32) << 16);
            }
            other => {
                return Err(format!("Unsupported Ford .phf record type 0x{:02X}", other));
            }
        }

        pos = end;
    }

    Ok(ParsedPhfContainer {
        header_text,
        segments,
    })
}

/// Parses Ford `.phf` binary container records after the `$` header delimiter.
pub fn parse_ford_phf_binary_records(phf: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    parse_ford_phf_container(phf).map(|c| c.segments)
}

/// Serializes physical memory segments into a valid Ford `.phf` binary record container.
pub fn serialize_ford_phf_binary_records(header: &str, segments: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(header.as_bytes());
    out.push(b'$');
    let mut cur_upper: Option<u16> = None;

    for (base_addr, payload) in segments {
        let mut off = 0usize;
        while off < payload.len() {
            let addr = base_addr.wrapping_add(off as u32);
            let upper = (addr >> 16) as u16;
            if cur_upper != Some(upper) {
                cur_upper = Some(upper);
                let rec = [0x02u8, 0x00, 0x00, 0x04, (upper >> 8) as u8, upper as u8];
                let csum = (!rec.iter().fold(0u8, |a, &b| a.wrapping_add(b))).wrapping_add(1);
                out.push(b':');
                out.extend_from_slice(&rec);
                out.push(csum);
            }
            let addr_lo = (addr & 0xFFFF) as u16;
            let max_before_64k_wrap = 0x1_0000usize - (addr_lo as usize);
            let chunk_len = (payload.len() - off).min(128).min(max_before_64k_wrap);
            out.push(b':');
            let mut sum = 0u8;
            let hdr = [
                chunk_len as u8,
                (addr_lo >> 8) as u8,
                addr_lo as u8,
                0x00u8,
            ];
            for &b in &hdr {
                sum = sum.wrapping_add(b);
                out.push(b);
            }
            for &b in &payload[off..off + chunk_len] {
                sum = sum.wrapping_add(b);
                out.push(b);
            }
            out.push((!sum).wrapping_add(1));
            off += chunk_len;
        }
    }
    out.extend_from_slice(&[b':', 0x00, 0x00, 0x00, 0x01, 0xFF]);
    out
}
