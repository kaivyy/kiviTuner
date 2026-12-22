use std::collections::HashSet;
use std::fmt::Write as _;

use kivi_checksum::{compute_crc32, sum_modulo_256};
use kivi_core::hash::compute_hashes;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_defs::{evaluate_scaling, MapDef, MapKind};
use kivi_telemetry::live_emulator::{ActiveEmulationBank, LiveEmulator};
use lutara::{
    CellAlign, CellContent, CellTone, DataGridSource, GridColumn, HexHighlight, HexSource,
};

pub const ROM_LEN: usize = 65_536;

#[derive(Clone, Copy, Debug)]
pub struct CalibEntry {
    pub name: &'static str,
    pub address: u32,
    pub row: u16,
    pub col: u16,
    pub equation: &'static str,
    pub unit: &'static str,
}

#[derive(Clone, Debug)]
pub struct TelemetrySnapshot {
    pub timestamps: Vec<&'static str>,
    pub fuel_series: Vec<f64>,
    pub boost_series: Vec<f64>,
    pub ign_series: Vec<f64>,
    pub afterglow_rows: Vec<&'static str>,
    pub afterglow_cols: Vec<&'static str>,
    pub afterglow_matrix: Vec<Vec<f64>>,
    pub replay_hits: usize,
    pub active_bank_label: &'static str,
}

pub struct PilotFixture {
    pub original: MemoryMap,
    pub modified: MemoryMap,
    pub original_sha256: String,
    pub modified_sha256: String,
    pub original_crc32: u32,
    pub modified_crc32: u32,
    pub original_mod256: u8,
    pub modified_mod256: u8,
    pub modified_byte_count: usize,
    pub defs: Vec<MapDef>,
    pub entries: Vec<CalibEntry>,
    pub telemetry: TelemetrySnapshot,
}

fn build_synthetic_roms() -> (Vec<u8>, Vec<u8>) {
    let mut orig = vec![0xFFu8; ROM_LEN];
    for (idx, byte) in orig.iter_mut().enumerate() {
        *byte = ((idx.wrapping_mul(37) ^ (idx >> 5).wrapping_mul(13)) & 0xFF) as u8;
    }

    // Seed structured U16 big-endian calibration tables at deterministic offsets:
    // - 0x0400..0x04C0: Main Fuel (8x12 U16)
    // - 0x0600..0x06C0: Ignition Timing (8x12 U16)
    // - 0x0800..0x0860: Boost Target (6x8 U16)
    // - 0x0A00..0x0A40: Torque Limiter (4x8 U16)
    for i in 0..96u16 {
        let fuel_val = 1_200u16 + i * 28;
        let off = 0x0400 + (i as usize) * 2;
        orig[off..off + 2].copy_from_slice(&fuel_val.to_be_bytes());

        let ign_val = 128u16 + (i % 24) * 3;
        let ig_off = 0x0600 + (i as usize) * 2;
        orig[ig_off..ig_off + 2].copy_from_slice(&ign_val.to_be_bytes());
    }
    for i in 0..48u16 {
        let boost_val = 1_050u16 + i * 22;
        let off = 0x0800 + (i as usize) * 2;
        orig[off..off + 2].copy_from_slice(&boost_val.to_be_bytes());
    }
    for i in 0..32u16 {
        let torque_val = 3_200u16 + i * 45;
        let off = 0x0A00 + (i as usize) * 2;
        orig[off..off + 2].copy_from_slice(&torque_val.to_be_bytes());
    }

    let mut modified = orig.clone();
    // Apply bounded, read-only calibration diffs in modified shadow copy for comparison.
    for cell in 24..72usize {
        let off = 0x0400 + cell * 2;
        let cur = u16::from_be_bytes([modified[off], modified[off + 1]]);
        let next = cur.saturating_add(95);
        modified[off..off + 2].copy_from_slice(&next.to_be_bytes());
    }
    for cell in 12..36usize {
        let off = 0x0800 + cell * 2;
        let cur = u16::from_be_bytes([modified[off], modified[off + 1]]);
        let next = cur.saturating_add(160);
        modified[off..off + 2].copy_from_slice(&next.to_be_bytes());
    }
    for cell in 8..24usize {
        let off = 0x0600 + cell * 2;
        let cur = u16::from_be_bytes([modified[off], modified[off + 1]]);
        let next = cur.saturating_add(6);
        modified[off..off + 2].copy_from_slice(&next.to_be_bytes());
    }

    (orig, modified)
}

