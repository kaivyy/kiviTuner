/// 1. Continental Simos 8 / 12 / 18 Dual Checksum (`CRC32-MPEG2` + `ECM3` 64-Bit) & Counter-XOR.
pub struct SimosChecksumAndCrypto;

impl SimosChecksumAndCrypto {
    /// Non-reflected `CRC32` (`poly = 0x04C11DB7`, `init = 0x0`, `xor_out = 0x0`) used by Simos 18.
    pub fn crc32_vw_mpeg2(data: &[u8], init_crc: u32) -> u32 {
        kivi_checksum::primitives::crc32_mpeg2(data, init_crc)
    }

    /// Simos Counter-XOR stream transformation (`simos_xor.py`): `out[i] = data[i] ^ (i as u8)`.
    pub fn simos_counter_xor(data: &[u8]) -> Vec<u8> {
        kivi_checksum::oem::simos_vag_dsg::simos_counter_xor(data)
    }

    /// Validates and fixes the Simos block `CRC32` table at `header_offset` (`0x300` standard or `0x340` `CBOOT_TEMP`).
    pub fn validate_and_fix_simos_block_crc32(
        block_data: &mut [u8],
        base_address: u32,
        is_cboot_temp: bool,
    ) -> Result<(u32, u32, bool), String> {
        kivi_checksum::oem::simos_vag_dsg::simos_block_crc32_header(
            block_data,
            base_address,
            is_cboot_temp,
        )
    }

    /// Validates and fixes the Simos `ECM3` 64-Bit Runtime Monitor Checksum (`CAL + 0x400`)
    /// by summing 32-bit LE words across `CAL` and `ASW1` region pairs into a `u64` accumulator.
    pub fn validate_and_fix_simos_ecm3_64bit(
        cal_data: &mut [u8],
        cal_base_address: u32,
        cal_regions: &[(u32, u32)],
        asw1_base_sum: u64,
    ) -> Result<(u64, u64, bool), String> {
        kivi_checksum::oem::simos_vag_dsg::simos_ecm3_64bit(
            cal_data,
            cal_base_address,
            cal_regions,
            asw1_base_sum,
        )
    }
}


/// 2. VAG DSG (`DQ250 MQB` Progressive S-Box Cipher, `DSG JAMCRC`, & `DQ381` Block Checksum).
pub struct DsgMechatronicCryptoAndChecksum;

impl DsgMechatronicCryptoAndChecksum {
    /// Exact 256-byte substitution table extracted from `DQ250_MQB_0D9300012L_4516` (`0x8001053C`).
    pub const MQB_DSG_SBOX: [u8; 256] = kivi_checksum::oem::simos_vag_dsg::MQB_DSG_SBOX;

    /// Decrypts a `DQ250 MQB` payload using the progressive substitution cipher (`0x800164AC`).
    pub fn dq250_decrypt(data: &[u8]) -> Vec<u8> {
        kivi_checksum::oem::simos_vag_dsg::dq250_decrypt(data)
    }

    /// Encrypts a `DQ250 MQB` payload using the inverse progressive substitution cipher.
    pub fn dq250_encrypt(data: &[u8]) -> Vec<u8> {
        kivi_checksum::oem::simos_vag_dsg::dq250_encrypt(data)
    }

    /// Standard IEEE 802.3 reflected `CRC32`.
    pub fn crc32_ieee(data: &[u8]) -> u32 {
        kivi_checksum::primitives::compute_crc32(data)
    }

    /// Validates and fixes the `DSG JAMCRC` (`0xFFFF_FFFF - crc32_ieee(data[..len-4])`) stored as LE `u32` at `len - 4`.
    pub fn validate_and_fix_dsg_jamcrc(data: &mut [u8]) -> Result<(u32, u32, bool), String> {
        kivi_checksum::oem::simos_vag_dsg::validate_and_fix_dsg_jamcrc(data)
    }

