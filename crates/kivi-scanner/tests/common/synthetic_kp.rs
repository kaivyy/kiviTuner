#![allow(dead_code)]
//! Shared synthetic binary WinOLS `.kp` (V2 and V3) fixture builders for
//! non-proprietary CI parser fidelity and differential regression tests.

use miniz_oxide::deflate::compress_to_vec;

#[derive(Clone)]
pub struct SynthKpAxis {
    pub description: &'static str,
    pub units: &'static str,
    pub factor: f64,
    pub offset: f64,
    pub data_source: i32,
    pub addr: u32,
    pub elem_type: i32, // 1=u8, 2=16be, 3=16le, 4=32be, 5=32le, 6=f32be, 7=f32le
    pub width: i32,
    pub precision: i32,
    pub signed: bool,
    pub values_raw: Vec<u8>,
}

impl Default for SynthKpAxis {
    fn default() -> Self {
        Self {
            description: "",
            units: "",
            factor: 1.0,
            offset: 0.0,
            data_source: 0,
            addr: 0,
            elem_type: 1,
            width: 1,
            precision: 0,
            signed: false,
            values_raw: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct SynthKpMap {
    pub name: &'static str,
    pub id: &'static str,
    pub comment: &'static str,
    pub organization: i32, // 2=single, 3=1d, 4=2d-row, 5=2d-col
    pub elem_type: i32,
    pub width: i32,
    pub folder_id: i32,
    pub signed: bool,
    pub cols: i32,
    pub rows: i32,
    pub precision: i32,
    pub units: &'static str,
    pub factor: f64,
    pub offset: f64,
    pub start: u32,
    pub end: u32,
    pub x: SynthKpAxis,
    pub y: SynthKpAxis,
}

fn push_zeros(out: &mut Vec<u8>, n: usize) {
    out.resize(out.len() + n, 0);
}

fn push_str_v2(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len() as i32).to_le_bytes());
    if !b.is_empty() {
        out.extend_from_slice(b);
        out.push(0);
    }
}

fn push_str_v3(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len() as i32).to_le_bytes());
    out.extend_from_slice(b);
}

fn push_value_v2(out: &mut Vec<u8>, desc: &str, units: &str, fac: f64, off: f64) {
    push_str_v2(out, desc);
    push_str_v2(out, units);
    out.extend_from_slice(&fac.to_le_bytes());
    out.extend_from_slice(&off.to_le_bytes());
}

fn write_axis_v2(out: &mut Vec<u8>, ax: &SynthKpAxis) {
    push_value_v2(out, ax.description, ax.units, ax.factor, ax.offset);
    out.extend_from_slice(&ax.data_source.to_le_bytes());
    out.extend_from_slice(&ax.addr.to_le_bytes());
    out.extend_from_slice(&ax.elem_type.to_le_bytes());
    out.extend_from_slice(&ax.width.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); // _base
    out.extend_from_slice(&0i32.to_le_bytes()); // mirror (0/1)
    push_zeros(out, 9); // V2 mirror pad
    out.push(0); // _reciprocal
    out.extend_from_slice(&ax.precision.to_le_bytes());
    out.push(u8::from(ax.signed));
    out.extend_from_slice(&(ax.values_raw.len() as i32).to_le_bytes());
    out.extend_from_slice(&ax.values_raw);
    out.extend_from_slice(&0i32.to_le_bytes()); // _data_header
    out.extend_from_slice(&(-1i32).to_le_bytes()); // _signature_byte
}

fn write_axis_v3(out: &mut Vec<u8>, ax: &SynthKpAxis) {
    push_str_v3(out, ax.description);
    push_zeros(out, 8);
    out.extend_from_slice(&0i32.to_le_bytes()); // alt strs count
    push_str_v3(out, ax.units);
    out.extend_from_slice(&ax.factor.to_le_bytes());
    out.extend_from_slice(&ax.offset.to_le_bytes());
    out.extend_from_slice(&ax.data_source.to_le_bytes());
    out.extend_from_slice(&ax.addr.to_le_bytes());
    out.extend_from_slice(&ax.elem_type.to_le_bytes());
    out.extend_from_slice(&ax.width.to_le_bytes());
    push_zeros(out, 18); // _base + mirror + pad + reciprocal
}

fn write_axis_v3_tail(out: &mut Vec<u8>, ax: &SynthKpAxis) {
    out.extend_from_slice(&ax.precision.to_le_bytes());
    out.push(u8::from(ax.signed));
    out.extend_from_slice(&(ax.values_raw.len() as i32).to_le_bytes());
    out.extend_from_slice(&ax.values_raw);
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
}