fn build_defs() -> Vec<MapDef> {
    vec![
        MapDef {
            id: "fuel_main".to_owned(),
            name: "Main Fuel Injection".to_owned(),
            category: "Fuel".to_owned(),
            address: 0x0400,
            rows: 8,
            cols: 12,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Table,
            read_only: true,
            ..MapDef::default()
        },
        MapDef {
            id: "ign_base".to_owned(),
            name: "Base Ignition Advance".to_owned(),
            category: "Ignition".to_owned(),
            address: 0x0600,
            rows: 8,
            cols: 12,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Table,
            read_only: true,
            ..MapDef::default()
        },
        MapDef {
            id: "boost_target".to_owned(),
            name: "Target Boost Pressure".to_owned(),
            category: "Boost".to_owned(),
            address: 0x0800,
            rows: 6,
            cols: 8,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Table,
            read_only: true,
            ..MapDef::default()
        },
        MapDef {
            id: "torque_limit".to_owned(),
            name: "Torque Envelope Cap".to_owned(),
            category: "Torque".to_owned(),
            address: 0x0A00,
            rows: 4,
            cols: 8,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Table,
            read_only: true,
            ..MapDef::default()
        },
    ]
}

fn build_calib_entries() -> Vec<CalibEntry> {
    let mut rows = Vec::with_capacity(272);
    for i in 0..96u16 {
        rows.push(CalibEntry {
            name: "Main Fuel",
            address: 0x0400 + u32::from(i) * 2,
            row: i / 12,
            col: i % 12,
            equation: "x * 0.01",
            unit: "ms",
        });
    }
    for i in 0..96u16 {
        rows.push(CalibEntry {
            name: "Ignition Advance",
            address: 0x0600 + u32::from(i) * 2,
            row: i / 12,
            col: i % 12,
            equation: "(x - 128) * 0.35",
            unit: "deg",
        });
    }
    for i in 0..48u16 {
        rows.push(CalibEntry {
            name: "Boost Target",
            address: 0x0800 + u32::from(i) * 2,
            row: i / 8,
            col: i % 8,
            equation: "x * 0.125",
            unit: "kPa",
        });
    }
    for i in 0..32u16 {
        rows.push(CalibEntry {
            name: "Torque Cap",
            address: 0x0A00 + u32::from(i) * 2,
            row: i / 8,
            col: i % 8,
            equation: "x * 0.15",
            unit: "Nm",
        });
    }
    rows
}

