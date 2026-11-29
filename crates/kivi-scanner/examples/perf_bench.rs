use std::path::Path;
use std::time::Instant;

use kivi_core::types::{DType, Endian};
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_scanner::blind_v2::{blind_discover_v2, BlindV2Options};
use kivi_scanner::ecu_fingerprint::identify_ecu_rom;
use kivi_scanner::similar_maps::{find_similar_maps_in_rom, SimilarMapOptions, SimilarMapSpec};

fn build_synthetic_2mb_rom() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 2 * 1024 * 1024];
    // Simulate realistic code + calibration tables + unknown strings near tail (worst-case scan).
    for i in (0x1000..0x80000).step_by(4) {
        rom[i] = ((i * 13) & 0xFF) as u8;
        rom[i + 1] = ((i * 7) & 0x7F) as u8;
        rom[i + 2] = 0x4E;
        rom[i + 3] = 0x75;
    }
    // Insert 24 smooth 16x16 U16 calibration tables with monotonic axes
    for t in 0..24usize {
        let base = 0x10_0000 + t * 0x1000;
        for ax in 0..16usize {
            let x_val = (800 + ax * 400) as u16;
            let y_val = (200 + ax * 100) as u16;
            rom[base + ax * 2..base + ax * 2 + 2].copy_from_slice(&x_val.to_le_bytes());
            rom[base + 32 + ax * 2..base + 32 + ax * 2 + 2].copy_from_slice(&y_val.to_le_bytes());
        }
        let z_off = base + 64;
        for r in 0..16usize {
            for c in 0..16usize {
                let v = (1000 + r * 95 + c * 65 + (t * 17)) as u16;
                let off = z_off + (r * 16 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
    }
    // Signature placed late in ROM (worst-case linear scan without early exit)
    rom[0x1E_0000..0x1E_000B].copy_from_slice(b"23710-1KA0A");
    rom
}

fn main() {
    let rom = build_synthetic_2mb_rom();
    let mut rom_tuned = rom.clone();
    for i in (0x10_0040..0x11_8000).step_by(32) {
        rom_tuned[i] = rom_tuned[i].wrapping_add(3);
    }

    // 1. ECU Fingerprint throughput
    let fp_iters = 40;
    let t0 = Instant::now();
    for _ in 0..fp_iters {
        let _ = identify_ecu_rom(&rom);
    }
    let fp_ms = t0.elapsed().as_secs_f64() * 1000.0 / fp_iters as f64;

    // 2. Blind AutoMap v2 throughput
    let bm_iters = 5;
    let opts = BlindV2Options::default();
    let t1 = Instant::now();
    let mut bm_count = 0usize;
    for _ in 0..bm_iters {
        bm_count = blind_discover_v2(&rom, &opts).len();
    }
    let bm_ms = t1.elapsed().as_secs_f64() * 1000.0 / bm_iters as f64;

    // 3. Similar Maps throughput
    let spec = SimilarMapSpec {
        address: 0x10_0040,
        rows: 16,
        cols: 16,
        cell_bits: 16,
        little_endian: true,
        is_signed: false,
    };
    let sim_iters = 5;
    let t2 = Instant::now();
    let mut sim_count = 0usize;
    for _ in 0..sim_iters {
        sim_count = find_similar_maps_in_rom(&rom, &spec, &SimilarMapOptions::default()).len();
    }
    let sim_ms = t2.elapsed().as_secs_f64() * 1000.0 / sim_iters as f64;

    // 4. Real 3 MB S58 XDF Parse throughput (if available)
    let xdf_path = Path::new(
        "/root/repos/map/mgflasher-map-packs/XDFs/S58/v7.3.3/MetricUnits/F4C9G595B_5c64-010_100_005_v7.3.3.MetricUnits.xdf",
    );
    let xdf_ms = if xdf_path.exists() {
        let raw = std::fs::read(xdf_path).expect("read xdf");
        let t4 = Instant::now();
        let defs = parse_xdf_full_bytes(&raw).expect("parse xdf");
        let el = t4.elapsed().as_secs_f64() * 1000.0;
        println!("xdf_parse_3mb_maps={} ms={:.2}", defs.maps.len(), el);
        el
    } else {
        0.0
    };

    let _ = (DType::U16, Endian::Little, xdf_ms);
    println!("identify_ecu_rom_2mb_ms={:.3}", fp_ms);
    println!("blind_automap_v2_2mb_ms={:.3} (found={})", bm_ms, bm_count);
    println!("find_similar_maps_2mb_ms={:.3} (found={})", sim_ms, sim_count);
}
