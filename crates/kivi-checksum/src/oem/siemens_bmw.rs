//! BMW Siemens (MS41, MS42, MS43, GS20 TCU, SMG2 TCU, BMS46 K-CAN packet) & Mini Siemens EMS2000.

use super::{
    find_subslice, u16_be, u16_le, u32_le, write_u16_be, write_u16_le, write_u32_be, write_u32_le,
    ChecksumCoverage, OemChecksumBlock, OemChecksumReport,
};
use crate::primitives::crc16_arc;

// ===========================================================================
// 1. BMW Siemens MS41 (256 KiB full / 24 KiB calibration partial)
// ===========================================================================

const MS41_FULL_SIZE: usize = 256 * 1024;
const MS41_PARTIAL_SIZE: usize = 24 * 1024;
const MS41_CAL_MAGIC: [u8; 4] = [0x4E, 0x00, 0xFF, 0xFF];

struct Ms41CalEntry {
    from: usize,
    store: usize,
    calc: u16,
}

fn ms41_trim_end(rom: &[u8], anchor: usize) -> usize {
    let mut i = anchor.min(rom.len().saturating_sub(1));
    while i > 0 && rom[i] == 0xFF {
        i -= 1;
    }
    i + 1
}

fn ms41_cal_walk(rom: &[u8], start: usize) -> (Vec<Ms41CalEntry>, bool) {
    let mut entries = Vec::new();
    if start + 0x10 > rom.len() {
        return (entries, false);
    }
    let init = u16_be(rom, start + 0x0E);
    let mut pos = start;
    for _ in 0..20 {
        if pos + 2 > rom.len() {
            break;
        }
        let ss = u16_le(rom, pos) as usize;
        if ss == 0xFFFF {
            return (entries, true);
        }
        let store = start + ss;
        if store + 2 > rom.len() || store < pos {
            break;
        }
        entries.push(Ms41CalEntry {
            from: pos,
            store,
            calc: crc16_arc(&rom[pos..store], init),
        });
        pos = store + 2;
    }
    (entries, false)
}

fn ms41_program_native_endpoints(rom: &[u8]) -> Option<(usize, usize, usize)> {
    if rom.len() != MS41_FULL_SIZE {
        return None;
    }
    let end_a = u32_le(rom, 0x634E) as usize;
    let end_b = u32_le(rom, 0x6352) as usize;
    let end_c = u32_le(rom, 0x6356) as usize;
    if (0x2100 < end_a && end_a <= 0x4000)
        && (0x4000 < end_b && end_b <= 0x8000)
        && (0x20000 < end_c && end_c <= MS41_FULL_SIZE)
    {
        Some((end_a, end_b, end_c))
    } else {
        None
    }
}

fn ms41_program_computed_with_endpoints(
    rom: &[u8],
    end_a: usize,
    end_b: usize,
    end_c: usize,
) -> u16 {
    let init = u16_be(rom, 0x6066);
    let mut s = crc16_arc(&rom[0x6100..0x4000 + end_a], init);
    s = crc16_arc(&rom[0x0000..end_b - 0x4000], s);
    let mut buf = vec![0u8; 0x20000];
    let banks = [
        (0x24000usize, 0x00000usize),
        (0x20000, 0x04000),
        (0x2C000, 0x08000),
        (0x28000, 0x0C000),
        (0x34000, 0x10000),
        (0x30000, 0x14000),
        (0x3C000, 0x18000),
        (0x38000, 0x1C000),
    ];
    for (src, dst) in banks {
        buf[dst..dst + 0x4000].copy_from_slice(&rom[src..src + 0x4000]);
    }
    crc16_arc(&buf[..end_c - 0x20000], s)
}

fn ms41_program_computed(rom: &[u8]) -> u16 {
    let init = u16_be(rom, 0x6066);
    let end1 = ms41_trim_end(rom, 0x7FFF).max(0x6100);
    let mut s = crc16_arc(&rom[0x6100..end1], init);
    let end2 = ms41_trim_end(rom, 0x3FFF);
    s = crc16_arc(&rom[0x0000..end2], s);
    let mut buf = vec![0u8; 0x20000];
    let banks = [
        (0x24000usize, 0x00000usize),
        (0x20000, 0x04000),
        (0x2C000, 0x08000),
        (0x28000, 0x0C000),
        (0x34000, 0x10000),
        (0x30000, 0x14000),
        (0x3C000, 0x18000),
        (0x38000, 0x1C000),
    ];
    for (src, dst) in banks {
        buf[dst..dst + 0x4000].copy_from_slice(&rom[src..src + 0x4000]);
    }
    let end3 = ms41_trim_end(&buf, 0x1FFFF);
    crc16_arc(&buf[..end3], s)
}

