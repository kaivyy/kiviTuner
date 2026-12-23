use std::collections::HashSet;
use std::fmt::Write as _;

use kivi_checksum::{compute_crc32, sum_modulo_256};
use kivi_core::hash::compute_hashes;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_defs::{evaluate_scaling, AxisDef, AxisSource, MapDef, MapKind, Scaling};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentClass {
    Calibration,
    Code,
    BootVectors,
    HighEntropy,
    Blank,
}

impl SegmentClass {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Calibration => "Calibration Data",
            Self::Code => "Executable Code",
            Self::BootVectors => "Boot / Pointers",
            Self::HighEntropy => "Encrypted / High Entropy",
            Self::Blank => "Blank / Erased",
        }
    }

    pub const fn filter_key(self) -> &'static str {
        match self {
            Self::Calibration => "calibration",
            Self::Code => "code",
            Self::BootVectors => "boot",
            Self::HighEntropy => "entropy",
            Self::Blank => "blank",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MemorySegment {
    pub name: String,
    pub class: SegmentClass,
    pub start: usize,
    pub end: usize,
    pub entropy: f64,
    pub mapped_tables: usize,
}

impl MemorySegment {
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

#[derive(Clone, Debug)]
pub struct DiffCluster {
    pub start: usize,
    pub end: usize,
    pub changed_bytes: usize,
    pub max_delta: i32,
    pub mean_delta: f64,
    pub label: String,
    pub kind: &'static str,
    pub first_old: u8,
    pub first_new: u8,
}

#[derive(Clone, Debug)]
pub struct ScanCandidate {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub dtype: &'static str,
    pub confidence: u8,
    pub label: String,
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
    pub segments: Vec<MemorySegment>,
    pub diff_clusters: Vec<DiffCluster>,
    pub scan_candidates: Vec<ScanCandidate>,
}

fn build_synthetic_roms() -> (Vec<u8>, Vec<u8>) {
    let mut orig = vec![0xFFu8; ROM_LEN];
    for (idx, byte) in orig.iter_mut().enumerate() {
        *byte = ((idx.wrapping_mul(37) ^ (idx >> 5).wrapping_mul(13)) & 0xFF) as u8;
    }

    // Preserve exact Phase 6B-0B ROM bytes (SHA-256 b359edbde3c6818309abdfc1cea6a4102d2040e589394ff024aa4382852e21a2).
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

fn axis_def(values: &[f64], unit: &str) -> AxisDef {
    AxisDef {
        address: 0,
        length: values.len(),
        dtype: DType::U16,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "X".to_owned(),
            unit: unit.to_owned(),
            decimals: 0,
        },
        values: values.to_vec(),
        source: AxisSource::InternalPure,
        ..AxisDef::default()
    }
}

fn build_defs() -> Vec<MapDef> {
    let rpm_12 = [
        800.0, 1200.0, 1600.0, 2000.0, 2400.0, 2800.0, 3400.0, 4000.0, 4800.0, 5600.0, 6200.0,
        6800.0,
    ];
    let kpa_8 = [20.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 160.0];
    let rpm_8 = [
        1500.0, 2000.0, 2500.0, 3200.0, 4000.0, 4800.0, 5400.0, 6000.0,
    ];
    let tps_6 = [20.0, 35.0, 50.0, 65.0, 80.0, 100.0];
    let gears_4 = [1.0, 2.0, 3.0, 4.0];
    let temp_12 = [
        -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0,
    ];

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
            scaling: Scaling {
                equation: "x * 0.01".to_owned(),
                unit: "ms".to_owned(),
                decimals: 2,
            },
            x_axis: Some(axis_def(&rpm_12, "RPM")),
            y_axis: Some(axis_def(&kpa_8, "kPa")),
            description: "Primary fuel pulse width table across RPM and manifold load.".to_owned(),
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
            scaling: Scaling {
                equation: "(x - 128) * 0.35".to_owned(),
                unit: "deg".to_owned(),
                decimals: 2,
            },
            x_axis: Some(axis_def(&rpm_12, "RPM")),
            y_axis: Some(axis_def(&kpa_8, "kPa")),
            description: "Base spark advance timing table (degrees BTDC).".to_owned(),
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
            scaling: Scaling {
                equation: "x * 0.125".to_owned(),
                unit: "kPa".to_owned(),
                decimals: 2,
            },
            x_axis: Some(axis_def(&rpm_8, "RPM")),
            y_axis: Some(axis_def(&tps_6, "%TPS")),
            description: "Closed-loop manifold absolute target pressure.".to_owned(),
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
            scaling: Scaling {
                equation: "x * 0.15".to_owned(),
                unit: "Nm".to_owned(),
                decimals: 2,
            },
            x_axis: Some(axis_def(&rpm_8, "RPM")),
            y_axis: Some(axis_def(&gears_4, "Gear")),
            description: "Per-gear maximum allowed engine torque request.".to_owned(),
            ..MapDef::default()
        },
        MapDef {
            id: "cranking_fuel".to_owned(),
            name: "Cranking Fuel Curve".to_owned(),
            category: "Fuel".to_owned(),
            address: 0x0400,
            rows: 1,
            cols: 12,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Table,
            read_only: true,
            scaling: Scaling {
                equation: "x * 0.01".to_owned(),
                unit: "ms".to_owned(),
                decimals: 2,
            },
            x_axis: Some(axis_def(&temp_12, "C")),
            description: "1D cold-start cranking enrichment profile sampled from stock ROM bytes."
                .to_owned(),
            ..MapDef::default()
        },
        MapDef {
            id: "rev_limit".to_owned(),
            name: "Rev Limit Hard Cut".to_owned(),
            category: "Limiters & Flags".to_owned(),
            address: 0x0A30,
            rows: 1,
            cols: 1,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Constant,
            read_only: true,
            scaling: Scaling {
                equation: "x".to_owned(),
                unit: "RPM".to_owned(),
                decimals: 0,
            },
            description: "1x1 scalar fuel-cut engine speed limiter (read-only fixture slot)."
                .to_owned(),
            ..MapDef::default()
        },
        MapDef {
            id: "launch_flags".to_owned(),
            name: "Launch Control Bitmask".to_owned(),
            category: "Limiters & Flags".to_owned(),
            address: 0x0620,
            rows: 1,
            cols: 1,
            dtype: DType::U16,
            endian: Endian::Big,
            kind: MapKind::Flag,
            bit_mask: Some(0xFFFF),
            read_only: true,
            scaling: Scaling {
                equation: "x".to_owned(),
                unit: "bits".to_owned(),
                decimals: 0,
            },
            description: "16-bit feature enable bitmask decoded directly from stock ROM bytes."
                .to_owned(),
            ..MapDef::default()
        },
    ]
}

