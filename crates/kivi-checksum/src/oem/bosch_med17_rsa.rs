//! Verify-only Bosch TriCore MED17/EDC17/MEVD17 RSA-1024 (`e = 3`) public signature verifier.
//!
//! Adapted under GPL-3.0-or-later from `romHEX14-community`
//! (`Med17Rsa.cpp`, `Med17Descriptor.cpp`, `Med17Keys.cpp`, Copyright (C) 2026 Cristian Tabuyo).
//!
//! Security policy: public-key verification ONLY. Never forges OEM RSA/TPROT signatures.

use super::bosch_med17_keys::MED17_PUBLIC_KEY_HEX;
use super::u32_le;
use serde::{Deserialize, Serialize};

const K_MOD_WORDS: usize = 32;
const K_REM_WORDS: usize = K_MOD_WORDS + 1;
const K_HEADER_PREFIX: usize = 0x40;
const K_SIGNATURE_SIZE: usize = 0x80;
const K_SIGNATURE_TRAILER: usize = 0x84;
const K_MAX_DESCRIPTORS: usize = 32;

const HEADER_MAGIC_0: u32 = 0xFADE_CAFE;
const HEADER_MAGIC_1: u32 = 0xCAFE_AFFE;
const TRAILER_MAGIC: u32 = 0xDEAD_BEEF;

