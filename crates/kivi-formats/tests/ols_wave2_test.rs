use kivi_formats::ols_project::parse_ols;

const OLS_HDR_SIG: [u8; 11] = [
    0x57, 0x69, 0x6E, 0x4F, 0x4C, 0x53, 0x20, 0x46, 0x69, 0x6C, 0x65,
];

#[test]
fn ols_legacy_multi_version_segments_produce_independent_images() {
    let mut buf = vec![0u8; 0x500];
    buf[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    buf[4..15].copy_from_slice(&OLS_HDR_SIG);
    buf[0x0F] = 0;
    buf[0x10..0x14].copy_from_slice(&100u32.to_le_bytes());
    let total_len = buf.len() as u32;
    buf[0x14..0x18].copy_from_slice(&total_len.to_le_bytes());

    // M1 legacy header @ 0x100: nver=2 (stored as nver-1 = 1), vstart=16, vrec=128
    buf[0x100..0x104].copy_from_slice(&1u32.to_le_bytes());
    buf[0x104..0x108].copy_from_slice(&16u32.to_le_bytes());
    buf[0x108..0x10C].copy_from_slice(&128u32.to_le_bytes());
    buf[0x10C..0x110].copy_from_slice(&0x4200_7899u32.to_le_bytes());

    // Version data starts at (0x10C + 4) + 16 = 0x120
    buf[0x120..0x1A0].fill(0x11);
    buf[0x1A0..0x220].fill(0x22);

    let proj = parse_ols(&buf).expect("parse multi-version legacy .ols");
    assert_eq!(proj.versions.len(), 2);
    assert_eq!(proj.versions[0].rom_data, vec![0x11u8; 128]);
    assert_eq!(proj.versions[1].rom_data, vec![0x22u8; 128]);
}

#[test]
fn ols_modern_multi_version_descriptors_group_by_proj_tag() {
    let mut buf = vec![0u8; 0x900];
    buf[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    buf[4..15].copy_from_slice(&OLS_HDR_SIG);
    buf[0x0F] = 0;
    buf[0x10..0x14].copy_from_slice(&300u32.to_le_bytes());
    let total_len = buf.len() as u32;
    buf[0x14..0x18].copy_from_slice(&total_len.to_le_bytes());

    // Place two descriptors inside buf with distinct data_start + proj_tag
    // Primary version starts at data_start=0x100 (proj_off=0x11A, desc_off=0x12C, fade_off=0x140)
    // Secondary overlapping flash_base starts inside primary span so is_primary=false, OR distinct tag
    let write_desc = |out: &mut [u8], data_start: usize, fb: u32, fe: u32, tag: &[u8; 10], fill: u8| {
        let proj_off = data_start + 26;
        let desc_off = proj_off + 18;
        let fade_off = desc_off + 20;
        out[proj_off..proj_off + 10].copy_from_slice(tag);
        out[desc_off + 12..desc_off + 16].copy_from_slice(&fb.to_le_bytes());
        out[desc_off + 16..desc_off + 20].copy_from_slice(&fe.to_le_bytes());
        out[fade_off..fade_off + 4].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
        out[fade_off + 4..fade_off + 8].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());
        let sz = (fe - fb + 1) as usize;
        let payload_start = data_start + 76;
        out[payload_start..payload_start + (sz - 76)].fill(fill);
    };

    // sz = 256 (0x100): primary occupies [0x100 .. 0x200]
    write_desc(&mut buf, 0x100, 0x1000, 0x10FF, b"Original00", 0x33);
    // Overlapping data_start < 0x200 is impossible without overlap, wait:
    // find_segments sets is_primary = ds >= prev_end; if primary has large declared flash_size=0x400 (prev_end=0x500),
    // wait payload copy clips to buf, or a secondary descriptor sitting at 0x280 (< 0x100 + 0x400) gets is_primary=false!
    write_desc(&mut buf, 0x100, 0x1000, 0x13FF, b"Original00", 0x33);
    // Overwrite secondary region at data_start=0x300 (< 0x500) with fill 0x77 and flash_size=0x100
    buf[0x300..0x400].fill(0);
    write_desc(&mut buf, 0x300, 0x1000, 0x10FF, b"StageOne01", 0x77);
    // Keep primary payload [0x14C..0x300] distinct (fill 0x33 in first bytes)
    buf[0x14C..0x1AC].fill(0x33);

    let proj = parse_ols(&buf).expect("parse modern multi-version .ols");
    assert_eq!(proj.versions.len(), 2);
    assert_eq!(proj.versions[0].base_address, 0x1000 + 76);
    assert!(proj.versions[0].rom_data.starts_with(&[0x33; 16]));
    assert!(proj.versions[1].name.contains("StageOne01"));
    assert_eq!(proj.versions[1].rom_data, vec![0x77u8; 256 - 76]);
}