fn build_calib_entries(defs: &[MapDef]) -> Vec<CalibEntry> {
    let mut rows = Vec::with_capacity(286);
    for (idx, def) in defs.iter().enumerate() {
        let short_name = match idx {
            0 => "Main Fuel",
            1 => "Ignition Advance",
            2 => "Boost Target",
            3 => "Torque Cap",
            4 => "Cranking Fuel",
            5 => "Rev Limit",
            _ => "Launch Flags",
        };
        let eq = match idx {
            0 | 4 => "x * 0.01",
            1 => "(x - 128) * 0.35",
            2 => "x * 0.125",
            3 => "x * 0.15",
            _ => "x",
        };
        let unit = match idx {
            0 | 4 => "ms",
            1 => "deg",
            2 => "kPa",
            3 => "Nm",
            5 => "RPM",
            _ => "bits",
        };
        let total = def.rows * def.cols;
        for i in 0..total {
            rows.push(CalibEntry {
                name: short_name,
                address: (def.address + i * def.dtype.byte_size()) as u32,
                row: (i / def.cols) as u16,
                col: (i % def.cols) as u16,
                equation: eq,
                unit,
            });
        }
    }
    rows
}

fn shannon_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u32; 256];
    for &b in bytes {
        counts[usize::from(b)] += 1;
    }
    let len = bytes.len() as f64;
    let mut h = 0.0;
    for c in counts {
        if c > 0 {
            let p = f64::from(c) / len;
            h -= p * p.log2();
        }
    }
    h
}

fn analyze_segments(rom: &[u8], defs: &[MapDef]) -> Vec<MemorySegment> {
    let ranges: &[(usize, usize, &str, SegmentClass)] = &[
        (
            0x0000,
            0x0400,
            "Boot Vector & Header Region",
            SegmentClass::BootVectors,
        ),
        (
            0x0400,
            0x0600,
            "Fuel Calibration Block",
            SegmentClass::Calibration,
        ),
        (
            0x0600,
            0x0800,
            "Ignition Calibration Block",
            SegmentClass::Calibration,
        ),
        (
            0x0800,
            0x0A00,
            "Boost Target Calibration",
            SegmentClass::Calibration,
        ),
        (
            0x0A00,
            0x0C00,
            "Torque & Limiter Region",
            SegmentClass::Calibration,
        ),
        (
            0x0C00,
            0x4000,
            "Executable Firmware Code A",
            SegmentClass::Code,
        ),
        (
            0x4000,
            0x8000,
            "Synthetic High-Entropy Region",
            SegmentClass::HighEntropy,
        ),
        (
            0x8000,
            0xC000,
            "Executable Firmware Code B",
            SegmentClass::Code,
        ),
        (
            0xC000,
            0x10000,
            "Tail Pattern / Padding",
            SegmentClass::Blank,
        ),
    ];
    ranges
        .iter()
        .map(|&(start, end, name, class)| {
            let slice = &rom[start..end.min(rom.len())];
            let mapped_tables = defs
                .iter()
                .filter(|d| d.address >= start && d.address < end)
                .count();
            MemorySegment {
                name: name.to_owned(),
                class,
                start,
                end,
                entropy: shannon_entropy(slice),
                mapped_tables,
            }
        })
        .collect()
}