/// Builds a deflate-compressed ZIP archive containing optional extra entries
/// followed by `"intern"` so ZIP Central Directory lookups with `zip_base > 0`
/// are exercised cleanly.
fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = Vec::new();
    let mut cd = Vec::new();
    for &(name, raw) in entries {
        let lfh_rel = zip.len() as u32;
        let comp = compress_to_vec(raw, 6);
        let nb = name.as_bytes();
        // LFH
        zip.extend_from_slice(b"PK\x03\x04");
        zip.extend_from_slice(&20u16.to_le_bytes()); // ver
        zip.extend_from_slice(&0u16.to_le_bytes()); // flags
        zip.extend_from_slice(&8u16.to_le_bytes()); // deflate
        zip.extend_from_slice(&0u32.to_le_bytes()); // mtime/date
        zip.extend_from_slice(&0u32.to_le_bytes()); // crc
        zip.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes()); // extra
        zip.extend_from_slice(nb);
        zip.extend_from_slice(&comp);

        // CDH
        cd.extend_from_slice(b"PK\x01\x02");
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&8u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&lfh_rel.to_le_bytes());
        cd.extend_from_slice(nb);
    }
    let cd_rel = zip.len() as u32;
    let cd_size = cd.len() as u32;
    zip.extend_from_slice(&cd);
    zip.extend_from_slice(b"PK\x05\x06");
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&cd_size.to_le_bytes());
    zip.extend_from_slice(&cd_rel.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip
}