    /// Validates and fixes the `DQ381` block checksum: Big-Endian IEEE `CRC32` stored at `0x44`
    /// over `[u32_be(0x38) - base_address ..= u32_be(0x3C) - base_address]`.
    pub fn validate_and_fix_dq381_block_crc32(
        data: &mut [u8],
        base_address: u32,
    ) -> Result<(u32, u32, bool), String> {
        kivi_checksum::oem::simos_vag_dsg::verify_and_fix_dq381_block(data, base_address)
    }
}


/// 4. Bosch ME7.x Complete 3-Layer Checksum Suite (`MainChecksum`, `MultipointChecksum`, & `RollingChecksum`).
pub struct BoschMe7ChecksumSuite;

impl BoschMe7ChecksumSuite {
    /// Layer 1 (`MainChecksum.cs`): Sums 16-bit LE words across `address_ranges` and stores `[sum_u32_le, (!sum)_u32_le]`.
    pub fn validate_and_fix_me7_main_checksum(
        rom: &mut [u8],
        address_ranges: &[(usize, usize)],
        checksum_offset: usize,
    ) -> Result<(u32, u32, bool), String> {
        if checksum_offset.checked_add(8).is_none_or(|e| e > rom.len()) {
            return Err("ME7 main checksum offset out of bounds".to_string());
        }
        let mut sum: u32 = 0;
        for &(start, end) in address_ranges {
            if end > rom.len() || start >= end || (end - start) % 2 != 0 {
                return Err("ME7 main checksum range invalid".to_string());
            }
            for chunk in rom[start..end].chunks_exact(2) {
                sum = sum.wrapping_add(u16::from_le_bytes([chunk[0], chunk[1]]) as u32);
            }
        }
        let inv_sum = !sum;
        let stored_sum = u32::from_le_bytes([
            rom[checksum_offset],
            rom[checksum_offset + 1],
            rom[checksum_offset + 2],
            rom[checksum_offset + 3],
        ]);
        let stored_inv = u32::from_le_bytes([
            rom[checksum_offset + 4],
            rom[checksum_offset + 5],
            rom[checksum_offset + 6],
            rom[checksum_offset + 7],
        ]);
        let valid = stored_sum == sum && stored_inv == inv_sum;
        if !valid {
            rom[checksum_offset..checksum_offset + 4].copy_from_slice(&sum.to_le_bytes());
            rom[checksum_offset + 4..checksum_offset + 8].copy_from_slice(&inv_sum.to_le_bytes());
        }
        Ok((stored_sum, sum, valid))
    }

