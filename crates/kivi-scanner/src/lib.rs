pub mod damos_parse;
pub mod definition_compatibility;
pub mod denso;
pub mod denso_descriptor_maps;
pub mod dtc_table_scan;
pub mod ecu_fingerprint;
pub mod firmware_containers;
pub mod a2l_parse;
pub mod coherence;
pub mod confidence_provenance;
pub mod ecu_families_ext;
pub mod auto_port;
pub mod axis_detector;
pub mod axis_pair;
pub mod axis_anchored;
pub mod blind_automap;
pub mod blind_v2;
pub mod blind_v3;
pub mod boundary_snap;
pub mod calibration_script;
pub mod code_xref;
pub mod curve_scan;
pub mod heuristic_scan;
pub mod heuristic_score;
pub mod kp_parse;
pub mod a2l_export;
pub mod definition_generator;
pub mod definition_verifier;
pub mod limiter_scan;
pub mod map_classifier;
pub mod map_confirmation;
pub mod map_identity;
pub mod map_quality;
pub mod mcu_arch;
pub mod mcu_verification;
pub mod telemetry_corroboration;
pub mod workspace_reconcile;
pub mod model;
pub mod nms_score;
pub mod oracle_audit;
pub mod p23_descriptors;
pub mod pair_verify;
pub mod pointer_snap;
pub mod pattern_search;
pub mod phase2_benchmark;
pub mod phase2b_closure;
pub mod regression_benchmark;
pub mod scan_metrics;
pub mod rom_identity;
pub mod rom_memory_map;
pub mod rule_distiller;
pub mod rule_distiller_taxonomy;
pub mod scorer;
pub mod similar_maps;
pub mod stock_registry;
pub mod structural_diagnostics;
pub mod table_detector;
pub mod table_split;
pub mod zero_xdf_prefilter;
pub mod xdf_export;
pub mod xdf_parse;
pub mod zero_xdf_scan;

pub use axis_detector::*;
pub use axis_anchored::*;
pub use blind_automap::*;
pub use heuristic_scan::*;
pub use heuristic_score::*;
pub use limiter_scan::*;
pub use model::*;
pub use pattern_search::*;
pub use scorer::*;
pub use table_detector::*;
pub use zero_xdf_prefilter::*;
pub use xdf_export::*;
pub use xdf_parse::*;
pub use zero_xdf_scan::*;

/// Caps Rayon's global worker pool so desktop scans do not spin up 16+ worker
/// stacks and per-thread arenas on high-core-count CPUs. Safe to call
/// multiple times; only the first initialization takes effect.
pub fn configure_scanner_thread_pool(max_threads: usize) {
    let clamped = max_threads.clamp(1, 8);
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(clamped))
        .unwrap_or(clamped);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global();
}

pub fn scan_rom(rom: &[u8], sensitivity: ScannerSensitivity) -> Vec<DetectedMapCandidate> {
    scan_rom_with_options(rom, sensitivity.min_confidence(), None)
}

pub fn scan_rom_with_options(
    rom: &[u8],
    min_confidence: u8,
    pitches: Option<&[usize]>,
) -> Vec<DetectedMapCandidate> {
    let axes = detect_axes(rom);
    let min_rows = if min_confidence >= 85 {
        6
    } else if min_confidence >= 70 {
        5
    } else {
        4
    };
    let min_similarity = 0.80;
    let candidate_pitches = pitches.unwrap_or(DEFAULT_PITCHES);
    let raw_tables = detect_periodic_tables(rom, candidate_pitches, min_similarity, min_rows);
    score_and_pair_with_min_confidence(raw_tables, &axes, min_confidence)
}
