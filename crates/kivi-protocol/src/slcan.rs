//! Lawicel SLCAN ASCII serial CAN framing codec and incremental stream parser.
//!
//! Command and frame syntax studied from `j2534/gocan` (`adapters/slcan/slcan.go`),
//! licensed under the MIT License.

use serde::{Deserialize, Serialize};

use crate::errors::ProtocolError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlcanBitrate {
    Kbps10,
    Kbps20,
    Kbps50,
    Kbps100,
    Kbps125,
    Kbps250,
    Kbps500,
    Kbps800,
    Mbps1,
}

impl SlcanBitrate {
    pub fn code(self) -> &'static str {
        match self {
            Self::Kbps10 => "S0",
            Self::Kbps20 => "S1",
            Self::Kbps50 => "S2",
            Self::Kbps100 => "S3",
            Self::Kbps125 => "S4",
            Self::Kbps250 => "S5",
            Self::Kbps500 => "S6",
            Self::Kbps800 => "S7",
            Self::Mbps1 => "S8",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlcanFrame {
    pub extended: bool,
    pub rtr: bool,
    pub id: u32,
    pub data: Vec<u8>,
    pub timestamp_ms: Option<u16>,
}

impl SlcanFrame {
    pub fn standard(id: u32, data: &[u8]) -> Result<Self, ProtocolError> {
        if id > 0x7FF {
            return Err(ProtocolError::InvalidFormat(format!(
                "11-bit CAN ID 0x{id:X} exceeds 0x7FF"
            )));
        }
        if data.len() > 8 {
            return Err(ProtocolError::InvalidFormat(
                "Classic CAN payload length cannot exceed 8 bytes".to_string(),
            ));
        }
        Ok(Self {
            extended: false,
            rtr: false,
            id,
            data: data.to_vec(),
            timestamp_ms: None,
        })
    }

    pub fn extended(id: u32, data: &[u8]) -> Result<Self, ProtocolError> {
        if id > 0x1FFF_FFFF {
            return Err(ProtocolError::InvalidFormat(format!(
                "29-bit CAN ID 0x{id:X} exceeds 0x1FFFFFFF"
            )));
        }
        if data.len() > 8 {
            return Err(ProtocolError::InvalidFormat(
                "Classic CAN payload length cannot exceed 8 bytes".to_string(),
            ));
        }
        Ok(Self {
            extended: true,
            rtr: false,
            id,
            data: data.to_vec(),
            timestamp_ms: None,
        })
    }

    /// Encodes frame in Lawicel wire syntax (`t iiil dd..\r` or `T iiiiiiiil dd..\r`).
    pub fn encode(&self) -> String {
        let mut out = String::new();
        let dlc = self.data.len().min(8);
        match (self.extended, self.rtr) {
            (false, false) => out.push_str(&format!("t{:03X}{dlc}", self.id & 0x7FF)),
            (false, true) => out.push_str(&format!("r{:03X}{dlc}", self.id & 0x7FF)),
            (true, false) => out.push_str(&format!("T{:08X}{dlc}", self.id & 0x1FFF_FFFF)),
            (true, true) => out.push_str(&format!("R{:08X}{dlc}", self.id & 0x1FFF_FFFF)),
        }
        if !self.rtr {
            for b in &self.data[..dlc] {
                out.push_str(&format!("{b:02X}"));
            }
        }
        out.push('\r');
        out
    }

    /// Parses one `\r`-trimmed SLCAN CAN line (`t`/`T`/`r`/`R`).
    pub fn parse_line(line: &str) -> Result<Self, ProtocolError> {
        let t = line.trim();
        let Some(tag) = t.chars().next() else {
            return Err(ProtocolError::InvalidFormat("Empty SLCAN line".to_string()));
        };
        let (extended, rtr, id_hex_len) = match tag {
            't' => (false, false, 3usize),
            'r' => (false, true, 3usize),
            'T' => (true, false, 8usize),
            'R' => (true, true, 8usize),
            other => {
                return Err(ProtocolError::InvalidFormat(format!(
                    "Unsupported SLCAN frame tag '{other}'"
                )));
            }
        };
        let rest = &t[1..];
        if rest.len() < id_hex_len + 1 {
            return Err(ProtocolError::InvalidFormat(format!(
                "SLCAN frame '{t}' too short for ID and DLC"
            )));
        }
        let id = u32::from_str_radix(&rest[..id_hex_len], 16).map_err(|e| {
            ProtocolError::InvalidFormat(format!("SLCAN invalid CAN ID in '{t}': {e}"))
        })?;
        let dlc = u8::from_str_radix(&rest[id_hex_len..id_hex_len + 1], 16).map_err(|e| {
            ProtocolError::InvalidFormat(format!("SLCAN invalid DLC in '{t}': {e}"))
        })? as usize;
        if dlc > 8 {
            return Err(ProtocolError::InvalidFormat(format!(
                "SLCAN DLC {dlc} exceeds 8 bytes"
            )));
        }
        let payload_and_ts = &rest[id_hex_len + 1..];
        let data_hex_len = if rtr { 0 } else { dlc * 2 };
        if payload_and_ts.len() < data_hex_len {
            return Err(ProtocolError::InvalidFormat(format!(
                "SLCAN frame '{t}' missing payload bytes for DLC {dlc}"
            )));
        }
        let mut data = Vec::with_capacity(if rtr { 0 } else { dlc });
        if !rtr {
            for i in 0..dlc {
                let b = u8::from_str_radix(&payload_and_ts[i * 2..i * 2 + 2], 16).map_err(|e| {
                    ProtocolError::InvalidFormat(format!("SLCAN bad data byte in '{t}': {e}"))
                })?;
                data.push(b);
            }
        }
        let ts_str = &payload_and_ts[data_hex_len..];
        let timestamp_ms = if ts_str.len() == 4 {
            u16::from_str_radix(ts_str, 16).ok()
        } else {
            None
        };
        Ok(Self {
            extended,
            rtr,
            id,
            data,
            timestamp_ms,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlcanCommand {
    SetBitrate(SlcanBitrate),
    Open,
    ListenOnly,
    Close,
    Version,
    Serial,
    SendFrame(SlcanFrame),
}

impl SlcanCommand {
    pub fn encode(&self) -> String {
        match self {
            Self::SetBitrate(b) => format!("{}\r", b.code()),
            Self::Open => "O\r".to_string(),
            Self::ListenOnly => "L\r".to_string(),
            Self::Close => "C\r".to_string(),
            Self::Version => "V\r".to_string(),
            Self::Serial => "N\r".to_string(),
            Self::SendFrame(f) => f.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlcanReply {
    Frame(SlcanFrame),
    TxAck,
    BellError,
    Text(String),
}

/// Stateful byte-stream splitter for Lawicel serial adapters (`\r` and `0x07` BELL delimiters).
#[derive(Debug, Default)]
pub struct SlcanStreamParser {
    buf: String,
}

impl SlcanStreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) -> Vec<SlcanReply> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == 0x07 {
                self.buf.clear();
                out.push(SlcanReply::BellError);
            } else if b == b'\r' || b == b'\n' {
                let line = self.buf.trim().to_string();
                self.buf.clear();
                if line.is_empty() {
                    continue;
                }
                if line == "z" || line == "Z" {
                    out.push(SlcanReply::TxAck);
                } else if line.starts_with(['t', 'T', 'r', 'R']) {
                    match SlcanFrame::parse_line(&line) {
                        Ok(frame) => out.push(SlcanReply::Frame(frame)),
                        Err(_) => out.push(SlcanReply::Text(line)),
                    }
                } else {
                    out.push(SlcanReply::Text(line));
                }
            } else if b.is_ascii() {
                self.buf.push(b as char);
            }
        }
        out
    }
}