fn run_deterministic_replay(orig: &[u8], modified: &[u8]) -> TelemetrySnapshot {
    let mut emu = LiveEmulator::new(orig.to_vec(), modified.to_vec());
    emu.startup_switch_enabled = true;
    emu.startup_switch_delay_ms = 1_500;
    emu.afterglow_duration_ms = 2_000;

    let timestamps = vec![
        "0.0s", "0.3s", "0.6s", "0.9s", "1.2s", "1.5s", "1.8s", "2.1s", "2.4s", "2.7s", "3.0s",
        "3.3s",
    ];
    let mut fuel_series = Vec::with_capacity(timestamps.len());
    let mut boost_series = Vec::with_capacity(timestamps.len());
    let mut ign_series = Vec::with_capacity(timestamps.len());

    for (step, _) in timestamps.iter().enumerate() {
        let ts_ms = (step as u64) * 300;
        let fuel_addr = 0x0400 + ((step * 6) as u32) * 2;
        let boost_addr = 0x0800 + ((step * 3) as u32) * 2;
        let ign_addr = 0x0600 + ((step * 4) as u32) * 2;

        // Exercise deterministic virtual port-A read path (no serial/socket/hardware I/O).
        let fh = emu.ecu_read_byte(fuel_addr, ts_ms).unwrap_or(0);
        let fl = emu.ecu_read_byte(fuel_addr + 1, ts_ms).unwrap_or(0);
        let raw_fuel = f64::from(u16::from_be_bytes([fh, fl]));
        fuel_series.push(evaluate_scaling("x * 0.01", raw_fuel).unwrap_or(0.0));

        let bh = emu.ecu_read_byte(boost_addr, ts_ms).unwrap_or(0);
        let bl = emu.ecu_read_byte(boost_addr + 1, ts_ms).unwrap_or(0);
        let raw_boost = f64::from(u16::from_be_bytes([bh, bl]));
        boost_series.push(evaluate_scaling("x * 0.025", raw_boost).unwrap_or(0.0));

        let ih = emu.ecu_read_byte(ign_addr, ts_ms).unwrap_or(0);
        let il = emu.ecu_read_byte(ign_addr + 1, ts_ms).unwrap_or(0);
        let raw_ign = f64::from(u16::from_be_bytes([ih, il]));
        ign_series.push(evaluate_scaling("(x - 100) * 0.45", raw_ign).unwrap_or(0.0));
    }

    let final_ts = 3_300u64;
    let afterglow_rows = vec!["800", "1600", "2400", "3200", "4500", "6000"];
    let afterglow_cols = vec!["20k", "35k", "50k", "65k", "80k", "95k", "110k", "130k"];
    let mut afterglow_matrix = Vec::with_capacity(afterglow_rows.len());
    for r in 0..afterglow_rows.len() {
        let mut row = Vec::with_capacity(afterglow_cols.len());
        for c in 0..afterglow_cols.len() {
            let cell_addr = 0x0800 + ((r * 8 + c) as u32) * 2;
            let _ = emu.ecu_read_byte(cell_addr, ((r * 250 + c * 90) as u64).min(final_ts));
            let intensity = emu.get_afterglow_intensity(cell_addr, final_ts);
            row.push((intensity * 100.0).round());
        }
        afterglow_matrix.push(row);
    }

    let active_bank_label = match emu.active_bank {
        ActiveEmulationBank::BankOriginal => "BankOriginal (Factory)",
        ActiveEmulationBank::BankModified => "BankModified (Shadow)",
    };

    TelemetrySnapshot {
        timestamps,
        fuel_series,
        boost_series,
        ign_series,
        afterglow_rows,
        afterglow_cols,
        afterglow_matrix,
        replay_hits: emu.address_hits.len(),
        active_bank_label,
    }
}

impl PilotFixture {
    pub fn load_deterministic() -> Self {
        let (orig_bytes, mod_bytes) = build_synthetic_roms();
        let original_crc32 = compute_crc32(&orig_bytes);
        let modified_crc32 = compute_crc32(&mod_bytes);
        let original_mod256 = sum_modulo_256(&orig_bytes);
        let modified_mod256 = sum_modulo_256(&mod_bytes);
        let modified_byte_count = orig_bytes
            .iter()
            .zip(&mod_bytes)
            .filter(|(a, b)| a != b)
            .count();

        let original = MemoryMap::new(orig_bytes.clone());
        let modified = MemoryMap::new(mod_bytes.clone());
        let original_sha256 = original.hashes().sha256.clone();
        let modified_sha256 = modified.hashes().sha256.clone();
        let telemetry = run_deterministic_replay(&orig_bytes, &mod_bytes);

        Self {
            original,
            modified,
            original_sha256,
            modified_sha256,
            original_crc32,
            modified_crc32,
            original_mod256,
            modified_mod256,
            modified_byte_count,
            defs: build_defs(),
            entries: build_calib_entries(),
            telemetry,
        }
    }

    pub fn verify_original_integrity(&self) -> bool {
        let current = compute_hashes(self.original.as_slice());
        current.sha256 == self.original_sha256
            && compute_crc32(self.original.as_slice()) == self.original_crc32
    }
}

pub struct PilotMapGridSource {
    pub original: MemoryMap,
    pub modified: MemoryMap,
    pub entries: Vec<CalibEntry>,
}

impl DataGridSource for PilotMapGridSource {
    fn row_count(&self) -> usize {
        self.entries.len()
    }

    fn col_count(&self) -> usize {
        7
    }