    /// Layer 2 (`MultipointChecksum.cs`): Processes 16-byte descriptor entries `[start_u32_le, end_u32_le, cks_u32_le, inv_cks_u32_le]`.
    pub fn validate_and_fix_me7_multipoint_descriptors(
        rom: &mut [u8],
        base_address: u32,
        descriptor_table_offset: usize,
        num_descriptors: usize,
    ) -> Result<usize, String> {
        if num_descriptors
            .checked_mul(16)
            .and_then(|bytes| descriptor_table_offset.checked_add(bytes))
            .is_none_or(|end| end > rom.len())
        {
            return Err("ME7 multipoint descriptor table out of bounds".to_string());
        }
        let mut fixed_count = 0usize;
        for i in 0..num_descriptors {
            let desc_off = descriptor_table_offset + i * 16;
            let start_abs = u32::from_le_bytes([
                rom[desc_off],
                rom[desc_off + 1],
                rom[desc_off + 2],
                rom[desc_off + 3],
            ]);
            let end_abs = u32::from_le_bytes([
                rom[desc_off + 4],
                rom[desc_off + 5],
                rom[desc_off + 6],
                rom[desc_off + 7],
            ]);
            if start_abs == 0xFFFF_FFFF && end_abs == 0xFFFF_FFFF {
                break;
            }
            if start_abs < base_address || end_abs < start_abs {
                continue;
            }
            let s_rel = (start_abs - base_address) as usize;
            let e_rel = usize::try_from((end_abs as u64 - base_address as u64) + 1)
                .map_err(|_| "ME7 multipoint descriptor range overflows platform address space".to_string())?;
            if e_rel > rom.len() || (e_rel - s_rel) % 2 != 0 {
                continue;
            }
            let mut sum: u32 = 0;
            for chunk in rom[s_rel..e_rel].chunks_exact(2) {
                sum = sum.wrapping_add(u16::from_le_bytes([chunk[0], chunk[1]]) as u32);
            }
            let inv_sum = !sum;
            let stored_sum = u32::from_le_bytes([
                rom[desc_off + 8],
                rom[desc_off + 9],
                rom[desc_off + 10],
                rom[desc_off + 11],
            ]);
            let stored_inv = u32::from_le_bytes([
                rom[desc_off + 12],
                rom[desc_off + 13],
                rom[desc_off + 14],
                rom[desc_off + 15],
            ]);
            if stored_sum != sum || stored_inv != inv_sum {
                rom[desc_off + 8..desc_off + 12].copy_from_slice(&sum.to_le_bytes());
                rom[desc_off + 12..desc_off + 16].copy_from_slice(&inv_sum.to_le_bytes());
                fixed_count += 1;
            }
        }
        Ok(fixed_count)
    }

    /// Layer 3 (`RollingChecksum.cs`): Table-driven polynomial accumulator using a 256-entry 32-bit ROM seed table:
    /// `seed = u32_le(seed_table + ((current_byte ^ (cks & 0xFF)) << 2)); cks = (cks >> 8) ^ seed`, stored inverted (`!cks`).
    pub fn validate_and_fix_me7_rolling_checksum(
        rom: &mut [u8],
        seed_table_offset: usize,
        address_ranges: &[(usize, usize)],
        checksum_offset: usize,
    ) -> Result<(u32, u32, bool), String> {
        if seed_table_offset.checked_add(1024).is_none_or(|e| e > rom.len())
            || checksum_offset.checked_add(4).is_none_or(|e| e > rom.len())
        {
            return Err("ME7 rolling checksum seed table or target offset out of bounds".to_string());
        }
        let mut cks: u32 = 0;
        let mut init_bytes_seen: usize = 0;

        for &(start, end) in address_ranges {
            if end > rom.len() || start >= end {
                return Err("ME7 rolling checksum range out of bounds".to_string());
            }
            for &b in &rom[start..end] {
                if init_bytes_seen < 4 {
                    // First 4 bytes across the sequence of ranges initialize `cks` in Little-Endian
                    cks |= (b as u32) << (init_bytes_seen * 8);
                    init_bytes_seen += 1;
                    continue;
                }
                let table_idx = ((b ^ ((cks & 0xFF) as u8)) as usize) << 2;
                let s_off = seed_table_offset + table_idx;
                let seed = u32::from_le_bytes([rom[s_off], rom[s_off + 1], rom[s_off + 2], rom[s_off + 3]]);
                cks = (cks >> 8) ^ seed;
            }
        }

        let calc_stored = !cks;
        let existing_stored = u32::from_le_bytes([
            rom[checksum_offset],
            rom[checksum_offset + 1],
            rom[checksum_offset + 2],
            rom[checksum_offset + 3],
        ]);
        let valid = existing_stored == calc_stored;
        if !valid {
            rom[checksum_offset..checksum_offset + 4].copy_from_slice(&calc_stored.to_le_bytes());
        }
        Ok((existing_stored, calc_stored, valid))
    }
}

// ============================================================================
// 11. VBF FEISTEL CIPHER (FORMAT 0x01), FORD PHF BINARY CONTAINER PARSER,
//     & 31-GROUP MCU ADDRESS MAPPER
// ============================================================================
