use kivi_core::types::{DType, Endian};
use kivi_defs::model::{
    AxisDef, AxisProvenance, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, Scaling,
};
use kivi_defs::xdf::parse_xdf_full;
use kivi_scanner::auto_port::{auto_port_definitions, AutoPortOptions};
use kivi_scanner::code_xref::CpuArch;
use kivi_scanner::pair_verify::MatchLevel;
use kivi_scanner::rom_memory_map::{analyze_rom_memory_map, RomRegionKind};

fn optional_ecu_master_db() -> Option<std::path::PathBuf> {
    std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

#[test]
fn synthetic_rom_memory_map_classifies_regions_and_coverage() {
    let mut rom = vec![0xFFu8; 0x10000];
    // Boot vector low entropy header 0x0000..0x0400
    for (i, b) in rom.iter_mut().enumerate().take(0x400usize) {
        *b = (i % 16) as u8;
    }
    // Calibration region 0x4000..0x6000
    for i in 0..0x1000usize {
        rom[0x4000 + i * 2..0x4000 + i * 2 + 2].copy_from_slice(&(((i % 32) * 100) as u16).to_le_bytes());
    }
    // High entropy encrypted block at 0xA000..0xC000
    let mut rng = 0x9876_5432_10FE_DCBAu64;
    for b in &mut rom[0xA000..0xC000] {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *b = (rng >> 56) as u8;
    }

    let map = analyze_rom_memory_map(&rom, &[(0x4000, 0x4200)]);
    assert_eq!(map.rom_size, 0x10000);
    assert!(map.calibration_bytes >= 0x2000);
    assert!(map.encrypted_bytes >= 0x1E00);
    assert!(map.blank_bytes >= 0x7000);
    assert!(map.mapped_table_coverage_pct > 0.0 && map.mapped_table_coverage_pct < 100.0);
    assert!(map
        .regions
        .iter()
        .any(|r| r.kind == RomRegionKind::EncryptedOrCompressed));
}

#[test]
fn real_suzuki_rh850_memory_map_highlights_encrypted_and_unmapped_regions() {
    let Some(db_root) = optional_ecu_master_db() else {
        return;
    };
    let bin_p = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCXSJ10.bin");
    if bin_p.exists() {
        let rom = std::fs::read(&bin_p).unwrap();
        let mm = analyze_rom_memory_map(&rom, &[]);
        assert!(mm.encrypted_bytes > 0x10_000, "5JCXSJ10 encrypted region must appear: {mm:?}");
    }

    let eu_bin = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
    let eu_xdf = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf");
    if eu_bin.exists() && eu_xdf.exists() {
        let rom = std::fs::read(&eu_bin).unwrap();
        let xml = String::from_utf8_lossy(&std::fs::read(&eu_xdf).unwrap()).into_owned();
        let defs = parse_xdf_full(&xml).unwrap();
        let spans: Vec<(usize, usize)> = defs
            .maps
            .iter()
            .map(|m| (m.address, m.address + m.rows.max(1) * m.cols.max(1) * m.dtype.byte_size()))
            .collect();
        let mm = analyze_rom_memory_map(&rom, &spans);
        assert_eq!(mm.arch, CpuArch::Rh850V850);
        assert!(mm.calibration_bytes > 0);
        assert!(mm.mapped_table_coverage_pct > 0.0);
    }
}

#[test]
fn auto_port_across_shifted_synthetic_and_real_suzuki_roms() {
    // 1. Synthetic ROM relocation (+0x2400) with f32 column-major map, shared axis, constant, flag, and flat map
    let mut src = vec![0xFFu8; 0x12000];
    let mut tgt = vec![0xFFu8; 0x12000];
    let shift = 0x2400usize;

    // Shared 8-pt RPM axis at 0x2000 -> 0x4400
    for i in 0..8usize {
        let v = (1000 + i * 500) as u16;
        src[0x2000 + i * 2..0x2000 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
        tgt[0x2000 + shift + i * 2..0x2000 + shift + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    // Main 8x8 i16_le table at 0x2100 -> 0x4500
    for r in 0..8usize {
        for c in 0..8usize {
            let v = (-200i16 + (r as i16) * 80 + (c as i16) * 45).to_le_bytes();
            let o = (r * 8 + c) * 2;
            src[0x2100 + o..0x2100 + o + 2].copy_from_slice(&v);
            tgt[0x2100 + shift + o..0x2100 + shift + o + 2].copy_from_slice(&v);
        }
    }
    // Flat constant stock map at 0x2200 -> 0x4600
    for i in 0..32usize {
        src[0x2200 + i * 2..0x2200 + i * 2 + 2].copy_from_slice(&0x0400u16.to_le_bytes());
        tgt[0x2200 + shift + i * 2..0x2200 + shift + i * 2 + 2].copy_from_slice(&0x0400u16.to_le_bytes());
    }
    // Constant + surrounding signature at 0x2320 -> 0x4720
    let sig_pre = [0x11u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    let sig_post = [0x99u8, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0x12, 0x34];
    for (base_buf, off) in [(&mut src, 0x2320usize), (&mut tgt, 0x2320 + shift)] {
        base_buf[off - 8..off].copy_from_slice(&sig_pre);
        base_buf[off..off + 2].copy_from_slice(&9200u16.to_le_bytes());
        base_buf[off + 2..off + 10].copy_from_slice(&sig_post);
    }

    let defs = Definitions {
        maps: vec![
            MapDef {
                id: "m_main".to_string(),
                name: "Ignition Main".to_string(),
                category: "Ignition".to_string(),
                address: 0x2100,
                rows: 8,
                cols: 8,
                dtype: DType::I16,
                endian: Endian::Little,
                x_axis: Some(AxisDef {
                    address: 0x2000,
                    length: 8,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "m_flat".to_string(),
                name: "Flat Stock Torque".to_string(),
                category: "Torque".to_string(),
                address: 0x2200,
                rows: 4,
                cols: 8,
                dtype: DType::U16,
                endian: Endian::Little,
                ..Default::default()
            },
        ],
        constants: vec![ConstantDef {
            id: "c_rpm".to_string(),
            name: "Rev Limit".to_string(),
            category: "Limiters".to_string(),
            address: 0x2320,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling::default(),
            ..Default::default()
        }],
        flags: vec![FlagDef {
            id: "f_opt".to_string(),
            name: "Option Switch".to_string(),
            category: "Flags".to_string(),
            address: 0x2320,
            dtype: DType::U8,
            mask: 0x01,
            endian: Endian::Little,
            ..Default::default()
        }],
        ..Default::default()
    };

    let rep = auto_port_definitions(&src, &defs, &tgt, &AutoPortOptions::default());
    assert_eq!(rep.ported_maps, 2);
    assert_eq!(rep.ported_constants, 1);
    assert_eq!(rep.ported_flags, 1);
    assert_eq!(rep.ported_definitions.maps[0].address, 0x2100 + shift);
    assert_eq!(
        rep.ported_definitions.maps[0].x_axis.as_ref().unwrap().address,
        0x2000 + shift
    );
    assert_eq!(rep.ported_definitions.maps[1].address, 0x2200 + shift);
    assert_eq!(rep.ported_definitions.constants[0].address, 0x2320 + shift);
    assert!(rep.exported_xdf_xml.contains("<XDFFORMAT"));

    // 2. Real Suzuki Hayabusa 48L20-EU -> 48L00 live porting check
    let Some(db_root) = optional_ecu_master_db() else {
        return;
    };
    let b_eu = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
    let x_eu = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf");
    let b_00 = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L00.bin");
    if b_eu.exists() && x_eu.exists() && b_00.exists() {
        let rom_src = std::fs::read(&b_eu).unwrap();
        let rom_tgt = std::fs::read(&b_00).unwrap();
        let xml = String::from_utf8_lossy(&std::fs::read(&x_eu).unwrap()).into_owned();
        let defs_eu = parse_xdf_full(&xml).unwrap();
        let real_rep = auto_port_definitions(&rom_src, &defs_eu, &rom_tgt, &AutoPortOptions::default());
        eprintln!(
            "AUTO-PORT 48L20->48L00: {}/{} maps, verify={:?}",
            real_rep.ported_maps,
            defs_eu.maps.len(),
            real_rep.verification.match_level
        );
        assert!(real_rep.ported_maps >= defs_eu.maps.len() * 8 / 10);
        assert_eq!(real_rep.verification.match_level, MatchLevel::Verified);
    }
}