    fn column(&self, col: usize) -> GridColumn {
        match col {
            0 => GridColumn::new("Table / Axis", 150),
            1 => GridColumn::new("Address", 88).align(CellAlign::Right),
            2 => GridColumn::new("Orig Raw", 86).align(CellAlign::Right),
            3 => GridColumn::new("Scaled Orig", 112).align(CellAlign::Right),
            4 => GridColumn::new("Scaled Mod", 112).align(CellAlign::Right),
            5 => GridColumn::new("Delta", 92).align(CellAlign::Right),
            _ => GridColumn::new("Scaling Eq", 148),
        }
    }

    fn cell(&self, row: usize, col: usize, out: &mut CellContent<'_>) {
        let Some(entry) = self.entries.get(row) else {
            return;
        };
        let raw_orig = self
            .original
            .read_value(entry.address as usize, DType::U16, Endian::Big)
            .unwrap_or(0.0);
        let raw_mod = self
            .modified
            .read_value(entry.address as usize, DType::U16, Endian::Big)
            .unwrap_or(0.0);
        let scaled_orig = evaluate_scaling(entry.equation, raw_orig).unwrap_or(raw_orig);
        let scaled_mod = evaluate_scaling(entry.equation, raw_mod).unwrap_or(raw_mod);
        let delta = scaled_mod - scaled_orig;

        match col {
            0 => {
                out.set_fmt(format_args!("{} [{},{}]", entry.name, entry.row, entry.col));
            }
            1 => {
                out.set_fmt(format_args!("0x{:04X}", entry.address))
                    .tone(CellTone::Muted);
            }
            2 => {
                out.set_fmt(format_args!("{}", raw_orig as u16))
                    .tone(CellTone::Muted);
            }
            3 => {
                out.set_fmt(format_args!("{:.2} {}", scaled_orig, entry.unit));
            }
            4 => {
                out.set_fmt(format_args!("{:.2} {}", scaled_mod, entry.unit));
                if (delta).abs() > 1e-6 {
                    out.tone(CellTone::Accent);
                }
            }
            5 => {
                out.set_fmt(format_args!("{:+.2}", delta));
                if delta > 1e-6 {
                    out.tone(CellTone::Warning);
                } else {
                    out.tone(CellTone::Muted);
                }
            }
            _ => {
                out.set_text(entry.equation).tone(CellTone::Muted);
            }
        }
    }
}

pub struct PilotRomHexSource {
    pub original: MemoryMap,
    pub modified_offsets: HashSet<u32>,
}

impl PilotRomHexSource {
    pub fn from_fixture(fixture: &PilotFixture) -> Self {
        let mut modified_offsets = HashSet::new();
        for (i, (a, b)) in fixture
            .original
            .as_slice()
            .iter()
            .zip(fixture.modified.as_slice())
            .enumerate()
        {
            if a != b {
                modified_offsets.insert(i as u32);
            }
        }
        Self {
            original: fixture.original.clone(),
            modified_offsets,
        }
    }
}

impl HexSource for PilotRomHexSource {
    fn len(&self) -> u64 {
        self.original.len() as u64
    }

    fn read_range(&self, offset: u64, dst: &mut [u8]) -> usize {
        let slice = self.original.as_slice();
        let Ok(start) = usize::try_from(offset) else {
            return 0;
        };
        if start >= slice.len() {
            return 0;
        }
        let avail = &slice[start..];
        let n = avail.len().min(dst.len());
        dst[..n].copy_from_slice(&avail[..n]);
        n
    }

    fn highlight(&self, offset: u64) -> HexHighlight {
        let Ok(addr) = u32::try_from(offset) else {
            return HexHighlight::None;
        };
        if self.modified_offsets.contains(&addr) {
            HexHighlight::Modified
        } else if (0x0400..0x0C00).contains(&addr) {
            HexHighlight::Accent
        } else {
            HexHighlight::None
        }
    }
}

