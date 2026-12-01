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

fn push_ols_cstr(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    if !bytes.is_empty() {
        buf.extend_from_slice(bytes);
        buf.push(0);
    }
}

struct SynthAxis<'a> {
    name: &'a str,
    unit: &'a str,
    pts_addr: u32,
    dt: u32,
    signed: bool,
}

fn push_ols_axis(buf: &mut Vec<u8>, ax: SynthAxis<'_>, scale: f64, offset: f64) {
    push_ols_cstr(buf, ax.name);
    push_ols_cstr(buf, ax.unit);
    buf.extend_from_slice(&scale.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // _axis_type
    buf.extend_from_slice(&ax.pts_addr.to_le_bytes());
    buf.extend_from_slice(&ax.dt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // _u120
    buf.extend_from_slice(&10u32.to_le_bytes()); // cell_bits
    buf.extend_from_slice(&[0u8; 2]);
    // schema=117 -> >=8, >=12, >=73, >=77, >=91
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.push(if ax.signed { 1 } else { 0 });
    buf.extend_from_slice(&0u32.to_le_bytes()); // inline_count = 0
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // axis_rom_v2
}

struct SynthMap<'a> {
    desc: &'a str,
    name: &'a str,
    kt: u32,
    cell_dt: u32,
    signed: bool,
    nx: u32,
    ny: u32,
    z_addr: u32,
    scale: f64,
    x: SynthAxis<'a>,
    y: SynthAxis<'a>,
}

fn push_ols_map_v117(buf: &mut Vec<u8>, m: SynthMap<'_>) {
    push_ols_cstr(buf, m.desc);
    buf.extend_from_slice(&m.kt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&m.cell_dt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&10u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(buf, m.name);
    // schema=117: >=94 (+4), >=74 (+1), skip_after=48 (+48)
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.push(0);
    buf.extend_from_slice(&[0u8; 48]);
    buf.push(0);
    buf.push(if m.signed { 1 } else { 0 });
    buf.push(0);
    buf.push(0);
    buf.extend_from_slice(&m.nx.to_le_bytes()); // a276 = nx (cols)
    buf.extend_from_slice(&m.ny.to_le_bytes()); // a280 = ny (rows)
    // Intentionally put non-dimension _z_et/_z_org metadata in a396/a400 to confirm ignored.
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&999u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(buf, "");
    push_ols_cstr(buf, "Nm");
    buf.extend_from_slice(&m.scale.to_le_bytes());
    buf.extend_from_slice(&0.0f64.to_le_bytes());
    buf.extend_from_slice(&m.z_addr.to_le_bytes());
    let z_end = m.z_addr + m.nx * m.ny * 2;
    buf.extend_from_slice(&z_end.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=61
    buf.extend_from_slice(&[0u8; 16]); // >=105
    push_ols_axis(buf, m.x, 1.0, 0.0);
    push_ols_axis(buf, m.y, 1.0, 0.0);
    buf.extend_from_slice(&[1, 1, 1]);
}

#[test]
fn ols_validated_legacy_magic_preserves_embedded_fade_payload_and_row_major_axes() {
    let mut buf = vec![0u8; 0x200];
    buf[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    buf[4..15].copy_from_slice(&OLS_HDR_SIG);
    buf[0x10..0x14].copy_from_slice(&117u32.to_le_bytes()); // schema=117 (<200)

    // Append map descriptors starting at 0x200 so parser reaches them reliably.
    // Map 1: kt=5 asymmetric 5x3 (nx=5 cols, ny=3 rows), dt=3 (U16 LE), ax1=X("rpm"), ax2=Y("load")
    push_ols_map_v117(
        &mut buf,
        SynthMap {
            desc: "Asym kt5 row-major",
            name: "Trq_M",
            kt: 5,
            cell_dt: 3,
            signed: false,
            nx: 5,
            ny: 3,
            z_addr: 0x0040,
            scale: 0.5,
            x: SynthAxis { name: "EngineSpeed", unit: "rpm", pts_addr: 0x0010, dt: 3, signed: false },
            y: SynthAxis { name: "RelLoad", unit: "%", pts_addr: 0x0020, dt: 2, signed: true },
        },
    );
    // Map 2: kt=4 asymmetric 4x2 (nx=4 cols, ny=2 rows), dt=6 (F32 BE)
    push_ols_map_v117(
        &mut buf,
        SynthMap {
            desc: "Asym kt4 F32 BE",
            name: "Inj_M",
            kt: 4,
            cell_dt: 6,
            signed: true,
            nx: 4,
            ny: 2,
            z_addr: 0x0080,
            scale: 1.0,
            x: SynthAxis { name: "X_ax", unit: "ms", pts_addr: 0x0030, dt: 1, signed: true },
            y: SynthAxis { name: "Y_ax", unit: "kPa", pts_addr: 0x0038, dt: 4, signed: true },
        },
    );
    let pos = buf.len();
    let rom_len = 256u32;
    let m1_hdr = pos + 4;
    let data_magic_off = m1_hdr + 32;
    // Place M1 table: nver-1=0, vstart=data_magic_off, vrec=rom_len, magic=M1
    buf.resize(data_magic_off + 4 + rom_len as usize, 0);
    buf[m1_hdr..m1_hdr + 4].copy_from_slice(&0u32.to_le_bytes());
    buf[m1_hdr + 4..m1_hdr + 8].copy_from_slice(&(data_magic_off as u32).to_le_bytes());
    buf[m1_hdr + 8..m1_hdr + 12].copy_from_slice(&rom_len.to_le_bytes());
    buf[m1_hdr + 12..m1_hdr + 16].copy_from_slice(&0x4200_7899u32.to_le_bytes());
    // Validated LEGACY_DATA_MAGIC at vstart, followed by ROM containing embedded FADE/CAFE boot bytes!
    buf[data_magic_off..data_magic_off + 4].copy_from_slice(&0x9872_8833u32.to_le_bytes());
    let rom_start = data_magic_off + 4;
    buf[rom_start..rom_start + 8].copy_from_slice(&[0xFE, 0xCA, 0xDE, 0xFA, 0xFE, 0xAF, 0xFE, 0xCA]);
    let total = buf.len() as u32;
    buf[0x14..0x18].copy_from_slice(&total.to_le_bytes());

    let proj = parse_ols(&buf).expect("parse legacy magic .ols with embedded FADE bytes");
    assert_eq!(proj.versions.len(), 1);
    assert_eq!(proj.versions[0].base_address, 0);
    assert_eq!(proj.versions[0].rom_data.len(), rom_len as usize);
    assert_eq!(
        &proj.versions[0].rom_data[0..8],
        &[0xFE, 0xCA, 0xDE, 0xFA, 0xFE, 0xAF, 0xFE, 0xCA]
    );
    assert_eq!(proj.maps.len(), 2);

    let trq = proj.maps.iter().find(|m| m.name == "Trq_M").unwrap();
    assert_eq!((trq.nx, trq.ny, trq.column_major), (5, 3, false));
    assert_eq!((trq.address, trq.data_size, trq.cell_big_endian), (0x0040, 2, false));
    assert_eq!((trq.x_axis.unit.as_str(), trq.x_axis.pts_address), ("rpm", 0x0010));
    let ty = trq.y_axis.as_ref().unwrap();
    assert_eq!((ty.unit.as_str(), ty.pts_address, ty.pts_big_endian), ("%", 0x0020, true));

    let inj = proj.maps.iter().find(|m| m.name == "Inj_M").unwrap();
    assert_eq!((inj.nx, inj.ny, inj.column_major), (4, 2, false));
    assert_eq!((inj.cell_data_type, inj.data_size, inj.cell_big_endian), (6, 4, true));
    assert_eq!((inj.x_axis.pts_address, inj.x_axis.pts_data_type), (0x0030, 1));
    assert_eq!(inj.y_axis.as_ref().unwrap().pts_data_size, 4);
}

#[test]
fn ols_schema_269_modern_f32_le_and_ignores_z_org_metadata_dims() {
    let mut buf = vec![0u8; 0x300];
    buf[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    buf[4..15].copy_from_slice(&OLS_HDR_SIG);
    buf[0x10..0x14].copy_from_slice(&269u32.to_le_bytes());

    // Modern descriptor @ 0x100 (proj slot at 0x100 - 18 = 0xEE; data_start = 0x100 - 26 = 0xE6? Wait place at 0x100)
    let desc_off = 0x60usize;
    let fade_off = desc_off + 20;
    buf[desc_off - 18..desc_off - 8].copy_from_slice(b"MOD269_TAG");
    buf[desc_off..desc_off + 4].copy_from_slice(&0x1111_2222u32.to_le_bytes());
    buf[desc_off + 12..desc_off + 16].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    buf[desc_off + 16..desc_off + 20].copy_from_slice(&0x8000_017Fu32.to_le_bytes());
    buf[fade_off..fade_off + 4].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
    buf[fade_off + 4..fade_off + 8].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());

    // Place one schema-269 map record @ 0x200 with dt=7 (F32 LE), nx=6, ny=4, and non-zero a396/a400.
    buf.resize(0x200, 0);
    push_ols_cstr(&mut buf, "Tricore F32 LE");
    buf.extend_from_slice(&5u32.to_le_bytes()); // kt=5
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&7u32.to_le_bytes()); // cell_dt=7 -> F32 LE
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(&mut buf, "AccPed_M");
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=94
    buf.push(0); // >=74
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=123
    buf.extend_from_slice(&[0u8; 48]);
    buf.push(0);
    buf.push(1); // signed
    buf.push(0);
    buf.push(0);
    buf.extend_from_slice(&6u32.to_le_bytes()); // a276 = nx = 6
    buf.extend_from_slice(&4u32.to_le_bytes()); // a280 = ny = 4
    buf.extend_from_slice(&99u32.to_le_bytes()); // a396 (_z_et) must be ignored
    buf.extend_from_slice(&777u32.to_le_bytes()); // a400 (_z_org) must be ignored
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(&mut buf, "");
    push_ols_cstr(&mut buf, "Nm");
    buf.extend_from_slice(&1.0f64.to_le_bytes());
    buf.extend_from_slice(&0.0f64.to_le_bytes());
    buf.extend_from_slice(&0x8000_0080u32.to_le_bytes());
    buf.extend_from_slice(&0x8000_00E0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0.0f64.to_le_bytes()); // >=264
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=61
    buf.extend_from_slice(&[0u8; 16]); // >=105
    for (ax_n, ax_u, ax_addr, ax_dt) in [("AxX", "rpm", 0x8000_0050u32, 7u32), ("AxY", "%", 0x8000_0070u32, 0u32)] {
        push_ols_cstr(&mut buf, ax_n);
        push_ols_cstr(&mut buf, ax_u);
        buf.extend_from_slice(&1.0f64.to_le_bytes());
        buf.extend_from_slice(&0.0f64.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&ax_addr.to_le_bytes());
        buf.extend_from_slice(&ax_dt.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&10u32.to_le_bytes());
        buf.extend_from_slice(&[0u8; 2]);
        buf.extend_from_slice(&0.0f64.to_le_bytes()); // >=264
        buf.extend_from_slice(&0u32.to_le_bytes()); // >=241
        buf.extend_from_slice(&0u32.to_le_bytes()); // >=8
        buf.push(0); // >=12
        buf.extend_from_slice(&0u32.to_le_bytes()); // >=73
        buf.extend_from_slice(&0u32.to_le_bytes()); // >=77
        buf.extend_from_slice(&0u32.to_le_bytes()); // >=91
    }
    buf.extend_from_slice(&[1, 1, 1]);
    let total = buf.len() as u32;
    buf[0x14..0x18].copy_from_slice(&total.to_le_bytes());

    let proj = parse_ols(&buf).expect("parse schema-269 modern .ols");
    assert_eq!(proj.versions.len(), 1);
    assert_eq!(proj.maps.len(), 1);
    let m = &proj.maps[0];
    assert_eq!((m.nx, m.ny, m.column_major), (6, 4, false));
    assert_eq!((m.cell_data_type, m.data_size, m.cell_big_endian), (7, 4, false));
    // base_address = 0x8000_004C; m.address should rebase inside ROM cleanly!
    assert_eq!(m.address, 0x8000_0080 - proj.versions[0].base_address);
    assert_eq!((m.x_axis.pts_data_type, m.x_axis.pts_data_size, m.x_axis.pts_big_endian), (7, 4, false));
}