pub fn build_kp_v2(folders: &[(i32, &str)], maps: &[SynthKpMap]) -> Vec<u8> {
    let mut intern = vec![0u8];
    intern.extend_from_slice(&(maps.len() as i32).to_le_bytes());
    for m in maps {
        intern.push(0); // marked
        intern.extend_from_slice(&0i32.to_le_bytes()); // link_id
        push_str_v2(&mut intern, m.comment);
        intern.push(0); // cm_flag
        push_str_v2(&mut intern, m.name);
        intern.extend_from_slice(&m.organization.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes()); // right_pane
        intern.extend_from_slice(&m.elem_type.to_le_bytes());
        intern.extend_from_slice(&m.width.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes()); // base
        intern.extend_from_slice(&m.folder_id.to_le_bytes());
        push_str_v2(&mut intern, m.id);
        intern.extend_from_slice(&0i32.to_le_bytes());
        intern.push(0);
        intern.extend_from_slice(&0i32.to_le_bytes()); // V2 id_state
        push_zeros(&mut intern, 48); // range
        intern.push(0); // reciprocal
        intern.push(u8::from(m.signed));
        intern.push(0); // difference
        intern.push(0); // percent
        intern.extend_from_slice(&m.cols.to_le_bytes());
        intern.extend_from_slice(&m.rows.to_le_bytes());
        push_zeros(&mut intern, 8); // cursor
        intern.extend_from_slice(&m.precision.to_le_bytes());
        push_value_v2(&mut intern, m.name, m.units, m.factor, m.offset);
        intern.extend_from_slice(&m.start.to_le_bytes());
        intern.extend_from_slice(&m.end.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes()); // image_size
        push_zeros(&mut intern, 8); // ImageSizePad
        intern.extend_from_slice(&0u32.to_le_bytes()); // addr2
        push_zeros(&mut intern, 16); // addr2 flags + size + pad
        write_axis_v2(&mut intern, &m.x);
        write_axis_v2(&mut intern, &m.y);
        intern.extend_from_slice(&0i32.to_le_bytes());
        intern.extend_from_slice(&0i16.to_le_bytes());
        intern.extend_from_slice(&m.cols.to_le_bytes());
        intern.extend_from_slice(&m.rows.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes());
        push_zeros(&mut intern, 2 + 16 + 4 + 1 + 16 + 8 + 4 + 8);
        intern.extend_from_slice(&[1, 1, 0]);
    }
    let zip = build_zip(&[("meta", b"dummy"), ("intern", &intern)]);

    let mut out = Vec::new();
    push_str_v2(&mut out, "WinOLS File");
    out.extend_from_slice(&0x124i32.to_le_bytes());
    out.extend_from_slice(&0x60i32.to_le_bytes());
    let pad_v2 = 0x60usize.saturating_sub(out.len());
    push_zeros(&mut out, pad_v2);
    push_str_v2(&mut out, "test.bin");
    push_str_v2(&mut out, "1.0");
    push_zeros(&mut out, 30);
    out.extend_from_slice(&(-1i32).to_le_bytes()); // term1
    push_zeros(&mut out, 163);
    out.extend_from_slice(&(-1i32).to_le_bytes()); // term2
    push_zeros(&mut out, 25);
    push_str_v2(&mut out, "");
    push_str_v2(&mut out, "");
    push_zeros(&mut out, 40);
    out.extend_from_slice(&(-1i32).to_le_bytes()); // term2a
    push_zeros(&mut out, 49);
    push_str_v2(&mut out, "");
    push_zeros(&mut out, 41);
    push_zeros(&mut out, 0x14 * 2 + 0x10 * 2 + 18 * 4);
    out.extend_from_slice(&(-1i32).to_le_bytes()); // term3
    push_zeros(&mut out, 12); // 4 + 8 V2
    out.extend_from_slice(&0i32.to_le_bytes()); // end_offset
    push_zeros(&mut out, 12); // end_tag
    push_str_v2(&mut out, "SynthProj");
    push_zeros(&mut out, 20);
    push_str_v2(&mut out, "1.0");
    push_zeros(&mut out, 20);
    out.extend_from_slice(&1i32.to_le_bytes()); // build
    out.push(0);
    out.extend_from_slice(&(zip.len() as i32).to_le_bytes());
    out.extend_from_slice(&zip);
    push_zeros(&mut out, 12); // maps_tag
    out.extend_from_slice(&(folders.len() as i32).to_le_bytes());
    for &(fid, fname) in folders {
        out.extend_from_slice(&fid.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        push_str_v2(&mut out, fname);
        push_zeros(&mut out, 2 + 4 + 15);
    }
    out
}

pub fn build_kp_v3(folders: &[(i32, &str)], maps: &[SynthKpMap]) -> Vec<u8> {
    let mut intern = vec![0u8];
    intern.extend_from_slice(&(maps.len() as i32).to_le_bytes());
    for m in maps {
        intern.push(0); // marked
        intern.extend_from_slice(&m.folder_id.to_le_bytes());
        push_str_v3(&mut intern, m.comment);
        push_zeros(&mut intern, 13);
        push_str_v3(&mut intern, m.name);
        push_zeros(&mut intern, 8);
        intern.extend_from_slice(&0i32.to_le_bytes());
        intern.extend_from_slice(&m.organization.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes()); // view_mode
        intern.extend_from_slice(&m.elem_type.to_le_bytes());
        intern.extend_from_slice(&m.width.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes()); // base
        intern.extend_from_slice(&m.precision.to_le_bytes());
        push_str_v3(&mut intern, m.id);
        push_str_v3(&mut intern, "");
        let mut m113 = [0u8; 113];
        m113[110] = u8::from(m.signed);
        intern.extend_from_slice(&m113);
        intern.extend_from_slice(&m.cols.to_le_bytes());
        intern.extend_from_slice(&m.rows.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes());
        intern.extend_from_slice(&0i32.to_le_bytes());
        intern.extend_from_slice(&m.precision.to_le_bytes());
        push_str_v3(&mut intern, m.name);
        push_str_v3(&mut intern, m.units);
        intern.extend_from_slice(&m.factor.to_le_bytes());
        intern.extend_from_slice(&m.offset.to_le_bytes());
        intern.extend_from_slice(&m.start.to_le_bytes());
        intern.extend_from_slice(&m.end.to_le_bytes());
        push_zeros(&mut intern, 32);
        write_axis_v3(&mut intern, &m.x);
        write_axis_v3_tail(&mut intern, &m.x);
        push_str_v3(&mut intern, "Y");
        push_zeros(&mut intern, 8);
        write_axis_v3(&mut intern, &m.y);
        write_axis_v3_tail(&mut intern, &m.y);
        push_str_v3(&mut intern, "");
        push_zeros(&mut intern, 85 + 71);
    }

    // Place a non-intern entry first so CD offset resolution with zip_base > 0 is exercised!
    let zip = build_zip(&[("header_meta", b"ignored"), ("intern", &intern)]);

    let mut out = Vec::new();
    push_str_v2(&mut out, "WinOLS File");
    out.extend_from_slice(&0x255i32.to_le_bytes());
    out.extend_from_slice(&0x80i32.to_le_bytes());
    let pad_v3 = 0x80usize.saturating_sub(out.len());
    push_zeros(&mut out, pad_v3);
    out.extend_from_slice(&zip);
    push_zeros(&mut out, 16); // folder tail header (read 12 after +4 pad -> wait check kp_parse: tail_start+16)
                              // Realign exactly with kp_parse.rs parse_kp_folders_v3:
                              // tail_start = eocd + 22 + comment_len; c.take(12), then nfolders = c.count()!
    let tail_len_already = 16usize;
    out.truncate(out.len() - tail_len_already);
    push_zeros(&mut out, 12);
    out.extend_from_slice(&(folders.len() as i32).to_le_bytes());
    for &(fid, fname) in folders {
        out.extend_from_slice(&fid.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        push_str_v3(&mut out, fname);
        push_zeros(&mut out, 13);
        out.extend_from_slice(&0i32.to_le_bytes()); // sub_bytes
        push_zeros(&mut out, 17 + 8);
    }
    out
}