pub fn short_sha(sha: &str) -> String {
    let mut s = String::with_capacity(18);
    let prefix: String = sha.chars().take(16).collect();
    let _ = write!(s, "{prefix}...");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use lutara::{HexSource, Theme};

    #[test]
    fn malformed_zero_byte_fixture_fails_missing_table_reads_safely() {
        let map = MemoryMap::new(Vec::new());
        assert_eq!(map.len(), 0);
        assert!(map.read_value(0x0400, DType::U16, Endian::Big).is_err());
        let hashes = compute_hashes(map.as_slice());
        assert!(!hashes.sha256.is_empty());
        assert_eq!(compute_crc32(map.as_slice()), 0);
        assert_eq!(sum_modulo_256(map.as_slice()), 0);

        let hex = PilotRomHexSource {
            original: map,
            modified_offsets: HashSet::new(),
        };
        assert_eq!(hex.len(), 0);
        let mut buf = [0xAAu8; 32];
        assert_eq!(hex.read_range(0, &mut buf), 0);
        assert_eq!(hex.read_range(16, &mut buf), 0);
    }

    #[test]
    fn truncated_17_byte_fixture_fails_missing_calib_reads_without_panic() {
        let raw: Vec<u8> = (0..17u8).map(|i| i.wrapping_mul(11)).collect();
        let map = MemoryMap::new(raw.clone());
        assert_eq!(map.len(), 17);
        assert!(map.read_value(0x0400, DType::U16, Endian::Big).is_err());
        assert!(map.read_value(0, DType::U16, Endian::Big).is_ok());

        let hex = PilotRomHexSource {
            original: map,
            modified_offsets: HashSet::new(),
        };
        let mut buf = [0u8; 64];
        assert_eq!(hex.read_range(0, &mut buf), 17);
        assert_eq!(&buf[..17], raw.as_slice());
        assert_eq!(hex.read_range(17, &mut buf), 0);
    }

    #[test]
    fn one_mib_synthetic_rom_slice_and_bounded_hex_reads() {
        const ONE_MIB: usize = 1_048_576;
        let raw: Vec<u8> = (0..ONE_MIB)
            .map(|i| ((i.wrapping_mul(29) ^ (i >> 8)) & 0xFF) as u8)
            .collect();
        let expected_sha = compute_hashes(&raw).sha256;
        let map = MemoryMap::new(raw);
        let hex = PilotRomHexSource {
            original: map.clone(),
            modified_offsets: HashSet::from([0x08_0002]),
        };

        assert_eq!(hex.len(), ONE_MIB as u64);
        assert_eq!(map.hashes().sha256, expected_sha);

        let mut slice = [0u8; 16];
        assert_eq!(hex.read_range(0, &mut slice), 16);
        assert_eq!(hex.read_range(0x08_0000, &mut slice), 16);
        assert_eq!(hex.highlight(0x08_0002), HexHighlight::Modified);
        assert_eq!(hex.read_range((ONE_MIB - 16) as u64, &mut slice), 16);
        assert_eq!(hex.read_range((ONE_MIB - 4) as u64, &mut slice), 4);
        assert_eq!(hex.read_range(ONE_MIB as u64, &mut slice), 0);
    }

    #[test]
    fn thousand_twenty_four_entry_datagrid_source_paginates_cleanly() {
        let fix = PilotFixture::load_deterministic();
        let entries: Vec<CalibEntry> = (0..1024usize)
            .map(|i| CalibEntry {
                name: "Calib1024",
                address: 0x0400 + ((i % 96) as u32) * 2,
                row: (i / 12) as u16,
                col: (i % 12) as u16,
                equation: "x * 0.01",
                unit: "ms",
            })
            .collect();
        let src = PilotMapGridSource {
            original: fix.original.clone(),
            modified: fix.modified.clone(),
            entries,
        };
        assert_eq!(src.row_count(), 1024);
        assert_eq!(src.col_count(), 7);
        assert!(src.column(0).title == "Table / Axis");
        let _ = Theme::dark();
    }

    #[test]
    fn live_emulator_replay_is_deterministic() {
        let a = PilotFixture::load_deterministic();
        let b = PilotFixture::load_deterministic();
        assert_eq!(a.telemetry.replay_hits, b.telemetry.replay_hits);
        assert!(a.telemetry.replay_hits > 0);
        assert_eq!(a.telemetry.fuel_series, b.telemetry.fuel_series);
        assert_eq!(a.telemetry.boost_series, b.telemetry.boost_series);
        assert_eq!(a.telemetry.ign_series, b.telemetry.ign_series);
        assert_eq!(a.telemetry.afterglow_matrix, b.telemetry.afterglow_matrix);
    }
}
