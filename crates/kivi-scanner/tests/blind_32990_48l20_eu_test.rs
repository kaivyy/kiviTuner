//! Verification of Blind Auto-Mapper v2 against Suzuki 32990-48L20-EU (Denso RH850)
//! plus synthetic regression guards for stratified 2D/1D ranking, flat-map demotion,
//! compact micro-table filtering, and Suzuki RH850 axis/semantic enrichment.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_strict, CorpusResolution, CorpusRunSummary,
    CorpusTestState,
};
use kivi_core::types::{DType, Endian};
use kivi_scanner::blind_automap::{
    blind_v2_candidates_to_tables, enrich_blind_axis_scaling, BlindAxis, BlindTable,
    SuggestedScaling,
};
use kivi_scanner::blind_v2::{
    blind_discover_v2, select_top_blind_v2_candidates, BlindV2Candidate, BlindV2Options,
    DiscoveryStatus,
};
use kivi_scanner::ecu_fingerprint::identify_ecu_rom;
use kivi_scanner::heuristic_scan::scan_rom_16bit_le;
use kivi_scanner::map_classifier::{classify_blind_table, MapClassifierDb};
use kivi_scanner::model::{AxisCandidate, RawTableCandidate};
use kivi_scanner::scorer::score_and_pair_with_min_confidence;
use kivi_scanner::xdf_parse::parse_xdf_xml;