pub fn verify_ms41(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() != MS41_FULL_SIZE && rom.len() != MS41_PARTIAL_SIZE {
        return None;
    }
    let cal_start = find_subslice(rom, &MS41_CAL_MAGIC, 0)?;
    let (entries, terminated) = ms41_cal_walk(rom, cal_start);
    if !terminated || entries.len() < 4 {
        return None;
    }
    let native_bounds = ms41_program_native_endpoints(rom);
    let mut blocks = Vec::new();
    let mut notes = Vec::new();
    if rom.len() == MS41_FULL_SIZE {
        let boot_calc = crc16_arc(&rom[0x4000..0x5C14], 0x4711);
        let boot_stored = u16_le(rom, 0x5C80);
        blocks.push(OemChecksumBlock {
            label: "Boot sector".to_string(),
            start: 0x4000,
            end: 0x5C13,
            store_offset: Some(0x5C80),
            stored: Some(boot_stored as u32),
            computed: Some(boot_calc as u32),
            width_bits: 16,
            correctable: true,
            ok: boot_stored == boot_calc,
            status: if boot_stored == boot_calc { "ok" } else { "stale" }.to_string(),
        });
        let (prog_label, prog_calc, prog_correctable) =
            if let Some((end_a, end_b, end_c)) = native_bounds {
                (
                    "Program (native 0x634E..0x635A)".to_string(),
                    ms41_program_computed_with_endpoints(rom, end_a, end_b, end_c),
                    true,
                )
            } else {
                (
                    "Program (report-only)".to_string(),
                    ms41_program_computed(rom),
                    false,
                )
            };
        let prog_stored = u16_le(rom, 0x6050);
        blocks.push(OemChecksumBlock {
            label: prog_label,
            start: 0x0000,
            end: 0x3FFFF,
            store_offset: Some(0x6050),
            stored: Some(prog_stored as u32),
            computed: Some(prog_calc as u32),
            width_bits: 16,
            correctable: prog_correctable,
            ok: prog_stored == prog_calc,
            status: if prog_stored == prog_calc { "ok" } else { "stale" }.to_string(),
        });
        if rom[0x605C] == 0xFF {
            notes.push(
                "Note: Program checksum-enable switch @0x605C is 0xFF (disabled); preserved unmodified."
                    .to_string(),
            );
        }
    } else {
        notes.push("24 KiB calibration partial: boot and program live outside partial read.".to_string());
    }
    if (rom[cal_start + 7] & 0x10) != 0 {
        notes.push(
            "Note: Calibration header flag bit 0x10 (CRC disable) is set; preserved unmodified."
                .to_string(),
        );
    }
    for (idx, e) in entries.iter().enumerate() {
        let stored = u16_le(rom, e.store);
        blocks.push(OemChecksumBlock {
            label: format!("Calibration {idx}"),
            start: e.from,
            end: e.store.saturating_sub(1),
            store_offset: Some(e.store),
            stored: Some(stored as u32),
            computed: Some(e.calc as u32),
            width_bits: 16,
            correctable: true,
            ok: stored == e.calc,
            status: if stored == e.calc { "ok" } else { "stale" }.to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    let full_native = rom.len() == MS41_FULL_SIZE && native_bounds.is_some();
    Some(OemChecksumReport {
        algorithm_id: "bmw_ms41".to_string(),
        algorithm_name: "BMW Siemens MS41 (CRC-16/ARC)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: if rom.len() == MS41_FULL_SIZE { "256 KiB full" } else { "24 KiB partial" }.to_string(),
        blocks,
        all_ok,
        notes,
        coverage: if full_native {
            ChecksumCoverage::Full
        } else {
            ChecksumCoverage::Partial
        },
        flasher_may_be_required: !full_native,
    })
}

pub fn repair_ms41(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if verify_ms41(rom).is_none() {
        return Err("ROM does not match BMW Siemens MS41 layout".to_string());
    }
    let mut out = rom.to_vec();
    if out.len() == MS41_FULL_SIZE {
        let boot_calc = crc16_arc(&out[0x4000..0x5C14], 0x4711);
        write_u16_le(&mut out, 0x5C80, boot_calc);
        if let Some((end_a, end_b, end_c)) = ms41_program_native_endpoints(&out) {
            let prog_calc = ms41_program_computed_with_endpoints(&out, end_a, end_b, end_c);
            write_u16_le(&mut out, 0x6050, prog_calc);
        }
    }
    let cal_start = find_subslice(&out, &MS41_CAL_MAGIC, 0)
        .ok_or_else(|| "MS41 calibration table disappeared".to_string())?;
    let (entries, _) = ms41_cal_walk(&out, cal_start);
    for e in entries {
        let cur = crc16_arc(&out[e.from..e.store], u16_be(&out, cal_start + 0x0E));
        write_u16_le(&mut out, e.store, cur);
    }
    let report = verify_ms41(&out).ok_or_else(|| "MS41 post-repair verify failed".to_string())?;
    Ok((out, report))
}

// ===========================================================================
// 2. BMW Siemens MS43 (512 KiB)
// ===========================================================================

const MS43_LEN: usize = 0x80000;
const MS43_BOOT_SLOT: usize = 0x3C24;
const MS43_PROG_SLOT: usize = 0x6FDE0;
const MS43_CAL_SLOT: usize = 0x73FE0;
const MS43_PROG_BASE: usize = 0x80000;

fn ms43_read_blocks(rom: &[u8], slot: usize, mem_base: usize) -> Option<Vec<(usize, usize)>> {
    if slot + 4 > rom.len() {
        return None;
    }
    let count = u16_le(rom, slot + 2) as usize;
    if count == 0 || count > 16 || slot + 4 + count * 8 > rom.len() {
        return None;
    }
    let mut blocks = Vec::with_capacity(count);
    for i in 0..count {
        let off = slot + 4 + i * 8;
        let s = u32_le(rom, off) as usize;
        let e = u32_le(rom, off + 4) as usize;
        if s < mem_base || e < s {
            return None;
        }
        let s = s - mem_base;
        let e = e - mem_base;
        if e >= rom.len() {
            return None;
        }
        blocks.push((s, e));
    }
    Some(blocks)
}

fn crc16_arc_ranges(rom: &[u8], ranges: &[(usize, usize)], mut init: u16) -> u16 {
    for &(s, e) in ranges {
        init = crc16_arc(&rom[s..=e], init);
    }
    init
}

fn ms43_phys_to_file(phys: u32, size: usize) -> Option<usize> {
    if (0xC000..=0xFFFF).contains(&phys) || (0x40000..=0x43FFF).contains(&phys) || phys >= 0x10_0000 {
        return None;
    }
    let off = (phys & 0x7_FFFF) as usize;
    if off < size {
        Some(off)
    } else {
        None
    }
}

fn ms43_eval_sums32(rom: &[u8]) -> Option<Vec<(usize, u32, u32)>> {
    if rom.len() != MS43_LEN || &rom[0x6FFBA..0x6FFC0] != b"430069" {
        return None;
    }
    const SPECS: [(usize, usize, usize); 2] = [
        (0x6FDAE, 0x6FDB2, 0x6FDBE),
        (0x72FFC, 0x6FDB8, 0x6FDCE),
    ];
    let mut out = Vec::with_capacity(2);
    for (stored_at, seed_at, ptr_at) in SPECS {
        let mut sum = u32_le(rom, seed_at);
        for k in 0..2 {
            let s_phys = u32_le(rom, ptr_at + 8 * k);
            let e_phys = u32_le(rom, ptr_at + 8 * k + 4);
            let s = ms43_phys_to_file(s_phys, rom.len())?;
            let e = if (e_phys & 0xF_FFFF) as usize == MS43_LEN {
                MS43_LEN
            } else {
                ms43_phys_to_file(e_phys, rom.len())?
            };
            if s > e || !(e - s).is_multiple_of(2) {
                return None;
            }
            let mut pos = s;
            while pos + 2 <= e {
                sum = sum.wrapping_add(u16_le(rom, pos) as u32);
                pos += 2;
            }
        }
        out.push((stored_at, u32_le(rom, stored_at), sum));
    }
    Some(out)
}

fn ms43_resolve_inits(rom: &[u8]) -> (u16, u16, u16) {
    let boot_init = u16_be(rom, 0x3FE6);
    // Real MS43 binaries (430055/430056/430069) store C166 far pointers at 0x6ED42 (Program)
    // and 0x6ED5A (Calibration) pointing to little-endian 16-bit ASCII seed bytes in flash.
    let prog_init = ms43_phys_to_file(u32_le(rom, 0x6ED42), rom.len())
        .filter(|&off| off >= 0x4_0000 && off + 2 <= rom.len())
        .map(|off| u16_le(rom, off))
        .unwrap_or_else(|| u16_be(rom, 0x3C34));
    let cal_init = ms43_phys_to_file(u32_le(rom, 0x6ED5A), rom.len())
        .filter(|&off| off >= 0x4_0000 && off + 2 <= rom.len())
        .map(|off| u16_le(rom, off))
        .unwrap_or_else(|| u16_be(rom, 0x6FFBF));
    (boot_init, prog_init, cal_init)
}

pub fn verify_ms43(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() != MS43_LEN {
        return None;
    }
    let boot_blocks = ms43_read_blocks(rom, MS43_BOOT_SLOT, 0)?;
    let prog_blocks = ms43_read_blocks(rom, MS43_PROG_SLOT, MS43_PROG_BASE)?;
    let cal_blocks = ms43_read_blocks(rom, MS43_CAL_SLOT, 0)?;
    let (boot_init, prog_init, cal_init) = ms43_resolve_inits(rom);

    let specs = [
        ("Boot", MS43_BOOT_SLOT, boot_init, boot_blocks),
        ("Program", MS43_PROG_SLOT, prog_init, prog_blocks),
        ("Calibration", MS43_CAL_SLOT, cal_init, cal_blocks),
    ];

    let mut blocks = Vec::with_capacity(3);
    for (label, slot, init, ranges) in specs {
        let stored = u16_le(rom, slot);
        let computed = crc16_arc_ranges(rom, &ranges, init);
        let start = ranges.first().map(|r| r.0).unwrap_or(0);
        let end = ranges.last().map(|r| r.1).unwrap_or(0);
        blocks.push(OemChecksumBlock {
            label: label.to_string(),
            start,
            end,
            store_offset: Some(slot),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable: true,
            ok: stored == computed,
            status: if stored == computed { "ok" } else { "stale" }.to_string(),
        });
    }
    let sums32 = ms43_eval_sums32(rom);
    let mut sum32_ok = true;
    let mut notes = vec![
        "Boot @0x3C24 (init BE16 @0x3FE6), Program @0x6FDE0 (far ptr @0x6ED42), Cal @0x73FE0 (far ptr @0x6ED5A).".to_string(),
    ];
    if let Some(ref s32) = sums32 {
        for (idx, &(at, st, comp)) in s32.iter().enumerate() {
            let ok = st == comp;
            sum32_ok &= ok;
            blocks.push(OemChecksumBlock {
                label: format!("MS43 430069 SUM32 #{}", idx + 1),
                start: 0,
                end: MS43_LEN - 1,
                store_offset: Some(at),
                stored: Some(st),
                computed: Some(comp),
                width_bits: 32,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            });
        }
        let detail: Vec<String> = s32
            .iter()
            .map(|&(at, st, comp)| {
                if st == comp {
                    format!("0x{at:05X}=OK(0x{comp:08X})")
                } else {
                    format!("0x{at:05X}=STALE(stored=0x{st:08X} calc=0x{comp:08X})")
                }
            })
            .collect();
        notes.push(format!("MS43 430069 background SUM32: {}", detail.join(", ")));
    }
    let all_ok = blocks.iter().all(|b| b.ok) && sum32_ok;
    Some(OemChecksumReport {
        algorithm_id: "bmw_ms43".to_string(),
        algorithm_name: "BMW Siemens MS43 (CRC-16/ARC)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: "512 KiB full".to_string(),
        blocks,
        all_ok,
        notes,
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

pub fn repair_ms43(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if verify_ms43(rom).is_none() {
        return Err("ROM does not match BMW Siemens MS43 layout".to_string());
    }
    let mut out = rom.to_vec();
    // Repair 430069 background SUM32 slots before recomputing enveloping CRC-16/ARC descriptors.
    if let Some(sums) = ms43_eval_sums32(&out) {
        for (stored_at, _, calc) in sums {
            write_u32_le(&mut out, stored_at, calc);
        }
    }
    let (boot_init, prog_init, cal_init) = ms43_resolve_inits(&out);
    let specs = [
        (MS43_BOOT_SLOT, boot_init, 0usize),
        (MS43_PROG_SLOT, prog_init, MS43_PROG_BASE),
        (MS43_CAL_SLOT, cal_init, 0usize),
    ];
    for (slot, init, base) in specs {
        let ranges = ms43_read_blocks(&out, slot, base)
            .ok_or_else(|| format!("invalid MS43 descriptor at {slot:#X}"))?;
        let calc = crc16_arc_ranges(&out, &ranges, init);
        write_u16_le(&mut out, slot, calc);
    }
    let report = verify_ms43(&out).ok_or_else(|| "MS43 post-repair verify failed".to_string())?;
    Ok((out, report))
}

// ===========================================================================
// 2b. BMW Siemens MS42 (512 KiB, 0110C6 CRC-16/ARC)
// ===========================================================================

const MS42_CAL_SLOT: usize = 0x4FEE0;
const MS42_PROG_SLOT: usize = 0x50306;

fn ms42_read_blocks(rom: &[u8], slot: usize) -> Option<Vec<(usize, usize)>> {
    if rom.len() != MS43_LEN || slot + 4 > rom.len() {
        return None;
    }
    let count = u16_le(rom, slot + 2) as usize;
    if count == 0 || count > 16 || slot + 4 + count * 8 > rom.len() {
        return None;
    }
    let mut blocks = Vec::with_capacity(count);
    for i in 0..count {
        let off = slot + 4 + i * 8;
        let s = u32_le(rom, off) as usize;
        let e = u32_le(rom, off + 4) as usize;
        if (0xC000..=0xFFFF).contains(&s) || e < s || e >= rom.len() || (s <= slot + 1 && slot <= e) {
            return None;
        }
        blocks.push((s, e));
    }
    Some(blocks)
}

pub fn verify_ms42(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() != MS43_LEN || &rom[0x48008..0x4800E] != b"0110C6" {
        return None;
    }
    let cal_blocks = ms42_read_blocks(rom, MS42_CAL_SLOT)?;
    let prog_blocks = ms42_read_blocks(rom, MS42_PROG_SLOT)?;
    let specs = [
        ("Calibration", MS42_CAL_SLOT, 0x4800Cusize, cal_blocks),
        ("Program", MS42_PROG_SLOT, 0x50032usize, prog_blocks),
    ];
    let mut blocks = Vec::with_capacity(2);
    for (label, slot, init_off, ranges) in specs {
        let stored = u16_le(rom, slot);
        let computed = crc16_arc_ranges(rom, &ranges, u16_le(rom, init_off));
        let start = ranges.first().map(|r| r.0).unwrap_or(0);
        let end = ranges.last().map(|r| r.1).unwrap_or(0);
        blocks.push(OemChecksumBlock {
            label: label.to_string(),
            start,
            end,
            store_offset: Some(slot),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable: true,
            ok: stored == computed,
            status: if stored == computed { "ok" } else { "stale" }.to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "bmw_ms42".to_string(),
        algorithm_name: "BMW Siemens MS42 (CRC-16/ARC)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: "512 KiB 0110C6".to_string(),
        blocks,
        all_ok,
        notes: vec![
            "Cal @0x4FEE0 (init LE16 @0x4800C), Program @0x50306 (init LE16 @0x50032).".to_string(),
        ],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

pub fn repair_ms42(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if verify_ms42(rom).is_none() {
        return Err("ROM does not match BMW Siemens MS42 0110C6 layout".to_string());
    }
    let mut out = rom.to_vec();
    for (slot, init_off) in [(MS42_CAL_SLOT, 0x4800Cusize), (MS42_PROG_SLOT, 0x50032usize)] {
        let ranges = ms42_read_blocks(&out, slot)
            .ok_or_else(|| format!("invalid MS42 descriptor at {slot:#X}"))?;
        let calc = crc16_arc_ranges(&out, &ranges, u16_le(&out, init_off));
        write_u16_le(&mut out, slot, calc);
    }
    let report = verify_ms42(&out).ok_or_else(|| "MS42 post-repair verify failed".to_string())?;
    Ok((out, report))
}

// ===========================================================================
// 3. BMW Siemens GS20 TCU (64 KiB data BE16 @0x0D, 256 KiB prog) & SMG2
// ===========================================================================

const GS20_DATA_SIZE: usize = 65_536;
const GS20_CODE_SIZE: usize = 262_144;
const SMG2_DATA_SIZE: usize = 32_768;

pub fn verify_gs20(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() == GS20_DATA_SIZE {
        // Verified against factory stock E46 M54B30 GS20 dump (`base/GS20_90C0_64KB.bin`):
        // Siemens C166 stores CRC-16/ARC [0x2A..=0xFFC7] as little-endian u16 at 0x0D (`56 2F` = 0x2F56).
        let ranges = [(0x2Ausize, 0xFFC7usize)];
        let stored_le = u16_le(rom, 0x0D);
        let stored_be = u16_be(rom, 0x0D);
        let computed = crc16_arc_ranges(rom, &ranges, 0x0000);
        let ok = stored_le == computed;
        let mut notes = vec![
            "Verified against factory E46 330i/M54B30 GS20 64 KiB dump (LE16 @0x0D).".to_string(),
        ];
        if !ok && stored_be == computed {
            notes.push(format!(
                "Bytes @0x0D match byte-swapped BE16 (0x{stored_be:04X}); factory C166 GS20 expects LE16."
            ));
        }
        return Some(OemChecksumReport {
            algorithm_id: "bmw_gs20".to_string(),
            algorithm_name: "BMW Siemens GS20 TCU (CRC-16/ARC)".to_string(),
            family: "Siemens BMW".to_string(),
            variant: "64 KiB calibration".to_string(),
            blocks: vec![OemChecksumBlock {
                label: "GS20 64K Calibration".to_string(),
                start: 0x2A,
                end: 0xFFC7,
                store_offset: Some(0x0D),
                stored: Some(stored_le as u32),
                computed: Some(computed as u32),
                width_bits: 16,
                correctable: true,
                ok,
                status: if ok { "ok" } else { "stale" }.to_string(),
            }],
            all_ok: ok,
            notes,
            coverage: ChecksumCoverage::Full,
            flasher_may_be_required: false,
        });
    }
    if rom.len() == GS20_CODE_SIZE {
        let ranges = [(0x0000usize, 0x01FFusize), (0x0280, 0x3FDFF)];
        let store = 261_836usize;
        let stored = u16_be(rom, store);
        let computed = crc16_arc_ranges(rom, &ranges, 0x0000);
        return Some(OemChecksumReport {
            algorithm_id: "bmw_gs20".to_string(),
            algorithm_name: "BMW Siemens GS20 TCU (CRC-16/ARC)".to_string(),
            family: "Siemens BMW".to_string(),
            variant: "256 KiB program".to_string(),
            blocks: vec![OemChecksumBlock {
                label: "GS20 256K Program".to_string(),
                start: 0x0000,
                end: 0x3FDFF,
                store_offset: Some(store),
                stored: Some(stored as u32),
                computed: Some(computed as u32),
                width_bits: 16,
                correctable: true,
                ok: stored == computed,
                status: if stored == computed { "ok" } else { "stale" }.to_string(),
            }],
            all_ok: stored == computed,
            notes: vec![],
            coverage: ChecksumCoverage::Full,
            flasher_may_be_required: false,
        });
    }
    None
}

/// Signature-gated GS20 detector for `auto_detect_oem_checksums`.
/// Keeps explicit `verify_gs20` unchanged while preventing false triggers on
/// non-BMW 64 KiB / 256 KiB ROMs (e.g., VW M3.8.3, Honda Keihin, Suzuki Denso).
pub fn auto_detect_gs20(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() == GS20_DATA_SIZE {
        let has_pad = rom[0x0F..0x28].iter().all(|&b| b == 0xFF);
        let has_marker = find_subslice(rom, b"GADC", 0).is_some()
            || find_subslice(rom, b"GMPT", 0).is_some()
            || find_subslice(rom, b"GS20", 0).is_some()
            || find_subslice(rom, b"SIEMENS", 0).is_some();
        if has_pad && has_marker {
            return verify_gs20(rom);
        }
        return None;
    }
    if rom.len() == GS20_CODE_SIZE {
        let has_marker = find_subslice(rom, b"GS20", 0).is_some()
            || find_subslice(rom, b"GMPT", 0).is_some()
            || (find_subslice(rom, b"SIEMENS", 0).is_some()
                && find_subslice(rom, b"GADC", 0).is_some());
        if has_marker {
            return verify_gs20(rom);
        }
    }
    None
}

pub fn repair_gs20(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let mut out = rom.to_vec();
    if rom.len() == GS20_DATA_SIZE {
        let c = crc16_arc_ranges(&out, &[(0x2A, 0xFFC7)], 0x0000);
        write_u16_le(&mut out, 0x0D, c);
    } else if rom.len() == GS20_CODE_SIZE {
        let c = crc16_arc_ranges(&out, &[(0x0000, 0x01FF), (0x0280, 0x3FDFF)], 0x0000);
        write_u16_be(&mut out, 261_836, c);
    } else {
        return Err("ROM size must be 64 KiB or 256 KiB for GS20".to_string());
    }
    let report = verify_gs20(&out).ok_or_else(|| "GS20 post-repair verify failed".to_string())?;
    Ok((out, report))
}

pub fn verify_smg2(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() != SMG2_DATA_SIZE {
        return None;
    }
    let stored = u16_le(rom, 8320);
    let computed = crc16_arc_ranges(rom, &[(8416, 30911)], 0x7878);
    Some(OemChecksumReport {
        algorithm_id: "bmw_smg2".to_string(),
        algorithm_name: "BMW Siemens SMG II TCU (CRC-16/ARC)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: "32 KiB data".to_string(),
        blocks: vec![OemChecksumBlock {
            label: "SMG2 32K Data".to_string(),
            start: 8416,
            end: 30911,
            store_offset: Some(8320),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable: true,
            ok: stored == computed,
            status: if stored == computed { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: stored == computed,
        notes: vec![],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

/// Signature-gated SMG II detector for `auto_detect_oem_checksums`.
pub fn auto_detect_smg2(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() != SMG2_DATA_SIZE {
        return None;
    }
    let has_marker = find_subslice(rom, b"SMG", 0).is_some()
        || find_subslice(rom, b"SIEMENS", 0).is_some()
        || find_subslice(rom, b"GS30", 0).is_some()
        || find_subslice(rom, b"MSS54", 0).is_some();
    if has_marker {
        verify_smg2(rom)
    } else {
        None
    }
}

pub fn repair_smg2(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if rom.len() != SMG2_DATA_SIZE {
        return Err("ROM size must be 32 KiB for SMG2".to_string());
    }
    let mut out = rom.to_vec();
    let calc = crc16_arc_ranges(&out, &[(8416, 30911)], 0x7878);
    write_u16_le(&mut out, 8320, calc);
    let report = verify_smg2(&out).ok_or_else(|| "SMG2 verify failed".to_string())?;
    Ok((out, report))
}

// ===========================================================================
// 4. Mini Siemens EMS2000 (512 KiB, 3x CRC-16/ARC)
// ===========================================================================

const EMS2K_SIZE: usize = 0x80000;
const EMS2K_CRC_TABLE: usize = 0x11232;

fn ems2k_far(rom: &[u8], i: usize) -> Option<usize> {
    if i + 4 > rom.len() {
        return None;
    }
    let a = (u16_le(rom, i + 2) as usize) * 0x10000 + (u16_le(rom, i) as usize);
    Some(if a >= 0x80000 { a - 0x80000 } else { a })
}

type Ems2kRegion = (&'static str, usize, u16, Vec<(usize, usize)>, bool);

fn ems2k_regions(rom: &[u8]) -> Option<Vec<Ems2kRegion>> {
    if rom.len() != EMS2K_SIZE {
        return None;
    }
    for i in 0u16..256 {
        let expected = crc16_arc(&[i as u8], 0);
        if u16_le(rom, EMS2K_CRC_TABLE + 2 * i as usize) != expected {
            return None;
        }
    }
    let read_list = |base: usize, count: usize| -> Option<Vec<(usize, usize)>> {
        if count == 0 || count > 32 || base + 8 * count > rom.len() {
            return None;
        }
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            let s = ems2k_far(rom, base + 8 * k)?;
            let e = ems2k_far(rom, base + 4 + 8 * k)?;
            if s > e || e >= rom.len() {
                return None;
            }
            out.push((s, e));
        }
        Some(out)
    };
    let boot_s = ems2k_far(rom, 0x3ED8)?;
    let boot_e = ems2k_far(rom, 0x3EDC)?;
    if boot_s > boot_e || boot_e >= rom.len() {
        return None;
    }
    let prog_seed_at = ems2k_far(rom, 0x10B9C)?;
    let cal_seed_at = ems2k_far(rom, 0x10BBC)?;
    if prog_seed_at + 2 > rom.len() || cal_seed_at + 2 > rom.len() {
        return None;
    }
    Some(vec![
        ("boot", 0x3ED4, u16_le(rom, 0x3FE6), vec![(boot_s, boot_e)], false),
        (
            "prog",
            0x10010,
            u16_le(rom, prog_seed_at),
            read_list(0x10014, u16_le(rom, 0x10012) as usize)?,
            false,
        ),
        (
            "cal",
            0x77FE0,
            u16_le(rom, cal_seed_at),
            read_list(0x77FE4, rom[0x77FE2] as usize)?,
            true,
        ),
    ])
}

pub fn verify_ems2k(rom: &[u8]) -> Option<OemChecksumReport> {
    let regs = ems2k_regions(rom)?;
    let mut blocks = Vec::with_capacity(3);
    for (name, at, seed, ranges, correctable) in regs {
        let stored = u16_le(rom, at);
        let computed = crc16_arc_ranges(rom, &ranges, seed);
        let start = ranges.first().map(|r| r.0).unwrap_or(0);
        let end = ranges.last().map(|r| r.1).unwrap_or(0);
        blocks.push(OemChecksumBlock {
            label: format!("EMS2000 {name}"),
            start,
            end,
            store_offset: Some(at),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable,
            ok: stored == computed,
            status: if stored == computed { "ok" } else { "stale" }.to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "mini_ems2k".to_string(),
        algorithm_name: "Mini Siemens EMS2000 (3x CRC-16/ARC)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: "512 KiB".to_string(),
        blocks,
        all_ok,
        notes: vec!["Repair updates calibration checksum @0x77FE0 only (safety policy).".to_string()],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn repair_ems2k(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let regs = ems2k_regions(rom).ok_or_else(|| "ROM does not match Mini EMS2000 layout".to_string())?;
    let mut out = rom.to_vec();
    for (name, at, seed, ranges, correctable) in regs {
        if name == "cal" && correctable {
            let calc = crc16_arc_ranges(&out, &ranges, seed);
            write_u16_le(&mut out, at, calc);
        }
    }
    let report = verify_ems2k(&out).ok_or_else(|| "EMS2000 verify failed".to_string())?;
    Ok((out, report))
}

/// BMW MS45/BMS46 K-CAN frame XOR helper checksum (8-bit XOR across header+payload).
pub fn bms46_packet_xor_checksum(frame_without_cs: &[u8]) -> u8 {
    frame_without_cs.iter().fold(0u8, |acc, &b| acc ^ b)
}

// ===========================================================================
// 5. BMW Siemens MSS52 / MSS54 / MSS54HP (E46 M3 / E39 M5 / Z8 — CRC-16/ARC)
// ===========================================================================

const MSS54_32K: usize = 0x8000;
const MSS54_64K: usize = 0x1_0000;
const MSS54_512K: usize = 0x8_0000;
const MSS54_1M: usize = 0x10_0000;

struct Mss54FullOffsets {
    mm_off: usize,
    ss_off: usize,
    half: usize,
}

fn find_mss54_full_offsets(rom: &[u8]) -> Option<Mss54FullOffsets> {
    if rom.len() != MSS54_512K && rom.len() != MSS54_1M {
        return None;
    }
    let half = rom.len() / 2;
    let mm_rel = find_subslice(&rom[0x3F00..0x4000], b"MM", 0)?;
    let ss_rel = find_subslice(&rom[half + 0x3F00..half + 0x4000], b"SS", 0)?;
    Some(Mss54FullOffsets {
        mm_off: 0x3F00 + mm_rel,
        ss_off: half + 0x3F00 + ss_rel,
        half,
    })
}

fn matches_mss54_cal_markers(rom: &[u8], strict_auto_detect: bool) -> bool {
    match rom.len() {
        MSS54_32K => {
            let trailers = rom[0x3FFE..0x4000] == [0xFF, 0xFF] && rom[0x7FFE..0x8000] == [0xFF, 0xFF];
            let heads = matches!(rom[0], 0x01 | 0x02) && matches!(rom[0x4000], 0x01 | 0x02);
            if !trailers || !heads {
                return false;
            }
            if !strict_auto_detect {
                return true;
            }
            // Dual-bank calibration header mirrors bytes [2..8] across master & slave banks.
            rom[2..8] == rom[0x4002..0x4008] || crc16_arc(&rom[0..0x3FFC], 0x4400) == u16_be(rom, 0x3FFC)
        }
        MSS54_64K => {
            if rom[0x3FFE..0x4000] != [0xFF, 0xFF]
                || rom[0xBFFE..0xC000] != [0xFF, 0xFF]
                || !matches!(rom[0], 0x01 | 0x02)
            {
                return false;
            }
            if !strict_auto_detect {
                return true;
            }
            matches!(rom[0x8000], 0x01 | 0x02)
                && (rom[2..8] == rom[0x8002..0x8008] || mss54_cal_64k_crc(rom, 0) == u16_be(rom, 0x3FFC))
        }
        _ => false,
    }
}

fn mss54_cal_64k_crc(rom: &[u8], bank_base: usize) -> u16 {
    let seed = crc16_arc(&rom[bank_base + 0x4000..bank_base + 0x8000], 0x0000);
    crc16_arc(&rom[bank_base..bank_base + 0x3FFC], seed)
}

fn mss54_block(label: &str, start: usize, end: usize, store: usize, stored: u16, computed: u16) -> OemChecksumBlock {
    let ok = stored == computed;
    OemChecksumBlock {
        label: label.to_string(),
        start,
        end,
        store_offset: Some(store),
        stored: Some(stored as u32),
        computed: Some(computed as u32),
        width_bits: 16,
        correctable: true,
        ok,
        status: if ok { "ok" } else { "stale" }.to_string(),
    }
}

/// Verifies BMW Siemens MSS52 / MSS54 / MSS54HP 32 KiB, 64 KiB, 512 KiB, and 1 MiB ROMs.
pub fn verify_mss54(rom: &[u8]) -> Option<OemChecksumReport> {
    if rom.len() == MSS54_32K && matches_mss54_cal_markers(rom, false) {
        let blocks = vec![
            mss54_block("MSS54 32K Master Cal", 0x0000, 0x3FFB, 0x3FFC, u16_be(rom, 0x3FFC), crc16_arc(&rom[0x0000..0x3FFC], 0x4400)),
            mss54_block("MSS54 32K Slave Cal", 0x4000, 0x7FFB, 0x7FFC, u16_be(rom, 0x7FFC), crc16_arc(&rom[0x4000..0x7FFC], 0x4400)),
        ];
        let all_ok = blocks.iter().all(|b| b.ok);
        return Some(OemChecksumReport {
            algorithm_id: "bmw_mss54".to_string(),
            algorithm_name: "BMW Siemens MSS52 / MSS54 / MSS54HP (CRC-16/ARC)".to_string(),
            family: "Siemens BMW".to_string(),
            variant: "32 KiB partial".to_string(),
            blocks,
            all_ok,
            notes: vec!["32 KiB dual-bank partial (Master @0x3FFC, Slave @0x7FFC, init=0x4400 BE16).".to_string()],
            coverage: ChecksumCoverage::Partial,
            flasher_may_be_required: false,
        });
    }
    if rom.len() == MSS54_64K && matches_mss54_cal_markers(rom, false) {
        let blocks = vec![
            mss54_block("MSS54 64K Master Cal", 0x0000, 0x7FFF, 0x3FFC, u16_be(rom, 0x3FFC), mss54_cal_64k_crc(rom, 0x0000)),
            mss54_block("MSS54 64K Slave Cal", 0x8000, 0xFFFF, 0xBFFC, u16_be(rom, 0xBFFC), mss54_cal_64k_crc(rom, 0x8000)),
        ];
        let all_ok = blocks.iter().all(|b| b.ok);
        return Some(OemChecksumReport {
            algorithm_id: "bmw_mss54".to_string(),
            algorithm_name: "BMW Siemens MSS52 / MSS54 / MSS54HP (CRC-16/ARC)".to_string(),
            family: "Siemens BMW".to_string(),
            variant: "64 KiB partial".to_string(),
            blocks,
            all_ok,
            notes: vec!["64 KiB dual-bank partial (Master @0x3FFC, Slave @0xBFFC, chained BE16).".to_string()],
            coverage: ChecksumCoverage::Partial,
            flasher_may_be_required: false,
        });
    }
    if let Some(off) = find_mss54_full_offsets(rom) {
        let m_boot_end = off.mm_off + 1;
        let m_boot_store = off.mm_off + 2;
        let s_boot_end = off.ss_off + 1;
        let s_boot_store = off.ss_off + 2;
        let blocks = vec![
            mss54_block("Master Boot", 0x0000, m_boot_end, m_boot_store, u16_be(rom, m_boot_store), crc16_arc(&rom[0..=m_boot_end], 0x0000)),
            mss54_block("Slave Boot", off.half, s_boot_end, s_boot_store, u16_be(rom, s_boot_store), crc16_arc(&rom[off.half..=s_boot_end], 0x0000)),
            mss54_block("Master Calibration", 0x8000, 0xFFFF, 0xBFFC, u16_be(rom, 0xBFFC), mss54_cal_64k_crc(rom, 0x8000)),
            mss54_block("Slave Calibration", off.half + 0x8000, off.half + 0xFFFF, off.half + 0xBFFC, u16_be(rom, off.half + 0xBFFC), mss54_cal_64k_crc(rom, off.half + 0x8000)),
        ];
        let all_ok = blocks.iter().all(|b| b.ok);
        let variant = if rom.len() == MSS54_1M { "1 MiB full" } else { "512 KiB full" };
        return Some(OemChecksumReport {
            algorithm_id: "bmw_mss54".to_string(),
            algorithm_name: "BMW Siemens MSS52 / MSS54 / MSS54HP (CRC-16/ARC)".to_string(),
            family: "Siemens BMW".to_string(),
            variant: variant.to_string(),
            blocks,
            all_ok,
            notes: vec!["Master/Slave Boot ('MM'/'SS') + 64 KiB Master/Slave Calibration CRC-16/ARC.".to_string()],
            coverage: ChecksumCoverage::Full,
            flasher_may_be_required: false,
        });
    }
    None
}

/// Signature-gated MSS52/MSS54 detector for `auto_detect_oem_checksums`.
pub fn auto_detect_mss54(rom: &[u8]) -> Option<OemChecksumReport> {
    if find_mss54_full_offsets(rom).is_some() || matches_mss54_cal_markers(rom, true) {
        verify_mss54(rom)
    } else {
        None
    }
}

/// Repairs Master/Slave calibration (and boot blocks on full reads) for BMW MSS52/MSS54/MSS54HP.
pub fn repair_mss54(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if verify_mss54(rom).is_none() {
        return Err("ROM does not match BMW Siemens MSS52/MSS54 layout".to_string());
    }
    let mut out = rom.to_vec();
    match out.len() {
        MSS54_32K => {
            let c1 = crc16_arc(&out[0x0000..0x3FFC], 0x4400);
            let c2 = crc16_arc(&out[0x4000..0x7FFC], 0x4400);
            write_u16_be(&mut out, 0x3FFC, c1);
            write_u16_be(&mut out, 0x7FFC, c2);
        }
        MSS54_64K => {
            let c1 = mss54_cal_64k_crc(&out, 0x0000);
            let c2 = mss54_cal_64k_crc(&out, 0x8000);
            write_u16_be(&mut out, 0x3FFC, c1);
            write_u16_be(&mut out, 0xBFFC, c2);
        }
        _ => {
            let off = find_mss54_full_offsets(&out)
                .ok_or_else(|| "MSS54 full boot markers not found".to_string())?;
            let mb = crc16_arc(&out[0..=off.mm_off + 1], 0x0000);
            write_u16_be(&mut out, off.mm_off + 2, mb);
            let sb = crc16_arc(&out[off.half..=off.ss_off + 1], 0x0000);
            write_u16_be(&mut out, off.ss_off + 2, sb);
            let mc = mss54_cal_64k_crc(&out, 0x8000);
            write_u16_be(&mut out, 0xBFFC, mc);
            let sc = mss54_cal_64k_crc(&out, off.half + 0x8000);
            write_u16_be(&mut out, off.half + 0xBFFC, sc);
        }
    }
    let rep = verify_mss54(&out).ok_or_else(|| "MSS54 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// BMW Siemens MSS60 (E90/E92/E93 M3 S65 — IGN/INJ MPC563 Program CRC-32)
// ===========================================================================

const MSS60_HEADER_MAGIC: [u8; 8] = [0x5A, 0x5A, 0x5A, 0x5A, 0x33, 0x33, 0x33, 0x33];

struct Mss60Layout {
    hdr_off: usize,
    store_off: usize,
    ranges: Vec<(usize, usize)>,
    stored: u32,
    computed: u32,
}

fn find_mss60_layout(rom: &[u8]) -> Option<Mss60Layout> {
    for hdr_off in [0usize, 0x1_0000usize] {
        if hdr_off + 0x200 > rom.len() || rom[hdr_off..hdr_off + 8] != MSS60_HEADER_MAGIC {
            continue;
        }
        let max_addr = super::u32_be(rom, hdr_off + 0x1C).checked_add(3)?;
        let num_segs = super::u32_be(rom, hdr_off + 0x1C0) as usize;
        if !(1..=16).contains(&num_segs) || hdr_off + 0x1C4 + num_segs * 8 > rom.len() {
            continue;
        }
        let map_addr = |cpu_addr: u32| -> Option<usize> {
            let off = (cpu_addr as i64) - 0x1_0000 + (hdr_off as i64);
            if off >= 0 && (off as usize) < rom.len() {
                Some(off as usize)
            } else {
                None
            }
        };
        let store_off = map_addr(max_addr.checked_add(1)?)?;
        if store_off + 4 > rom.len() {
            continue;
        }
        let mut ranges = Vec::with_capacity(num_segs);
        let mut hasher = crc32fast::Hasher::new();
        let mut valid = true;
        for i in 0..num_segs {
            let t = hdr_off + 0x1C4 + i * 8;
            let sa = super::u32_be(rom, t);
            let ea = super::u32_be(rom, t + 4).min(max_addr);
            if sa < 0x1_0000 {
                valid = false;
                break;
            }
            if ea < sa {
                continue;
            }
            let (Some(sf), Some(ef)) = (map_addr(sa), map_addr(ea)) else {
                valid = false;
                break;
            };
            if ef >= store_off && sf <= store_off + 3 {
                valid = false;
                break;
            }
            hasher.update(&rom[sf..=ef]);
            ranges.push((sf, ef));
        }
        if !valid || ranges.is_empty() {
            continue;
        }
        return Some(Mss60Layout {
            hdr_off,
            store_off,
            ranges,
            stored: super::u32_be(rom, store_off),
            computed: hasher.finalize(),
        });
    }
    None
}

/// Verifies BMW Siemens MSS60 (E9x M3 S65 IGN/INJ MPC563) Program CRC-32 IEEE.
pub fn verify_mss60(rom: &[u8]) -> Option<OemChecksumReport> {
    let layout = find_mss60_layout(rom)?;
    let ok = layout.stored == layout.computed;
    let main_range = layout.ranges.last().copied().unwrap_or((0, 0));
    let start = main_range.0;
    let end = main_range.1;
    let variant = if layout.hdr_off == 0 {
        "MPC563 Hex-Flat (0x10000+ base)"
    } else {
        "MPC563 Full Dump"
    };
    Some(OemChecksumReport {
        algorithm_id: "bmw_mss60".to_string(),
        algorithm_name: "BMW Siemens MSS60 (M3 S65 MPC563 Program CRC-32)".to_string(),
        family: "Siemens BMW".to_string(),
        variant: variant.to_string(),
        blocks: vec![OemChecksumBlock {
            label: format!("MSS60 Main Program CRC-32 ({} segs chained)", layout.ranges.len()),
            start,
            end,
            store_offset: Some(layout.store_off),
            stored: Some(layout.stored),
            computed: Some(layout.computed),
            width_bits: 32,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![
            "Verifies/repairs MSS60 IGN/INJ Program IEEE CRC-32; OEM RSA-1024 signature (@+0x40) & calibration parameter zone preserved.".to_string(),
        ],
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

/// Repairs BMW Siemens MSS60 Program IEEE CRC-32.
pub fn repair_mss60(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let layout = find_mss60_layout(rom)
        .ok_or_else(|| "ROM does not match BMW Siemens MSS60 layout".to_string())?;
    let mut out = rom.to_vec();
    write_u32_be(&mut out, layout.store_off, layout.computed);
    let rep = verify_mss60(&out).ok_or_else(|| "MSS60 post-repair verify failed".to_string())?;
    Ok((out, rep))
}

#[cfg(test)]
mod ms41_native_tests {
    use super::*;

    #[test]
    fn ms41_native_program_endpoints_repair_0x6050_without_touching_0x605c() {
        let mut rom = vec![0xAAu8; MS41_FULL_SIZE];
        rom[0x605C] = 0xFF;
        // Native program descriptor endpoints at 0x634E..0x635A (LE32)
        rom[0x634E..0x6352].copy_from_slice(&0x3F00u32.to_le_bytes());
        rom[0x6352..0x6356].copy_from_slice(&0x7E00u32.to_le_bytes());
        rom[0x6356..0x635A].copy_from_slice(&0x3FF00u32.to_le_bytes());
        rom[0x6066..0x6068].copy_from_slice(&0x1234u16.to_be_bytes());

        // Valid calibration table at 0x14000
        let cal_start = 0x14000;
        rom[cal_start..cal_start + 4].copy_from_slice(&MS41_CAL_MAGIC);
        rom[cal_start + 7] = 0x10;
        rom[cal_start + 0x0E..cal_start + 0x10].copy_from_slice(&0x5678u16.to_be_bytes());
        let mut cur = cal_start + 0x50;
        for step in 1usize..=4 {
            let store_rel = ((step + 1) * 0x50 - 2) as u16;
            rom[cur..cur + 2].copy_from_slice(&store_rel.to_le_bytes());
            cur = cal_start + (step + 1) * 0x50;
        }
        rom[cur..cur + 2].copy_from_slice(&0xFFFFu16.to_le_bytes());

        let pre = verify_ms41(&rom).expect("verify_ms41");
        assert_eq!(pre.coverage, ChecksumCoverage::Full);
        assert!(pre.notes.iter().any(|n| n.contains("0x605C")));
        assert!(pre.notes.iter().any(|n| n.contains("0x10")));

        let (repaired, post) = repair_ms41(&rom).expect("repair_ms41");
        assert!(post.all_ok, "expected all MS41 blocks ok after repair: {post:?}");
        assert_eq!(repaired[0x605C], 0xFF, "0x605C switch must remain untouched");
    }
}
