//! Honda HDS `.rwd` calibration container header parser and honest encrypted-payload diagnostic.
//!
//! Honda `.rwd` files carry cleartext TLV headers with applicable ECU software part numbers,
//! container revision flags, and encrypted/compressed flash payload blobs requiring vehicle-specific
//! HDS/K.RWD seed keys. This module parses cleartext metadata deterministically without fabricating
//! unverified binary firmware bytes.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HondaRwdPayloadStatus {
    EncryptedUnsupported {
        payload_offset: usize,
        payload_len: usize,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HondaRwdSummary {
    pub magic_header: Vec<u8>,
    pub part_numbers: Vec<String>,
    pub primary_part_number: Option<String>,
    pub payload_status: HondaRwdPayloadStatus,
}

fn is_honda_pn_ascii(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-'
}

/// Parses a Honda HDS `.rwd` file header and extracts software part numbers alongside an
/// explicit encrypted-payload diagnostic.
pub fn parse_honda_rwd_summary(data: &[u8]) -> Result<HondaRwdSummary, String> {
    // Observed corpus `.rwd` magic prefixes: `5A 0D 0A 01` or `58 0D 0A 01` (line terminator + TLV flags)
    if data.len() < 32
        || !(data.starts_with(b"Z\r\n\x01") || data.starts_with(b"X\r\n\x01"))
    {
        return Err("Invalid Honda .rwd container header (expected 'Z\\r\\n\\x01' or 'X\\r\\n\\x01')".to_string());
    }

    let scan_end = data.len().min(4096);
    let mut part_numbers = Vec::new();
    let mut i = 8usize;
    let mut last_pn_end = 8usize;
    while i < scan_end {
        if data[i] == 0x10 && i + 1 < scan_end && is_honda_pn_ascii(data[i + 1]) {
            let mut j = i + 1;
            while j < scan_end && is_honda_pn_ascii(data[j]) {
                j += 1;
            }
            if j - (i + 1) >= 10 {
                let pn = String::from_utf8_lossy(&data[i + 1..j]).to_string();
                if pn.contains('-') && !part_numbers.contains(&pn) {
                    part_numbers.push(pn);
                }
                last_pn_end = j;
                i = j;
                continue;
            }
        }
        i += 1;
    }

    if part_numbers.is_empty() {
        return Err("Honda .rwd TLV header contains no readable ECU part numbers".to_string());
    }

    let primary_part_number = part_numbers.last().cloned();
    let payload_offset = last_pn_end.min(data.len());
    let payload_len = data.len().saturating_sub(payload_offset);

    Ok(HondaRwdSummary {
        magic_header: data[..8].to_vec(),
        part_numbers,
        primary_part_number,
        payload_status: HondaRwdPayloadStatus::EncryptedUnsupported {
            payload_offset,
            payload_len,
            reason: "Honda HDS .rwd payload cipher requires vehicle-specific K.RWD key material; cleartext TLV metadata extracted without fabricated ROM bytes.".to_string(),
        },
    })
}