fn ecu_master_path(rel: &str) -> Option<std::path::PathBuf> {
    match resolve_ecu_master_db_strict() {
        CorpusResolution::Available(root) => Some(require_corpus_file(&root, rel)),
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn real_suzuki_32990_48l20_eu_full_blind_accuracy_ranking_and_classification() {
    let Some(rom_48l20) = ecu_master_path("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin") else {
        println!(
            "{}",
            CorpusRunSummary {
                state: CorpusTestState::NotRunExternalCorpus,
                expected: 1,
                discovered: 0,
                valid: 0,
                executed: 0,
                skipped: 0,
                failed: 0,
                missing: 0,
                duplicate_rows_skipped: 0,
            }
            .format_line("blind_32990_48l20_eu")
        );
        return;
    };
    let xdf_48l20 = ecu_master_path("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf")
        .expect("INVALID_FIXTURE: xdf path missing after confirmed ECU_MASTER_DB");

    let rom = std::fs::read(&rom_48l20).expect("read 32990-48L20-EU.bin");
    let xdf_xml = std::fs::read_to_string(&xdf_48l20).expect("read 32990-48L20-EU.xdf");
    let parsed = parse_xdf_xml(&xdf_xml).expect("parse 32990-48L20-EU.xdf");

    let fp = identify_ecu_rom(&rom);
    assert_eq!(fp.manufacturer, "Denso");
    assert_eq!(fp.family, "Suzuki Denso RH850");
    assert!(
        fp.part_numbers.iter().any(|p| p.contains("32990-48L2")),
        "expected 32990-48L2* part number, got {:?}",
        fp.part_numbers
    );

    let mut oracle_2d: HashSet<usize> = HashSet::new();
    let mut oracle_1d_non_ff: HashSet<usize> = HashSet::new();
    let mut oracle_1d_varying: HashSet<usize> = HashSet::new();
    let mut oracle_1d_total = 0usize;
    for t in &parsed.tables {
        let rows = t.y_axis.as_ref().map_or(1, |a| a.index_count);
        let cols = t.x_axis.as_ref().map_or(1, |a| a.index_count);
        if rows > 1 && cols > 1 {
            oracle_2d.insert(t.z_axis.address);
        } else if cols > 1 {
            oracle_1d_total += 1;
            let eb = (t.z_axis.element_size_bits.max(8)) / 8;
            let span = cols * eb;
            let sl = &rom[t.z_axis.address..t.z_axis.address + span];
            if !sl.iter().all(|&b| b == 0xFF) {
                oracle_1d_non_ff.insert(t.z_axis.address);
            }
            if sl.chunks_exact(eb).any(|c| c != &sl[..eb]) {
                oracle_1d_varying.insert(t.z_axis.address);
            }
        }
    }
    assert_eq!(oracle_2d.len(), 333);
    assert_eq!(oracle_1d_total, 458);
    assert_eq!(oracle_1d_non_ff.len(), 449);

    let t0 = Instant::now();
    let cands = blind_discover_v2(
        &rom,
        &BlindV2Options {
            include_curves: true,
            ..BlindV2Options::default()
        },
    );
    let elapsed_ms = t0.elapsed().as_millis();
    assert!(
        elapsed_ms < 2500,
        "RH850 fast-path scan took {elapsed_ms}ms (expected < 2500ms)"
    );

    let cand_2d_addrs: HashSet<usize> = cands
        .iter()
        .filter(|c| !c.is_curve && c.rows > 1)
        .map(|c| c.address)
        .collect();
    let cand_1d_addrs: HashSet<usize> = cands
        .iter()
        .filter(|c| c.is_curve || c.rows <= 1)
        .map(|c| c.address)
        .collect();

    assert_eq!(cand_2d_addrs.len(), 333, "expected zero heuristic 2D noise");
    assert_eq!(
        oracle_2d.difference(&cand_2d_addrs).count(),
        0,
        "2D oracle recall must be 333/333"
    );
    assert_eq!(
        oracle_1d_non_ff.difference(&cand_1d_addrs).count(),
        0,
        "all 449 non-erased 1D curves must be discovered"
    );
    assert_eq!(
        oracle_1d_varying.difference(&cand_1d_addrs).count(),
        0,
        "100% of varying 1D curves must be discovered"
    );

    // Top 200 stratified selection must omit flat tables and keep all main Fuel/Ignition/ETV maps
    let top_200 = select_top_blind_v2_candidates(cands, Some(200), false);
    assert!(!top_200.is_empty() && top_200.len() <= 200);
    assert!(
        top_200.iter().all(|c| !c.is_flat),
        "flat tables must be excluded from default blind shortlist"
    );

    let db = MapClassifierDb::builtin_starter_db();
    let tables = blind_v2_candidates_to_tables(&rom, &top_200, Some(&db));
    assert!(tables.iter().all(|t| !t.is_flat));

    let mut cat_counts: HashMap<String, usize> = HashMap::new();
    let mut iap_fuel_hits = 0usize;
    let mut tps_fuel_hits = 0usize;
    let mut ign_adv_hits = 0usize;
    let mut etv_hits = 0usize;
    let mut rpm_axis_scaled = false;
    let mut iap_axis_scaled = false;
    let mut tps_axis_scaled = false;

    for t in &tables {
        if let Some(cls) = classify_blind_table(t, Some(&rom), &db) {
            *cat_counts.entry(cls.category.clone()).or_insert(0) += 1;
            match cls.rule_id.as_str() {
                "suzuki_rh850_iap_fuel" => iap_fuel_hits += 1,
                "suzuki_rh850_tps_fuel" => tps_fuel_hits += 1,
                "suzuki_rh850_ign_advance" => ign_adv_hits += 1,
                "suzuki_rh850_etv_tbw" => etv_hits += 1,
                _ => {}
            }
        }
        for ax in [t.x_axis.as_ref(), t.y_axis.as_ref()].into_iter().flatten() {
            if ax.suggested_unit == "RPM" && !ax.suggested_values.is_empty() {
                let last = *ax.suggested_values.last().unwrap();
                if (12000.0..=16000.0).contains(&last) {
                    rpm_axis_scaled = true;
                }
            }
            if ax.suggested_unit == "kPa" && !ax.suggested_values.is_empty() {
                iap_axis_scaled = true;
            }
            if ax.suggested_unit == "%" && !ax.suggested_values.is_empty() {
                tps_axis_scaled = true;
            }
        }
    }

    assert_eq!(iap_fuel_hits, 8, "all 8 IAP 50x30 fuel maps must survive");
    assert_eq!(tps_fuel_hits, 8, "all 8 TPS 50x26 fuel maps must survive");
    assert_eq!(ign_adv_hits, 4, "all 4 Ignition Advance 39x23 maps must survive");
    assert!(etv_hits >= 20, "ETV maps must stay separated in Throttle By Wire, got {etv_hits}");
    assert!(cat_counts.contains_key("Throttle By Wire"));
    assert!(cat_counts.contains_key("Fuel & Injection"));
    assert!(cat_counts.contains_key("Ignition & Timing"));
    assert!(rpm_axis_scaled, "RPM X/2.56 axis scaling must be inferred");
    assert!(iap_axis_scaled, "IAP kPa axis scaling must be inferred");
    assert!(tps_axis_scaled, "TPS % axis scaling must be inferred");
}

#[test]
fn stratified_selector_keeps_varying_2d_and_1d_and_drops_flat_flood() {
    let mut cands = Vec::new();
    for i in 0..150usize {
        cands.push(BlindV2Candidate {
            address: 0x10000 + i * 0x100,
            rows: 39,
            cols: 23,
            elem_bytes: 2,
            little_endian: true,
            dtype_label: "u16_le".to_string(),
            is_curve: false,
            is_flat: true,
            x_axis: None,
            y_axis: None,
            smoothness: 1.0,
            p23: None,
            quality_score: 0.01,
            status: DiscoveryStatus::StructurallySupported,
            detection_source: "denso_rh850_descriptor(u16_le)".to_string(),
            diagnostics: Default::default(),
        });
    }
    for i in 0..200usize {
        cands.push(BlindV2Candidate {
            address: 0x50000 + i * 0x40,
            rows: 1,
            cols: 21,
            elem_bytes: 2,
            little_endian: true,
            dtype_label: "u16_le".to_string(),
            is_curve: true,
            is_flat: false,
            x_axis: None,
            y_axis: None,
            smoothness: 0.08,
            p23: None,
            quality_score: 40.0 + i as f64 * 0.1,
            status: DiscoveryStatus::StructurallySupported,
            detection_source: "denso_rh850_curve_descriptor(u16_le)".to_string(),
            diagnostics: Default::default(),
        });
    }
    for i in 0..40usize {
        cands.push(BlindV2Candidate {
            address: 0x90000 + i * 0x800,
            rows: 16,
            cols: 16,
            elem_bytes: 2,
            little_endian: true,
            dtype_label: "u16_le".to_string(),
            is_curve: false,
            is_flat: false,
            x_axis: None,
            y_axis: None,
            smoothness: 0.12,
            p23: None,
            quality_score: 8000.0 + i as f64 * 10.0,
            status: DiscoveryStatus::StructurallySupported,
            detection_source: "denso_rh850_descriptor(u16_le)".to_string(),
            diagnostics: Default::default(),
        });
    }

    let picked = select_top_blind_v2_candidates(cands, Some(60), false);
    assert_eq!(picked.len(), 60);
    assert_eq!(picked.iter().filter(|c| c.is_flat).count(), 0);
    assert_eq!(picked.iter().filter(|c| !c.is_curve).count(), 40);
    assert_eq!(picked.iter().filter(|c| c.is_curve).count(), 20);
}

#[test]
fn tightens_fuel_overlabeling_and_enriches_suzuki_axes() {
    let raw_small = RawTableCandidate {
        start_addr: 0x200,
        end_addr: 0x220,
        rows: 4,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        avg_similarity: 0.96,
        min_val: 100.0,
        max_val: 5000.0,
    };
    let scored = score_and_pair_with_min_confidence(vec![raw_small], &[] as &[AxisCandidate], 30);
    assert_eq!(scored.len(), 1);
    assert_eq!(scored[0].category_hint, "Compact Tables");

    // 4x4 high-range 16-bit ramp must NOT be labeled Base Fuel Injection Table
    let mut rom = vec![0u8; 64];
    for r in 0..4usize {
        for c in 0..4usize {
            let v = (4000 + r * 200 + c * 150) as u16;
            let o = (r * 4 + c) * 2;
            rom[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let hw = scan_rom_16bit_le(&rom, &[4], 4, 4);
    for m in hw {
        assert_ne!(m.category, "Fuel");
    }

    let db = MapClassifierDb::builtin_starter_db();
    let flat_tbl = BlindTable {
        address: 0x1000,
        rows: 21,
        cols: 10,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 4096.0,
        raw_max: 4096.0,
        matrix: vec![vec![4096.0; 10]; 21],
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".into(),
            unit: String::new(),
            decimals: 0,
            rationale: "flat".into(),
        },
        label: "Flat".into(),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "test".into(),
        is_flat: true,
        quality_score: 0.01,
    };
    let cls_flat = classify_blind_table(&flat_tbl, None, &db).unwrap();
    assert_eq!(cls_flat.category, "Unused & Flat");

    // High-range ETV table (0..43463) must NOT falsely match Fuel / Injection Map (ms)
    let mut high_mat = vec![vec![100.0; 10]; 10];
    high_mat[9][9] = 43463.0;
    let high_tbl = BlindTable {
        raw_min: 100.0,
        raw_max: 43463.0,
        matrix: high_mat,
        is_flat: false,
        ..flat_tbl
    };
    let cls_high = classify_blind_table(&high_tbl, None, &db).unwrap();
    assert_ne!(cls_high.category, "Fuel & Injection");

    let mut rpm_ax = BlindAxis {
        address: 0x2000,
        points: 10,
        is_16bit: true,
        little_endian: true,
        values: (0..10).map(|i| (5632 + i * 1280) as f64).collect(),
        suggested_name: String::new(),
        suggested_unit: String::new(),
        suggested_equation: String::new(),
        suggested_decimals: 0,
        suggested_values: Vec::new(),
    };
    enrich_blind_axis_scaling(&mut rpm_ax, true);
    assert_eq!(rpm_ax.suggested_unit, "RPM");
    assert_eq!(rpm_ax.suggested_equation, "X/2.56");
    assert!((rpm_ax.suggested_values[0] - 2200.0).abs() < 1e-6);
}
