//! Read-only VAG KW1281 K-Line block codec and decoder.
//!
//! Block framing, ASCII ID, DTC (`0xFC`), and measuring-block (`0xE7`) formulas
//! studied from `j2534/kw1281test` (MIT License). Strictly read-only: no EEPROM,
//! adaptation, login, or flash-write operations are emitted.

use serde::{Deserialize, Serialize};

use crate::errors::ProtocolError;

pub const KW1281_END_MARKER: u8 = 0x03;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kw1281Block {
    pub counter: u8,
    pub title: u8,
    pub data: Vec<u8>,
}

impl Kw1281Block {
    pub fn new(counter: u8, title: u8, data: Vec<u8>) -> Self {
        Self { counter, title, data }
    }

    /// Encodes `[len, counter, title, data..., 0x03]` wire frame where `len = data.len() + 3`.
    pub fn encode(&self) -> Vec<u8> {
        let len = (self.data.len() + 3).min(255) as u8;
        let mut out = Vec::with_capacity(self.data.len() + 4);
        out.push(len);
        out.push(self.counter);
        out.push(self.title);
        out.extend_from_slice(&self.data[..usize::from(len) - 3]);
        out.push(KW1281_END_MARKER);
        out
    }

    /// Decodes a complete `[len, counter, title, data..., 0x03]` KW1281 block.
    pub fn decode(wire: &[u8]) -> Result<Self, ProtocolError> {
        if wire.len() < 4 {
            return Err(ProtocolError::InvalidFormat(
                "KW1281 block must be at least 4 bytes".to_string(),
            ));
        }
        let len = usize::from(wire[0]);
        if len < 3 {
            return Err(ProtocolError::InvalidFormat(format!(
                "KW1281 length byte {len} cannot be < 3"
            )));
        }
        if wire.len() < len + 1 {
            return Err(ProtocolError::InvalidFormat(format!(
                "KW1281 truncated frame: expected {} bytes, got {}",
                len + 1,
                wire.len()
            )));
        }
        if wire[len] != KW1281_END_MARKER {
            return Err(ProtocolError::InvalidFormat(format!(
                "KW1281 invalid end marker 0x{:02X} (expected 0x03)",
                wire[len]
            )));
        }
        Ok(Self {
            counter: wire[1],
            title: wire[2],
            data: wire[3..len].to_vec(),
        })
    }
}

/// Validates byte-by-byte bitwise complement echo (`rx == !tx`).
pub fn complement_ack(tx_byte: u8, rx_byte: u8) -> bool {
    !tx_byte == rx_byte
}

/// Returns true only for safe read-only KW1281 block titles.
pub fn is_read_only_block_title(title: u8) -> bool {
    matches!(title, 0x00 | 0x07 | 0x09 | 0x29 | 0xE7 | 0xF4 | 0xF6 | 0xFC)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kw1281DtcEntry {
    pub vag_code: u16,
    pub status: u8,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kw1281GroupReading {
    pub formula: u8,
    pub raw_a: u8,
    pub raw_b: u8,
    pub value: f64,
    pub unit: String,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kw1281DecodedSummary {
    pub counter: u8,
    pub title: u8,
    pub read_only: bool,
    pub ascii_id: Option<String>,
    pub dtcs: Vec<Kw1281DtcEntry>,
    pub readings: Vec<Kw1281GroupReading>,
}

/// Decodes a `0xF6` ASCII identification block payload cleanly.
pub fn decode_ascii_block(block: &Kw1281Block) -> Option<String> {
    if block.title != 0xF6 {
        return None;
    }
    let s: String = block
        .data
        .iter()
        .copied()
        .filter(|&b| b.is_ascii_graphic() || b == b' ')
        .map(|b| b as char)
        .collect();
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Decodes a `0xFC` VAG fault-code block (`[hi, lo, status]` 3-byte records).
pub fn decode_dtc_block(block: &Kw1281Block) -> Result<Vec<Kw1281DtcEntry>, ProtocolError> {
    if block.title != 0xFC {
        return Err(ProtocolError::InvalidFormat(format!(
            "Expected KW1281 0xFC DTC block, got 0x{:02X}",
            block.title
        )));
    }
    let mut out = Vec::new();
    for rec in block.data.as_chunks::<3>().0 {
        let code = u16::from_be_bytes([rec[0], rec[1]]);
        if code == 0xFFFF || code == 0 {
            continue;
        }
        let status = rec[2];
        out.push(Kw1281DtcEntry {
            vag_code: code,
            status,
            description: format!("VAG {code:05} (status 0x{status:02X})"),
        });
    }
    Ok(out)
}

/// Decodes a `0xE7` measuring-block group (`[formula, a, b]` 3-byte cells).
pub fn decode_measuring_block(
    block: &Kw1281Block,
) -> Result<Vec<Kw1281GroupReading>, ProtocolError> {
    if block.title != 0xE7 {
        return Err(ProtocolError::InvalidFormat(format!(
            "Expected KW1281 0xE7 group block, got 0x{:02X}",
            block.title
        )));
    }
    let mut out = Vec::new();
    for cell in block.data.as_chunks::<3>().0 {
        let formula = cell[0];
        let a = f64::from(cell[1]);
        let b = f64::from(cell[2]);
        let (value, unit): (f64, &str) = match formula {
            0x01 => (0.2 * a * b, "RPM"),
            0x02 => (0.002 * a * b, "%"),
            0x03 => (0.002 * a * b, "deg"),
            0x04 => ((b - 127.0) * 0.01 * a, "deg BTDC"),
            0x05 => (a * (b - 100.0) * 0.1, "C"),
            0x06 => (0.001 * a * b, "V"),
            0x07 => (0.01 * a * b, "km/h"),
            0x08 => (0.1 * a * b, "-"),
            0x0C => (0.001 * a * b, "Ohm"),
            0x12 => (0.04 * a * b, "mbar"),
            0x15 => (0.001 * a * b, "V"),
            _ => (a * b, "raw"),
        };
        let display = format!("{value:.2} {unit}");
        out.push(Kw1281GroupReading {
            formula,
            raw_a: cell[1],
            raw_b: cell[2],
            value,
            unit: unit.to_string(),
            display,
        });
    }
    Ok(out)
}

/// Parses raw wire bytes and decodes whichever read-only KW1281 payload type applies.
pub fn decode_kw1281_wire_summary(wire: &[u8]) -> Result<Kw1281DecodedSummary, ProtocolError> {
    let block = Kw1281Block::decode(wire)?;
    let ascii_id = decode_ascii_block(&block);
    let dtcs = if block.title == 0xFC {
        decode_dtc_block(&block)?
    } else {
        Vec::new()
    };
    let readings = if block.title == 0xE7 {
        decode_measuring_block(&block)?
    } else {
        Vec::new()
    };
    Ok(Kw1281DecodedSummary {
        counter: block.counter,
        title: block.title,
        read_only: is_read_only_block_title(block.title),
        ascii_id,
        dtcs,
        readings,
    })
}
