//! Clean-room UDS block transfer sequencer with LZSS compression and XOR framing
//! for Continental/Siemens VAG Simos, DSG DQ250/DQ381, and CAN-FD P5-UDS families.
//!
//! Pure byte-level frame synthesis and offline virtual loop validation. No I/O or
//! physical ECU bus access occurs in this module.

use crate::lzss_container::SimosLzssEngine;
use kivi_checksum::primitives::compute_crc32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimosVariant {
    Simos10,
    Simos12,
    Simos18,
    Simos19,
    Dq250Mqb,
    Toyota2GdUds,
}

impl SimosVariant {
    pub const fn seed_subfunction(self) -> u8 {
        match self {
            Self::Simos10 | Self::Simos12 | Self::Simos18 | Self::Simos19 => 0x11,
            Self::Dq250Mqb => 0x01,
            Self::Toyota2GdUds => 0x03,
        }
    }

    pub const fn compression_flag(self) -> u8 {
        match self {
            Self::Toyota2GdUds => 0x00,
            _ => 0x10,
        }
    }

    pub const fn xor_mask(self) -> &'static [u8] {
        match self {
            Self::Simos18 | Self::Simos19 => &[0xA5, 0x5A, 0x3C, 0xC3],
            Self::Simos10 | Self::Simos12 => &[0x55, 0xAA],
            Self::Dq250Mqb => &[0x5A, 0xA5],
            Self::Toyota2GdUds => &[],
        }
    }

    pub const fn block_base_address(self, block_id: u8) -> u32 {
        match self {
            Self::Simos10 | Self::Simos12 | Self::Simos18 | Self::Simos19 => {
                0x8000_0000u32.saturating_add((block_id as u32) * 0x0008_0000)
            }
            Self::Dq250Mqb => 0x8002_0000u32.saturating_add((block_id as u32) * 0x0002_0000),
            Self::Toyota2GdUds => 0x0004_0000u32.saturating_add((block_id as u32) * 0x0004_0000),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimosTransferSequence {
    pub variant: SimosVariant,
    pub block_id: u8,
    pub uncompressed_len: usize,
    pub compressed_len: usize,
    pub crc32: u32,
    pub chunk_count: usize,
    pub frames: Vec<Vec<u8>>,
}

fn apply_variant_xor(bytes: &[u8], mask: &[u8]) -> Vec<u8> {
    if mask.is_empty() {
        return bytes.to_vec();
    }
    bytes
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ mask[i % mask.len()])
        .collect()
}

/// Builds a complete clean-room UDS `0x10 0x02 -> 0x27 -> 0x34 -> 0x36* -> 0x37 -> 0x31`
/// transfer sequence for offline simulation and container validation.
pub fn build_simos_transfer_sequence(
    variant: SimosVariant,
    block_id: u8,
    payload: &[u8],
) -> Result<SimosTransferSequence, String> {
    if payload.is_empty() {
        return Err("Cannot build transfer sequence for an empty payload".to_string());
    }
    let crc32 = compute_crc32(payload);
    let encoded_stream = match variant {
        SimosVariant::Toyota2GdUds => payload.to_vec(),
        _ => {
            let compressed = SimosLzssEngine::compress(payload);
            apply_variant_xor(&compressed, variant.xor_mask())
        }
    };

    let base_addr = variant.block_base_address(block_id);
    let len_u32 = u32::try_from(encoded_stream.len())
        .map_err(|_| "Encoded block exceeds 32-bit UDS size limit".to_string())?;

    let mut frames = Vec::new();
    frames.push(vec![0x10, 0x02]);
    frames.push(vec![0x27, variant.seed_subfunction()]);

    let mut req_dl = vec![0x34, variant.compression_flag(), 0x44];
    req_dl.extend_from_slice(&base_addr.to_be_bytes());
    req_dl.extend_from_slice(&len_u32.to_be_bytes());
    frames.push(req_dl);

    const MAX_CHUNK: usize = 128;
    let mut chunk_count = 0usize;
    let mut seq: u8 = 1;
    for chunk in encoded_stream.chunks(MAX_CHUNK) {
        let mut td = Vec::with_capacity(2 + chunk.len());
        td.push(0x36);
        td.push(seq);
        td.extend_from_slice(chunk);
        frames.push(td);
        chunk_count += 1;
        seq = if seq == u8::MAX { 0 } else { seq + 1 };
    }

    frames.push(vec![0x37]);
    let mut verify = vec![0x31, 0x01, 0xFF, 0x01];
    verify.extend_from_slice(&crc32.to_be_bytes());
    frames.push(verify);

    Ok(SimosTransferSequence {
        variant,
        block_id,
        uncompressed_len: payload.len(),
        compressed_len: encoded_stream.len(),
        crc32,
        chunk_count,
        frames,
    })
}

/// Validates a generated UDS block transfer against a strict offline state machine,
/// confirming sequence counters, LZSS/XOR round-trip recovery, and IEEE CRC-32 match.
pub fn simulate_simos_virtual_session(
    variant: SimosVariant,
    block_id: u8,
    payload: &[u8],
) -> Result<usize, String> {
    let seq = build_simos_transfer_sequence(variant, block_id, payload)?;
    let mut expected_counter = 1u8;
    let mut received = Vec::with_capacity(seq.compressed_len);
    let mut saw_dl = false;
    let mut saw_exit = false;
    let mut verified_crc = false;

    for frame in &seq.frames {
        match frame.first().copied() {
            Some(0x34) if frame.len() == 11 => saw_dl = true,
            Some(0x36) if saw_dl && !saw_exit && frame.len() >= 3 => {
                if frame[1] != expected_counter {
                    return Err(format!(
                        "Block counter mismatch: expected {}, got {}",
                        expected_counter, frame[1]
                    ));
                }
                received.extend_from_slice(&frame[2..]);
                expected_counter = if expected_counter == u8::MAX {
                    0
                } else {
                    expected_counter + 1
                };
            }
            Some(0x37) if saw_dl => saw_exit = true,
            Some(0x31) if saw_exit && frame.len() == 8 => {
                let unmasked = apply_variant_xor(&received, variant.xor_mask());
                let restored = match variant {
                    SimosVariant::Toyota2GdUds => unmasked,
                    _ => SimosLzssEngine::decompress(&unmasked, payload.len())
                        .map_err(|e| format!("Virtual decompress error: {e}"))?,
                };
                if restored != payload {
                    return Err("Virtual ECU block did not match original payload".to_string());
                }
                let frame_crc = u32::from_be_bytes([frame[4], frame[5], frame[6], frame[7]]);
                if frame_crc != compute_crc32(&restored) {
                    return Err("Virtual ECU CRC-32 check failed".to_string());
                }
                verified_crc = true;
            }
            _ => {}
        }
    }

    if !verified_crc {
        return Err("Virtual session did not complete CRC-32 routine verification".to_string());
    }
    Ok(received.len())
}