fn analyze_diff_clusters(orig: &[u8], modified: &[u8], defs: &[MapDef]) -> Vec<DiffCluster> {
    let mut clusters = Vec::new();
    let len = orig.len().min(modified.len());
    let mut i = 0;
    while i < len {
        if orig[i] == modified[i] {
            i += 1;
            continue;
        }
        let start = i;
        let mut last_diff = i;
        let mut changed = 0usize;
        let mut max_delta = 0i32;
        let mut sum_abs = 0i64;
        let first_old = orig[i];
        let first_new = modified[i];
        while i < len {
            if orig[i] != modified[i] {
                let d = i32::from(modified[i]) - i32::from(orig[i]);
                changed += 1;
                max_delta = max_delta.max(d.abs());
                sum_abs += i64::from(d.abs());
                last_diff = i;
                i += 1;
            } else if i - last_diff <= 4 {
                i += 1;
            } else {
                break;
            }
        }
        let end = (last_diff + 1).min(len);
        let matched = defs.iter().find(|d| {
            let d_end = d.address + d.rows * d.cols * d.dtype.byte_size();
            start < d_end && end > d.address
        });
        let (label, kind) = if let Some(def) = matched {
            let k = if def.rows == 1 && def.cols == 1 {
                "Scalar"
            } else if def.rows == 1 || def.cols == 1 {
                "Axis 1D"
            } else {
                "Table 2D"
            };
            (def.name.clone(), k)
        } else {
            (format!("Unmapped 0x{start:04X}"), "Raw")
        };
        clusters.push(DiffCluster {
            start,
            end,
            changed_bytes: changed,
            max_delta,
            mean_delta: if changed > 0 {
                sum_abs as f64 / changed as f64
            } else {
                0.0
            },
            label,
            kind,
            first_old,
            first_new,
        });
    }
    clusters
}

fn build_scan_candidates(defs: &[MapDef]) -> Vec<ScanCandidate> {
    defs.iter()
        .take(5)
        .enumerate()
        .map(|(idx, def)| ScanCandidate {
            address: def.address,
            rows: def.rows,
            cols: def.cols,
            dtype: "U16 BE",
            confidence: match idx {
                0 => 96,
                1 => 93,
                2 => 89,
                3 => 86,
                _ => 78,
            },
            label: def.name.clone(),
        })
        .collect()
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
        let defs = build_defs();
        let entries = build_calib_entries(&defs);
        let segments = analyze_segments(&orig_bytes, &defs);
        let diff_clusters = analyze_diff_clusters(&orig_bytes, &mod_bytes, &defs);
        let scan_candidates = build_scan_candidates(&defs);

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
            defs,
            entries,
            telemetry,
            segments,
            diff_clusters,
            scan_candidates,
        }
    }

    pub fn entry_start_for_map(&self, map_index: usize) -> usize {
        self.defs
            .iter()
            .take(map_index)
            .map(|d| d.rows * d.cols)
            .sum()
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
            1 => GridColumn::new("Address", 84).align(CellAlign::Right),
            2 => GridColumn::new("Orig Raw", 80).align(CellAlign::Right),
            3 => GridColumn::new("Scaled Orig", 104).align(CellAlign::Right),
            4 => GridColumn::new("Scaled Mod", 104).align(CellAlign::Right),
            5 => GridColumn::new("Delta", 82).align(CellAlign::Right),
            _ => GridColumn::new("Scaling Eq", 140),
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
                if delta.abs() > 1e-6 {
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
        assert_eq!(
            a.original_sha256,
            "b359edbde3c6818309abdfc1cea6a4102d2040e589394ff024aa4382852e21a2"
        );
        assert_eq!(a.original_crc32, 0xc84a44f6);
        assert_eq!(a.modified_byte_count, 119);
        assert_eq!(a.defs.len(), 7);
        assert!(!a.diff_clusters.is_empty());
        assert_eq!(a.segments.len(), 9);
        assert_eq!(a.scan_candidates.len(), 5);
    }
}