type Modulus = [u32; K_MOD_WORDS];
type Remainder = [u32; K_REM_WORDS];
type Product = [u32; K_MOD_WORDS * 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Med17RsaBlockStatus {
    Valid,
    InvalidDigest,
    UnknownKeyOrPadding,
    BlankUnprogrammed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Med17RsaBlockReport {
    pub block_type: u16,
    pub block_subtype: u16,
    pub header_offset: usize,
    pub trailer_offset: usize,
    pub crc_start: usize,
    pub crc_end_incl: usize,
    pub signature_offset: usize,
    pub key_index: Option<u16>,
    pub status: Med17RsaBlockStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Med17RsaSummary {
    pub total_signed_blocks: usize,
    pub valid_blocks: usize,
    pub invalid_digest_blocks: usize,
    pub unknown_key_blocks: usize,
    pub blank_blocks: usize,
    pub key_indices: Vec<u16>,
    pub blocks: Vec<Med17RsaBlockReport>,
}

impl Med17RsaSummary {
    pub fn format_advisory_note(&self) -> Option<String> {
        if self.blocks.is_empty() {
            return None;
        }
        let keys_desc = if self.key_indices.is_empty() {
            "none matched".to_string()
        } else {
            self.key_indices
                .iter()
                .map(|k| format!("#{k}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if self.total_signed_blocks == 0 {
            return Some(format!(
                "RSA-1024 (e=3): {} descriptor block(s) unprogrammed (0xAFAFAFAF).",
                self.blank_blocks
            ));
        }
        if self.invalid_digest_blocks > 0 {
            let bad_offs: Vec<String> = self
                .blocks
                .iter()
                .filter(|b| b.status == Med17RsaBlockStatus::InvalidDigest)
                .map(|b| format!("@0x{:X}", b.header_offset))
                .collect();
            return Some(format!(
                "RSA-1024 (e=3) Key {keys_desc}: {}/{} VALID, {} INVALID DIGEST ({}) — modified block(s) require flasher RSA bypass/unlock.",
                self.valid_blocks,
                self.total_signed_blocks,
                self.invalid_digest_blocks,
                bad_offs.join(", ")
            ));
        }
        if self.valid_blocks == self.total_signed_blocks {
            Some(format!(
                "RSA-1024 (e=3) Key {keys_desc}: {}/{} VALID OEM digital signature(s).",
                self.valid_blocks, self.total_signed_blocks
            ))
        } else {
            Some(format!(
                "RSA-1024 (e=3) Key {keys_desc}: {}/{} VALID, {} unknown-key signature block(s).",
                self.valid_blocks, self.total_signed_blocks, self.unknown_key_blocks
            ))
        }
    }
}

fn decode_hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

/// Parses one of the 140 public 1024-bit RSA moduli (little-endian hex) by `key_index`.
pub fn parse_med17_public_key_le(key_index: usize) -> Option<[u8; 128]> {
    let hex_str = MED17_PUBLIC_KEY_HEX.get(key_index)?;
    let bytes = hex_str.as_bytes();
    if bytes.len() != 256 {
        return None;
    }
    let mut out = [0u8; 128];
    for (i, dst) in out.iter_mut().enumerate() {
        *dst = (decode_hex_nibble(bytes[2 * i]) << 4) | decode_hex_nibble(bytes[2 * i + 1]);
    }
    Some(out)
}

fn import_le_modulus(bytes: &[u8; 128]) -> Modulus {
    let mut out = [0u32; K_MOD_WORDS];
    for (i, &b) in bytes.iter().enumerate() {
        out[i / 4] |= (b as u32) << ((i % 4) * 8);
    }
    out
}

fn import_be_signature(bytes: &[u8]) -> Modulus {
    let mut out = [0u32; K_MOD_WORDS];
    for (i, &b) in bytes.iter().take(128).enumerate() {
        let rev = 127 - i;
        out[rev / 4] |= (b as u32) << ((rev % 4) * 8);
    }
    out
}

fn export_be_128(value: &Modulus) -> [u8; 128] {
    let mut out = [0u8; 128];
    for (i, dst) in out.iter_mut().enumerate() {
        let rev = 127 - i;
        *dst = (value[rev / 4] >> ((rev % 4) * 8)) as u8;
    }
    out
}

fn cmp_rem(lhs: &Remainder, rhs: &Modulus) -> std::cmp::Ordering {
    if lhs[K_MOD_WORDS] != 0 {
        return std::cmp::Ordering::Greater;
    }
    for i in (0..K_MOD_WORDS).rev() {
        match lhs[i].cmp(&rhs[i]) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

fn sub_rem(lhs: &mut Remainder, rhs: &Modulus) {
    let mut borrow = 0u64;
    for i in 0..K_MOD_WORDS {
        let subtrahend = rhs[i] as u64 + borrow;
        let cur = lhs[i] as u64;
        lhs[i] = cur.wrapping_sub(subtrahend) as u32;
        borrow = u64::from(cur < subtrahend);
    }
    lhs[K_MOD_WORDS] = (lhs[K_MOD_WORDS] as u64).wrapping_sub(borrow) as u32;
}

fn reduce_words(numerator: &[u32], modulus: &Modulus) -> Modulus {
    let mut rem = [0u32; K_REM_WORDS];
    for &word in numerator.iter().rev() {
        for bit in (0..32).rev() {
            let mut carry = (word >> bit) & 1;
            for r in rem.iter_mut() {
                let next_carry = *r >> 31;
                *r = (*r << 1) | carry;
                carry = next_carry;
            }
            if cmp_rem(&rem, modulus) != std::cmp::Ordering::Less {
                sub_rem(&mut rem, modulus);
            }
        }
    }
    let mut out = [0u32; K_MOD_WORDS];
    out.copy_from_slice(&rem[..K_MOD_WORDS]);
    out
}

fn mul_mod(lhs: &Modulus, rhs: &Modulus, modulus: &Modulus) -> Modulus {
    let mut prod: Product = [0u32; K_MOD_WORDS * 2];
    for i in 0..K_MOD_WORDS {
        let mut carry = 0u64;
        for j in 0..K_MOD_WORDS {
            let acc = prod[i + j] as u64 + (lhs[i] as u64) * (rhs[j] as u64) + carry;
            prod[i + j] = acc as u32;
            carry = acc >> 32;
        }
        let mut k = i + K_MOD_WORDS;
        while carry != 0 && k < prod.len() {
            let acc = prod[k] as u64 + carry;
            prod[k] = acc as u32;
            carry = acc >> 32;
            k += 1;
        }
    }
    reduce_words(&prod, modulus)
}

/// Decodes a 128-byte big-endian RSA signature block using `sig^3 mod modulus` and validates
/// Bosch MED17 padding (`00 01 [FF x 8] 00 <20-byte digest> ...`).
pub fn decode_rsa_e3_padding_ok(signature_128: &[u8], modulus_le_128: &[u8; 128]) -> Option<[u8; 20]> {
    if signature_128.len() != 128 {
        return None;
    }
    let modulus = import_le_modulus(modulus_le_128);
    if modulus.iter().all(|&w| w == 0) {
        return None;
    }
    let sig = reduce_words(&import_be_signature(signature_128), &modulus);
    let sq = mul_mod(&sig, &sig, &modulus);
    let cubed = mul_mod(&sq, &sig, &modulus);
    let decoded = export_be_128(&cubed);

    if decoded[0] != 0x00 || decoded[1] != 0x01 || !decoded[2..10].iter().all(|&b| b == 0xFF) || decoded[10] != 0x00 {
        return None;
    }
    let mut digest = [0u8; 20];
    digest.copy_from_slice(&decoded[11..31]);
    Some(digest)
}

// ---------------------------------------------------------------------------
// RIPEMD-160 (exact match to Bosch MED17 `calculateDescriptorSha1`)
// ---------------------------------------------------------------------------

const ZL: [usize; 80] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5, 2, 14, 11, 8, 3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4, 13, 3, 7, 15, 14, 5, 6, 2, 4, 0, 5, 9, 7, 12, 2, 10, 14, 1, 3, 8, 11, 6, 15, 13,
];
const ZR: [usize; 80] = [
    5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12, 4, 9, 1, 2, 15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5, 12, 2, 13, 9, 7, 10, 14, 12, 15, 10, 4, 1, 5, 8, 7, 6, 2, 13, 14, 0, 3, 9, 11,
];
const SL: [u32; 80] = [
    11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15, 9, 11, 7, 13, 12, 11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14, 15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12, 9, 15, 5, 11, 6, 8, 13, 12, 5, 12, 13, 14, 11, 8, 5, 6,
];
const SR: [u32; 80] = [
    8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12, 7, 6, 15, 13, 11, 9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14, 6, 14, 6, 9, 12, 9, 12, 5, 15, 8, 8, 5, 12, 9, 12, 5, 14, 6, 8, 13, 6, 5, 15, 13, 11, 11,
];

fn rmd_f(round: usize, x: u32, y: u32, z: u32) -> u32 {
    match round {
        0..=15 => x ^ y ^ z,
        16..=31 => (x & y) | (!x & z),
        32..=47 => (x | !y) ^ z,
        48..=63 => (x & z) | (y & !z),
        _ => x ^ (y | !z),
    }
}

fn rmd_kl(round: usize) -> u32 {
    match round {
        0..=15 => 0x0000_0000,
        16..=31 => 0x5A82_7999,
        32..=47 => 0x6ED9_EBA1,
        48..=63 => 0x8F1B_BCDC,
        _ => 0xA953_FD4E,
    }
}

fn rmd_kr(round: usize) -> u32 {
    match round {
        0..=15 => 0x50A2_8BE6,
        16..=31 => 0x5C4D_D124,
        32..=47 => 0x6D70_3EF3,
        48..=63 => 0x7A6D_76E9,
        _ => 0x0000_0000,
    }
}

fn ripemd160_compress(state: &mut [u32; 5], x: &[u32; 16]) {
    let [mut al, mut bl, mut cl, mut dl, mut el] = *state;
    let [mut ar, mut br, mut cr, mut dr, mut er] = *state;

    for r in 0..80 {
        let tl = al
            .wrapping_add(rmd_f(r, bl, cl, dl))
            .wrapping_add(x[ZL[r]])
            .wrapping_add(rmd_kl(r))
            .rotate_left(SL[r])
            .wrapping_add(el);
        al = el;
        el = dl;
        dl = cl.rotate_left(10);
        cl = bl;
        bl = tl;

        let tr = ar
            .wrapping_add(rmd_f(79 - r, br, cr, dr))
            .wrapping_add(x[ZR[r]])
            .wrapping_add(rmd_kr(r))
            .rotate_left(SR[r])
            .wrapping_add(er);
        ar = er;
        er = dr;
        dr = cr.rotate_left(10);
        cr = br;
        br = tr;
    }

    let t = state[1].wrapping_add(cl).wrapping_add(dr);
    state[1] = state[2].wrapping_add(dl).wrapping_add(er);
    state[2] = state[3].wrapping_add(el).wrapping_add(ar);
    state[3] = state[4].wrapping_add(al).wrapping_add(br);
    state[4] = state[0].wrapping_add(bl).wrapping_add(cr);
    state[0] = t;
}

/// Computes Bosch MED17/EDC17 descriptor digest (`RIPEMD-160` over `slice`).
pub fn calculate_med17_descriptor_digest(slice: &[u8]) -> [u8; 20] {
    let mut state = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let total_len = slice.len();
    let mut offset = 0usize;
    let mut remaining = total_len;
    while remaining >= 64 {
        let mut block = [0u32; 16];
        for (i, w) in block.iter_mut().enumerate() {
            *w = u32_le(slice, offset + i * 4);
        }
        ripemd160_compress(&mut state, &block);
        offset += 64;
        remaining -= 64;
    }
    let mut final_block = [0u32; 16];
    for idx in 0..remaining {
        final_block[idx / 4] ^= (slice[offset + idx] as u32) << ((idx % 4) * 8);
    }
    final_block[(total_len / 4) & 0xF] ^= 1u32 << ((total_len % 4) * 8 + 7);
    if remaining > 55 {
        ripemd160_compress(&mut state, &final_block);
        final_block = [0u32; 16];
    }
    let bit_len = (total_len as u64) * 8;
    final_block[14] = bit_len as u32;
    final_block[15] = (bit_len >> 32) as u32;
    ripemd160_compress(&mut state, &final_block);

    let mut digest = [0u8; 20];
    for (i, w) in state.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    digest
}

/// Verifies RSA-1024 (`e=3`) digital signatures on every Bosch `FADECAFE`/`CAFEAFFE`/`DEADBEEF` block in `rom`.
pub fn verify_med17_rsa_blocks(rom: &[u8]) -> Med17RsaSummary {
    let mut blocks = Vec::new();
    let size = rom.len();
    if size < K_HEADER_PREFIX + 8 {
        return Med17RsaSummary {
            total_signed_blocks: 0,
            valid_blocks: 0,
            invalid_digest_blocks: 0,
            unknown_key_blocks: 0,
            blank_blocks: 0,
            key_indices: Vec::new(),
            blocks,
        };
    }

    let mut hint_key: Option<usize> = None;
    let mut key_indices: Vec<u16> = Vec::new();

    for marker_offset in (K_HEADER_PREFIX..=size.saturating_sub(8)).step_by(1) {
        if (marker_offset & 0xFF) != 0x40
            || u32_le(rom, marker_offset) != HEADER_MAGIC_0
            || u32_le(rom, marker_offset + 4) != HEADER_MAGIC_1
        {
            continue;
        }
        let header_offset = marker_offset - K_HEADER_PREFIX;
        let block_type = u16::from_le_bytes([rom[header_offset], rom[header_offset + 1]]);
        let block_subtype = u16::from_le_bytes([rom[header_offset + 2], rom[header_offset + 3]]);
        if block_type > 0xF1 || block_subtype >= 0xF1 {
            continue;
        }

        let cand64 = (u32_le(rom, header_offset + 4) as u64) + (marker_offset as u64);
        let mut trailer_offset = if cand64 + 4 > size as u64 {
            size.saturating_sub(4)
        } else {
            cand64 as usize
        };
        while trailer_offset > marker_offset
            && trailer_offset + 4 <= size
            && u32_le(rom, trailer_offset) != TRAILER_MAGIC
        {
            trailer_offset -= 1;
        }
        if trailer_offset <= marker_offset
            || trailer_offset + 4 > size
            || u32_le(rom, trailer_offset) != TRAILER_MAGIC
        {
            continue;
        }

        let header_address = u32_le(rom, header_offset + 0x0C);
        let trailer_u32 = u32::try_from(trailer_offset).unwrap_or(u32::MAX);
        if header_address < trailer_u32 {
            continue;
        }
        let bias = header_address - trailer_u32;
        let raw_s = u32_le(rom, header_offset + 0x38);
        let raw_e = u32_le(rom, header_offset + 0x3C);
        let Some(min_end) = bias.checked_add(K_SIGNATURE_TRAILER as u32) else {
            continue;
        };
        if raw_s < bias || raw_e < min_end {
            continue;
        }
        let crc_start = (raw_s - bias) as usize;
        let crc_end_excl_sig = (raw_e - bias) as usize;
        let crc_end_incl = crc_end_excl_sig - K_SIGNATURE_TRAILER;
        let sig_offset = crc_end_excl_sig - (K_SIGNATURE_TRAILER - 1);
        if crc_start > crc_end_incl
            || sig_offset > size
            || size - sig_offset < K_SIGNATURE_SIZE
            || crc_end_incl >= size
        {
            continue;
        }

        let sig_slice = &rom[sig_offset..sig_offset + K_SIGNATURE_SIZE];
        let is_blank = (0..32)
            .all(|w| matches!(u32_le(sig_slice, w * 4), 0xAFAF_AFAF | 0xFFFF_FFFF));
        if is_blank {
            blocks.push(Med17RsaBlockReport {
                block_type,
                block_subtype,
                header_offset,
                trailer_offset,
                crc_start,
                crc_end_incl,
                signature_offset: sig_offset,
                key_index: None,
                status: Med17RsaBlockStatus::BlankUnprogrammed,
            });
            continue;
        }

        let digest = calculate_med17_descriptor_digest(&rom[crc_start..=crc_end_incl]);
        let mut matched_key: Option<u16> = None;
        let mut matched_digest = false;

        let search_order: Vec<usize> = match hint_key {
            Some(hk) => std::iter::once(hk)
                .chain((0..MED17_PUBLIC_KEY_HEX.len()).filter(move |&i| i != hk))
                .collect(),
            None => (0..MED17_PUBLIC_KEY_HEX.len()).collect(),
        };

        for ki in search_order {
            if let Some(modulus_le) = parse_med17_public_key_le(ki) {
                if let Some(embedded) = decode_rsa_e3_padding_ok(sig_slice, &modulus_le) {
                    matched_key = Some(ki as u16);
                    hint_key = Some(ki);
                    matched_digest = embedded == digest;
                    break;
                }
            }
        }

        let status = match (matched_key, matched_digest) {
            (Some(k), true) => {
                if !key_indices.contains(&k) {
                    key_indices.push(k);
                }
                Med17RsaBlockStatus::Valid
            }
            (Some(k), false) => {
                if !key_indices.contains(&k) {
                    key_indices.push(k);
                }
                Med17RsaBlockStatus::InvalidDigest
            }
            (None, _) => Med17RsaBlockStatus::UnknownKeyOrPadding,
        };

        blocks.push(Med17RsaBlockReport {
            block_type,
            block_subtype,
            header_offset,
            trailer_offset,
            crc_start,
            crc_end_incl,
            signature_offset: sig_offset,
            key_index: matched_key,
            status,
        });
        if blocks.len() >= K_MAX_DESCRIPTORS {
            break;
        }
    }

    let valid_blocks = blocks.iter().filter(|b| b.status == Med17RsaBlockStatus::Valid).count();
    let invalid_digest_blocks = blocks.iter().filter(|b| b.status == Med17RsaBlockStatus::InvalidDigest).count();
    let unknown_key_blocks = blocks.iter().filter(|b| b.status == Med17RsaBlockStatus::UnknownKeyOrPadding).count();
    let blank_blocks = blocks.iter().filter(|b| b.status == Med17RsaBlockStatus::BlankUnprogrammed).count();
    let total_signed_blocks = valid_blocks + invalid_digest_blocks + unknown_key_blocks;

    Med17RsaSummary {
        total_signed_blocks,
        valid_blocks,
        invalid_digest_blocks,
        unknown_key_blocks,
        blank_blocks,
        key_indices,
        blocks,
    }
}
