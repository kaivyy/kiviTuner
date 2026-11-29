use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, MapDef, Scaling};
use kivituner::commands::rom::extract_matrix_from_mem_with_context;
use kivituner::updater::{
    is_allowed_release_url_strict, sanitize_asset_filename_strict, verify_required_sha256,
};

#[test]
fn rejects_missing_or_mismatched_sha256_and_unsafe_filenames() {
    assert!(verify_required_sha256(None, "abc").is_err());
    assert!(verify_required_sha256(Some("   "), "abc").is_err());
    assert!(verify_required_sha256(Some("deadbeef"), "abc").is_err());
    assert!(verify_required_sha256(Some("abc"), "abc").is_ok());

    assert!(sanitize_asset_filename_strict("kivituner_0.1.3_amd64.deb").is_some());
    assert!(sanitize_asset_filename_strict("bad&calc.exe").is_none());
    assert!(sanitize_asset_filename_strict("a|b.msi").is_none());
    assert!(sanitize_asset_filename_strict("..").is_none());
    assert!(sanitize_asset_filename_strict(".").is_none());
    assert!(sanitize_asset_filename_strict("").is_none());
    assert!(!is_allowed_release_url_strict(
        "https://objects.githubusercontent.com/unrelated/evil.exe"
    ));
    assert!(!is_allowed_release_url_strict(
        "https://release-assets.githubusercontent.com/unrelated/evil.exe"
    ));
    assert!(!is_allowed_release_url_strict(
        "https://github.com/kaivyy/kiviTuner/../../attacker/repo/releases/download/v1/evil.exe"
    ));
    assert!(!is_allowed_release_url_strict(
        "https://github.com/kaivyy/kiviTuner@evil.com/evil.exe"
    ));
    assert!(!is_allowed_release_url_strict(
        "https://github.com/kaivyy/kiviTuner/%2e%2e/attacker/evil.exe"
    ));
    assert!(!is_allowed_release_url_strict(
        "https://github.com/kaivyy/kiviTuner\\evil.exe"
    ));
    assert!(is_allowed_release_url_strict(
        "https://github.com/kaivyy/kiviTuner/releases/download/v0.1.3/kivituner_0.1.3_amd64.deb"
    ));
    assert!(is_allowed_release_url_strict(
        "https://api.github.com/repos/kaivyy/kiviTuner/releases/latest"
    ));
}

#[test]
fn rejects_unbounded_ipc_map_dimensions_before_allocation() {
    let mem = MemoryMap::new(vec![0u8; 256]);
    let huge = MapDef {
        id: "dos".into(),
        name: "dos".into(),
        rows: 1_000_000,
        cols: 1_000_000,
        address: 0,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling::default(),
        x_axis: None::<AxisDef>,
        y_axis: None::<AxisDef>,
        ..Default::default()
    };
    let err = extract_matrix_from_mem_with_context(&huge, &mem, &[], 0).unwrap_err();
    assert!(err.contains("exceeds"), "got: {err}");

    let over_limit = MapDef {
        id: "dos_limit".into(),
        name: "dos_limit".into(),
        rows: 257,
        cols: 256,
        address: 0,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::default(),
        ..Default::default()
    };
    let err2 = extract_matrix_from_mem_with_context(&over_limit, &mem, &[], 0).unwrap_err();
    assert!(err2.contains("exceeds"), "got: {err2}");

    let zero_col_huge = MapDef {
        id: "dos_zero_col".into(),
        name: "dos_zero_col".into(),
        rows: 1_000_000,
        cols: 0,
        address: 0,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::default(),
        ..Default::default()
    };
    let err_zero_col = extract_matrix_from_mem_with_context(&zero_col_huge, &mem, &[], 0).unwrap_err();
    assert!(err_zero_col.contains("exceeds"), "got: {err_zero_col}");

    let zero_row_huge = MapDef {
        id: "dos_zero_row".into(),
        name: "dos_zero_row".into(),
        rows: 0,
        cols: 1_000_000,
        address: 0,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::default(),
        ..Default::default()
    };
    let err_zero_row = extract_matrix_from_mem_with_context(&zero_row_huge, &mem, &[], 0).unwrap_err();
    assert!(err_zero_row.contains("exceeds"), "got: {err_zero_row}");
}

#[test]
fn rejects_out_of_bounds_and_negative_stride_map_corners() {
    let mem = MemoryMap::new(vec![0u8; 64]);
    let oob = MapDef {
        id: "oob".into(),
        name: "oob".into(),
        rows: 8,
        cols: 8,
        address: 16,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling::default(),
        ..Default::default()
    };
    let err = extract_matrix_from_mem_with_context(&oob, &mem, &[], 0).unwrap_err();
    assert!(err.contains("exceeds"), "got: {err}");

    let neg_stride = MapDef {
        id: "neg".into(),
        name: "neg".into(),
        rows: 4,
        cols: 4,
        address: 8,
        dtype: DType::U8,
        endian: Endian::Little,
        major_stride_bits: -64,
        scaling: Scaling::default(),
        ..Default::default()
    };
    let err_neg = extract_matrix_from_mem_with_context(&neg_stride, &mem, &[], 0).unwrap_err();
    assert!(err_neg.contains("exceeds"), "got: {err_neg}");
}
