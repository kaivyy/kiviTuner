use kivi_core::types::{DType, Endian};
use kivi_diff::model::{DiffKind, DiffRegion};
use kivi_diff::report::{
    generate_tuning_compare_html, generate_tuning_compare_markdown, ChangedMapSummary,
    TuningCompareReportInput,
};

#[test]
fn escapes_html_and_renders_tuning_compare_html_and_markdown() {
    let input = TuningCompareReportInput {
        title: "Stage 1 <script>alert(1)</script> & Tune".to_string(),
        base_label: "Stock \"A\"".to_string(),
        tuned_label: "Tuned 'B'".to_string(),
        base_sha256: Some("deadbeef".to_string()),
        tuned_sha256: Some("cafebabe".to_string()),
        total_rom_bytes: 524_288,
        regions: vec![DiffRegion {
            id: "r1".to_string(),
            start_addr: 0x4200,
            end_addr: 0x4210,
            byte_len: 16,
            changed_byte_count: 8,
            max_abs_delta: 4.5,
            mean_delta: 2.0,
            inferred_dtype: DType::U16,
            inferred_endian: Endian::Little,
            classification: DiffKind::Table2D {
                suggested_rows: 4,
                suggested_cols: 4,
            },
        }],
        changed_maps: vec![ChangedMapSummary {
            map_id: "fuel_1".to_string(),
            map_name: "Fuel <VE> & Main".to_string(),
            unit: "%".to_string(),
            changed_cells: 6,
            min_delta: -1.5,
            max_delta: 4.5,
            mean_delta: 1.8,
        }],
    };

    let html = generate_tuning_compare_html(&input);
    assert!(!html.contains("<script>"), "raw <script> must be escaped");
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("Fuel &lt;VE&gt; &amp; Main"));
    assert!(html.contains("0x004200"));

    let md = generate_tuning_compare_markdown(&input);
    assert!(md.contains("Total Changed Bytes"));
    assert!(md.contains("Fuel <VE> & Main"));
    assert!(md.contains("cafebabe"));
}
