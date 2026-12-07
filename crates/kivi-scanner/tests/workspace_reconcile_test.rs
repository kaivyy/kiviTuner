use std::collections::BTreeMap;

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, MapDef, MapKind, Scaling};
use kivi_scanner::workspace_reconcile::{
    apply_field_edit_invalidation, compute_map_field_invalidations,
    compute_workspace_canonical_key, invalidate_verification_for_rom_edits,
    reconcile_workspace_maps, resolve_map_conflict, stamp_workspace_verification, ImportSourceMeta,
    ReconcileMode,
};

fn mk_map(
    id: &str,
    name: &str,
    addr: usize,
    rows: usize,
    cols: usize,
    dtype: DType,
    endian: Endian,
    origin: Option<&str>,
) -> MapDef {
    MapDef {
        id: id.to_string(),
        name: name.to_string(),
        category: "Ignition".to_string(),
        address: addr,
        rows,
        cols,
        dtype,
        endian,
        scaling: Scaling {
            equation: "X*0.5".to_string(),
            unit: "deg".to_string(),
            decimals: 1,
        },
        origin: origin.map(ToString::to_string),
        ..Default::default()
    }
}

fn rom_sample() -> Vec<u8> {
    vec![0x42u8; 0x4000]
}

#[test]
fn wr_01_blind_v3_and_xdf_converge_identically_in_both_import_orders() {
    let rom = rom_sample();
    let blind = mk_map(
        "blind_v3_001000_8x8_u16_le",
        "Auto Table @0x1000",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );
    let xdf = mk_map(
        "map_1000",
        "Main Spark Advance",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let meta_blind = ImportSourceMeta::new("blind_v3", "Blind V3 Scan", "blind_v3", None, false);
    let meta_xdf = ImportSourceMeta::new(
        "xdf:main.xdf",
        "main.xdf",
        "xdf",
        Some("sha_xdf_1".to_string()),
        true,
    );

    // Order A: Blind V3 -> XDF
    let step_a1 = reconcile_workspace_maps(
        Vec::new(),
        vec![blind.clone()],
        &meta_blind,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let step_a2 = reconcile_workspace_maps(
        step_a1.maps,
        vec![xdf.clone()],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );

    // Order B: XDF -> Blind V3
    let step_b1 = reconcile_workspace_maps(
        Vec::new(),
        vec![xdf],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let step_b2 = reconcile_workspace_maps(
        step_b1.maps,
        vec![blind],
        &meta_blind,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );

    assert_eq!(step_a2.maps.len(), 1);
    assert_eq!(step_b2.maps.len(), 1);
    let ma = &step_a2.maps[0];
    let mb = &step_b2.maps[0];
    assert_eq!(ma.id, mb.id);
    assert_eq!(ma.name, "Main Spark Advance");
    assert_eq!(ma.name, mb.name);
    assert_eq!(ma.canonical_key, mb.canonical_key);
    assert_eq!(ma.source_records.len(), 2);
    assert_eq!(mb.source_records.len(), 2);
    assert_eq!(ma.source_records[0].source_id, mb.source_records[0].source_id);
    assert_eq!(ma.source_records[1].source_id, mb.source_records[1].source_id);
    assert!(ma.conflict_records.is_empty());
}

#[test]
fn wr_02_conflicting_datatype_endian_or_axis_is_never_merged_and_records_field_diffs() {
    let rom = rom_sample();
    let mut blind = mk_map(
        "blind_v3_001000_16x12",
        "Blind Hypothesis",
        0x1000,
        16,
        12,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );
    blind.x_axis = Some(AxisDef {
        address: 0x0500,
        length: 12,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    });

    let mut xdf = mk_map(
        "map_1000",
        "XDF Interpretation",
        0x1000,
        16,
        12,
        DType::U8,
        Endian::Big,
        Some("definition"),
    );
    xdf.x_axis = Some(AxisDef {
        address: 0x0600,
        length: 12,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    });

    let meta_blind = ImportSourceMeta::new("blind_v3", "Blind V3 Scan", "blind_v3", None, false);
    let meta_xdf = ImportSourceMeta::new("xdf:alt.xdf", "alt.xdf", "xdf", Some("s1".into()), true);

    let r1 = reconcile_workspace_maps(
        Vec::new(),
        vec![blind],
        &meta_blind,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let r2 = reconcile_workspace_maps(
        r1.maps,
        vec![xdf],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );

    assert_eq!(r2.maps.len(), 2);
    assert!(r2.conflict_count >= 1);
    let blind_id = r2.maps[0].id.clone();
    let blind_item = &r2.maps[0];
    let xdf_item = &r2.maps[1];
    assert_eq!(blind_item.conflict_records.len(), 1);
    assert_eq!(xdf_item.conflict_records.len(), 1);
    assert!(!blind_item.conflict_records[0].resolved);
    let fields: Vec<&str> = blind_item.conflict_records[0]
        .field_diffs
        .iter()
        .map(|d| d.field.as_str())
        .collect();
    assert!(fields.contains(&"dtype"));
    assert!(fields.contains(&"endian"));
    assert!(fields.contains(&"x_axis"));

    // Resolve explicitly choosing XDF without keeping alternate
    let mut maps = r2.maps;
    let resolved = resolve_map_conflict(
        &mut maps,
        &blind_id,
        "xdf:alt.xdf",
        false,
        Some(&rom),
        0,
        2,
        3,
    )
    .expect("resolve conflict");
    assert_eq!(maps.len(), 1);
    assert_eq!(resolved.dtype, DType::U8);
    assert_eq!(resolved.endian, Endian::Big);
    assert_eq!(resolved.source_records.len(), 2);
    assert!(resolved.conflict_records.iter().all(|c| c.resolved));
}

#[test]
fn wr_03_multi_xdf_a2l_damos_merge_and_idempotent_or_modified_reimport() {
    let rom = rom_sample();
    let xdf1 = mk_map(
        "map_1000",
        "Base Fuel",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let a2l = mk_map(
        "a2l-IgnSpark",
        "IgnSpark",
        0x1800,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let a2l_v2 = mk_map(
        "a2l-IgnSparkV2",
        "IgnSparkV2",
        0x2200,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );

    let m_xdf = ImportSourceMeta::new("xdf:one.xdf", "one.xdf", "xdf", Some("hx1".into()), true);
    let m_a2l_1 = ImportSourceMeta::new("a2l:main.a2l", "main.a2l", "a2l", Some("ha1".into()), true);
    let m_a2l_2 = ImportSourceMeta::new("a2l:main.a2l", "main.a2l", "a2l", Some("ha2".into()), true);

    let s1 = reconcile_workspace_maps(
        Vec::new(),
        vec![xdf1],
        &m_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let s2 = reconcile_workspace_maps(
        s1.maps,
        vec![a2l.clone()],
        &m_a2l_1,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    assert_eq!(s2.maps.len(), 2);

    // Repeat same (source_id, source_sha256): strictly idempotent
    let s3 = reconcile_workspace_maps(
        s2.maps,
        vec![a2l],
        &m_a2l_1,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    assert_eq!(s3.maps.len(), 2);
    assert_eq!(s3.idempotent_count, 1);

    // Re-import modified A2L content: removes stale old A2L map, keeps XDF intact, adds new A2L map
    let s4 = reconcile_workspace_maps(
        s3.maps,
        vec![a2l_v2],
        &m_a2l_2,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    assert_eq!(s4.maps.len(), 2);
    assert_eq!(s4.removed_stale_count, 1);
    assert!(s4.maps.iter().any(|m| m.name == "Base Fuel"));
    assert!(s4.maps.iter().any(|m| m.name == "IgnSparkV2"));
    assert!(!s4.maps.iter().any(|m| m.name == "IgnSpark"));
}

#[test]
fn wr_04_same_name_different_layout_and_same_dims_different_axis_and_verification_invalidation() {
    let rom = rom_sample();
    let bank_a = mk_map(
        "m1",
        "Fuel Target",
        0x1000,
        6,
        6,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let bank_b = mk_map(
        "m1",
        "Fuel Target",
        0x2000,
        8,
        8,
        DType::U8,
        Endian::Big,
        Some("definition"),
    );
    let m1 = ImportSourceMeta::new("xdf:a.xdf", "a.xdf", "xdf", Some("s1".into()), true);
    let m2 = ImportSourceMeta::new("xdf:b.xdf", "b.xdf", "xdf", Some("s2".into()), true);

    let r1 = reconcile_workspace_maps(Vec::new(), vec![bank_a], &m1, Some(&rom), 0, ReconcileMode::Merge);
    let r2 = reconcile_workspace_maps(r1.maps, vec![bank_b], &m2, Some(&rom), 0, ReconcileMode::Merge);
    // Distinct addresses + layouts kept separate with unique workspace IDs
    assert_eq!(r2.maps.len(), 2);
    assert_ne!(r2.maps[0].id, r2.maps[1].id);
    assert_ne!(
        compute_workspace_canonical_key(&r2.maps[0], Some(&rom), 0),
        compute_workspace_canonical_key(&r2.maps[1], Some(&rom), 0)
    );

    // Stamp verification at rev (1, 1) and test field invalidation + ROM range invalidation
    let mut maps = r2.maps;
    let mut verdicts = BTreeMap::new();
    verdicts.insert(maps[0].id.clone(), ("smooth".to_string(), "Verified".to_string()));
    verdicts.insert(maps[1].id.clone(), ("smooth".to_string(), "Verified".to_string()));
    stamp_workspace_verification(&mut maps, &verdicts, 1, 1, Some("romsha1"));
    assert_eq!(maps[0].verification_stamp.as_ref().unwrap().stale, false);

    // Editing dtype invalidates PayloadInterpretation & Datatype, archiving prior pass into history
    let old_0 = maps[0].clone();
    maps[0].dtype = DType::U8;
    apply_field_edit_invalidation(&old_0, &mut maps[0], 1, 2);
    let st0 = maps[0].verification_stamp.as_ref().unwrap();
    assert!(st0.stale);
    assert_eq!(st0.status, "stale");
    assert_eq!(st0.history.len(), 1);
    assert_eq!(st0.history[0].status, "smooth");

    let (reasons, dims) = compute_map_field_invalidations(&old_0, &maps[0]);
    assert!(reasons.contains(&"dtype_changed".to_string()));
    assert!(dims.contains(&"Datatype".to_string()));

    // ROM byte edit only overlapping map 1 (`0x2000..`) marks map 1 stale
    invalidate_verification_for_rom_edits(&mut maps, &[(0x2004, 0x2006)], 2, Some("romsha2"), 2);
    let st1 = maps[1].verification_stamp.as_ref().unwrap();
    assert!(st1.stale);
    assert!(st1.stale_reasons.contains(&"rom_bytes_changed".to_string()));
}

#[test]
fn wr_05_multi_xdf_and_a2l_non_destructive_merge() {
    let rom = rom_sample();
    let xdf_a = mk_map("xdf_a_fuel", "Fuel Target", 0x1000, 8, 8, DType::U16, Endian::Little, Some("definition"));
    let xdf_b = mk_map("xdf_b_ign", "Ignition Base", 0x1400, 8, 8, DType::U16, Endian::Little, Some("definition"));
    let a2l_c = mk_map("a2l_boost", "Boost Limit", 0x1800, 4, 4, DType::U16, Endian::Big, Some("definition"));
    let a2l_match = mk_map("a2l_fuel_dup", "Fuel Target A2L", 0x1000, 8, 8, DType::U16, Endian::Little, Some("definition"));

    let meta_xdf_a = ImportSourceMeta::new("xdf:a.xdf", "a.xdf", "xdf", Some("sha_a".into()), true);
    let meta_xdf_b = ImportSourceMeta::new("xdf:b.xdf", "b.xdf", "xdf", Some("sha_b".into()), true);
    let meta_a2l = ImportSourceMeta::new("a2l:cal.a2l", "cal.a2l", "a2l", Some("sha_a2l".into()), true);

    let r1 = reconcile_workspace_maps(Vec::new(), vec![xdf_a], &meta_xdf_a, Some(&rom), 0, ReconcileMode::Merge);
    let r2 = reconcile_workspace_maps(r1.maps, vec![xdf_b], &meta_xdf_b, Some(&rom), 0, ReconcileMode::Merge);
    let r3 = reconcile_workspace_maps(r2.maps, vec![a2l_c, a2l_match], &meta_a2l, Some(&rom), 0, ReconcileMode::Merge);

    assert_eq!(r3.maps.len(), 3);
    assert_eq!(r3.conflict_count, 0);
    let fuel = r3.maps.iter().find(|m| m.address == 0x1000).unwrap();
    assert_eq!(fuel.source_records.len(), 2);
    assert!(fuel.source_records.iter().any(|s| s.source_format == "xdf"));
    assert!(fuel.source_records.iter().any(|s| s.source_format == "a2l"));
}

#[test]
fn wr_06_authoritative_scaling_conflict_and_keep_alternate_true() {
    let rom = rom_sample();
    let mut xdf = mk_map("xdf_map", "Lambda Target", 0x1200, 4, 4, DType::U16, Endian::Little, Some("definition"));
    xdf.scaling = Scaling {
        equation: "X * 0.001".to_string(),
        unit: "lambda".to_string(),
        decimals: 3,
    };
    let mut a2l = mk_map("a2l_map", "AFR Target", 0x1200, 4, 4, DType::U16, Endian::Little, Some("definition"));
    a2l.scaling = Scaling {
        equation: "X * 0.0147".to_string(),
        unit: "AFR".to_string(),
        decimals: 2,
    };

    let m_xdf = ImportSourceMeta::new("xdf:tune.xdf", "tune.xdf", "xdf", Some("sx".into()), true);
    let m_a2l = ImportSourceMeta::new("a2l:oem.a2l", "oem.a2l", "a2l", Some("sa".into()), true);

    let r1 = reconcile_workspace_maps(Vec::new(), vec![xdf], &m_xdf, Some(&rom), 0, ReconcileMode::Merge);
    let r2 = reconcile_workspace_maps(r1.maps, vec![a2l], &m_a2l, Some(&rom), 0, ReconcileMode::Merge);

    assert_eq!(r2.maps.len(), 2);
    assert!(r2.conflict_count >= 1);
    let target_id = r2.maps[0].id.clone();

    let mut maps = r2.maps;
    resolve_map_conflict(&mut maps, &target_id, "a2l:oem.a2l", true, Some(&rom), 0, 1, 2)
        .expect("resolve keeping alternate");
    assert_eq!(maps.len(), 2);
    assert!(maps.iter().all(|m| m.conflict_records.iter().all(|c| c.resolved)));
    let resolved_primary = maps.iter().find(|m| m.id == target_id).unwrap();
    assert_eq!(resolved_primary.scaling.unit, "AFR");
    assert!(resolved_primary
        .source_records
        .iter()
        .any(|s| s.source_id == "a2l:oem.a2l" && s.is_active));
}

#[test]
fn wr_07_replace_definition_origin_vs_replace_all() {
    let rom = rom_sample();
    let existing = vec![
        mk_map("def_old", "Old XDF", 0x1000, 4, 4, DType::U8, Endian::Little, Some("definition")),
        mk_map("v3_tbl_1200", "Blind V3", 0x1200, 4, 4, DType::U8, Endian::Little, Some("blind_v3")),
        mk_map("map_custom_1400", "Custom", 0x1400, 4, 4, DType::U8, Endian::Little, Some("custom")),
        mk_map("zero_tbl_1600", "Zero XDF", 0x1600, 4, 4, DType::U8, Endian::Little, Some("zero_xdf")),
        mk_map("diff_1800", "Diff", 0x1800, 4, 4, DType::U8, Endian::Little, Some("diff_inferred")),
    ];
    let def_new = mk_map("def_new", "New XDF", 0x2000, 4, 4, DType::U8, Endian::Little, Some("definition"));
    let meta = ImportSourceMeta::new("xdf:new.xdf", "new.xdf", "xdf", Some("snew".into()), true);

    let rep_def = reconcile_workspace_maps(
        existing.clone(),
        vec![def_new.clone()],
        &meta,
        Some(&rom),
        0,
        ReconcileMode::ReplaceDefinitionOrigin,
    );
    assert_eq!(rep_def.removed_stale_count, 1);
    assert_eq!(rep_def.maps.len(), 5);
    assert!(!rep_def.maps.iter().any(|m| m.id == "def_old"));
    assert!(rep_def.maps.iter().any(|m| m.id == "v3_tbl_1200"));
    assert!(rep_def.maps.iter().any(|m| m.id == "map_custom_1400"));
    assert!(rep_def.maps.iter().any(|m| m.id == "zero_tbl_1600"));
    assert!(rep_def.maps.iter().any(|m| m.id == "diff_1800"));

    let rep_all = reconcile_workspace_maps(
        existing,
        vec![def_new],
        &meta,
        Some(&rom),
        0,
        ReconcileMode::ReplaceAll,
    );
    assert_eq!(rep_all.maps.len(), 1);
    assert_eq!(rep_all.maps[0].id, "def_new");
    assert!(rep_all.maps[0].canonical_key.is_some());
}

#[test]
fn wr_08_non_material_edits_keep_stamp_while_material_edits_invalidate() {
    let mut base = mk_map("m_ed", "Fuel Main", 0x1000, 4, 4, DType::U16, Endian::Little, Some("definition"));
    base.x_axis = Some(AxisDef {
        address: 0x0400,
        length: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    });
    let mut maps = vec![base.clone()];
    let mut verdicts = BTreeMap::new();
    verdicts.insert("m_ed".to_string(), ("smooth".to_string(), "OK".to_string()));
    stamp_workspace_verification(&mut maps, &verdicts, 1, 1, Some("rom1"));

    // Cosmetic note / visibility / UI step edits must NOT invalidate verification stamp
    let prev = maps[0].clone();
    maps[0].description = "Updated user note".to_string();
    maps[0].vis_level = 3;
    maps[0].fine_step = Some(0.1);
    apply_field_edit_invalidation(&prev, &mut maps[0], 1, 2);
    assert!(!maps[0].verification_stamp.as_ref().unwrap().stale);

    // Name / category edit invalidates Metadata & Classification/Semantic
    let prev = maps[0].clone();
    maps[0].name = "Fuel Main Renamed".to_string();
    maps[0].category = "Fuel / Base".to_string();
    apply_field_edit_invalidation(&prev, &mut maps[0], 1, 3);
    let stamp = maps[0].verification_stamp.as_ref().unwrap();
    assert!(stamp.stale);
    assert!(stamp.stale_reasons.contains(&"display_name_changed".to_string()));
    assert!(stamp.stale_reasons.contains(&"category_changed".to_string()));
    assert!(stamp.invalidated_dimensions.contains(&"Metadata".to_string()));
    assert!(stamp.invalidated_dimensions.contains(&"Classification".to_string()));

    // Scaling equation edit invalidates ConversionScaling & Plausibility
    stamp_workspace_verification(&mut maps, &verdicts, 1, 4, Some("rom1"));
    let prev = maps[0].clone();
    maps[0].scaling.equation = "X * 0.25".to_string();
    apply_field_edit_invalidation(&prev, &mut maps[0], 1, 5);
    let stamp = maps[0].verification_stamp.as_ref().unwrap();
    assert!(stamp.stale);
    assert!(stamp.stale_reasons.contains(&"scaling_or_unit_changed".to_string()));
    assert!(stamp.invalidated_dimensions.contains(&"ConversionScaling".to_string()));

    // Re-stamp then mutate axis address -> invalidates AxisVerification
    stamp_workspace_verification(&mut maps, &verdicts, 1, 6, Some("rom1"));
    let prev = maps[0].clone();
    maps[0].x_axis.as_mut().unwrap().address = 0x0500;
    apply_field_edit_invalidation(&prev, &mut maps[0], 1, 7);
    let stamp = maps[0].verification_stamp.as_ref().unwrap();
    assert!(stamp.stale);
    assert!(stamp.stale_reasons.contains(&"axis_changed".to_string()));
    assert!(stamp.invalidated_dimensions.contains(&"AxisVerification".to_string()));
}

#[test]
fn wr_09_rom_byte_invalidation_checks_both_data_and_rom_backed_axis_spans() {
    let mut map_a = mk_map("ma", "Map A", 0x1000, 4, 4, DType::U16, Endian::Little, Some("definition"));
    map_a.x_axis = Some(AxisDef {
        address: 0x0400,
        length: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    });
    let map_b = mk_map("mb", "Map B", 0x2000, 4, 4, DType::U16, Endian::Little, Some("definition"));
    let mut maps = vec![map_a, map_b];
    let mut verdicts = BTreeMap::new();
    verdicts.insert("ma".to_string(), ("smooth".to_string(), "OK".to_string()));
    verdicts.insert("mb".to_string(), ("smooth".to_string(), "OK".to_string()));
    stamp_workspace_verification(&mut maps, &verdicts, 1, 1, Some("rom1"));

    // Edit at unrelated address leaves both stamps clean
    invalidate_verification_for_rom_edits(&mut maps, &[(0x0100, 0x0104)], 2, Some("rom2"), 1);
    assert!(!maps[0].verification_stamp.as_ref().unwrap().stale);
    assert!(!maps[1].verification_stamp.as_ref().unwrap().stale);

    // Edit touching Map A's ROM-backed X axis (`0x0400..0x0408`) marks ONLY Map A stale
    invalidate_verification_for_rom_edits(&mut maps, &[(0x0402, 0x0404)], 3, Some("rom3"), 1);
    assert!(maps[0].verification_stamp.as_ref().unwrap().stale);
    assert!(!maps[1].verification_stamp.as_ref().unwrap().stale);
}

#[test]
fn wr_10_merge_incremental_reconciles_without_duplicate_and_preserves_siblings() {
    let rom = rom_sample();
    let xdf = mk_map(
        "map_1000",
        "Main Spark Advance",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let blind_match = mk_map(
        "blind_v3_001000_8x8_u16_le",
        "Auto Table @0x1000",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );
    let blind_other_1 = mk_map(
        "blind_v3_002000_4x4_u16_le",
        "Auto Table @0x2000",
        0x2000,
        4,
        4,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );
    let blind_other_2 = mk_map(
        "blind_v3_003000_4x4_u16_le",
        "Auto Table @0x3000",
        0x3000,
        4,
        4,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );

    let meta_xdf = ImportSourceMeta::new(
        "xdf:main.xdf",
        "main.xdf",
        "xdf",
        Some("sha_xdf_1".to_string()),
        true,
    );
    let meta_blind_inc =
        ImportSourceMeta::new("blind_v3:abc", "Blind Auto V3", "blind_v3", None, false);

    let s1 = reconcile_workspace_maps(
        Vec::new(),
        vec![xdf],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let s2 = reconcile_workspace_maps(
        s1.maps,
        vec![blind_match.clone()],
        &meta_blind_inc,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    assert_eq!(s2.maps.len(), 1);
    assert_eq!(s2.maps[0].id, "map_1000");
    assert_eq!(s2.maps[0].source_records.len(), 2);
    assert!(s2.maps[0]
        .source_records
        .iter()
        .any(|r| r.source_id == "xdf:main.xdf" && r.is_active));

    // Re-adding the exact same Blind V3 card must stay idempotent with zero duplicates.
    let s3 = reconcile_workspace_maps(
        s2.maps,
        vec![blind_match],
        &meta_blind_inc,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    assert_eq!(s3.maps.len(), 1);

    // Clicking Add Map on two separate Blind V3 cards sequentially must keep BOTH cards.
    let s4 = reconcile_workspace_maps(
        s3.maps,
        vec![blind_other_1],
        &meta_blind_inc,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    let s5 = reconcile_workspace_maps(
        s4.maps,
        vec![blind_other_2],
        &meta_blind_inc,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    assert_eq!(s5.maps.len(), 3);
    assert!(s5.maps.iter().any(|m| m.address == 0x2000));
    assert!(s5.maps.iter().any(|m| m.address == 0x3000));

    // Following up with Load All (ReconcileMode::Merge with sha256) merges cleanly,
    // and subsequent MergeIncremental does not wipe the recorded source_sha256.
    let meta_blind_full = ImportSourceMeta::new(
        "blind_v3:abc",
        "Blind Auto V3",
        "blind_v3",
        Some("rom_sha_full".to_string()),
        false,
    );
    let s6 = reconcile_workspace_maps(
        s5.maps,
        vec![
            mk_map(
                "blind_v3_001000_8x8_u16_le",
                "Auto Table @0x1000",
                0x1000,
                8,
                8,
                DType::U16,
                Endian::Little,
                Some("blind_v3"),
            ),
            mk_map(
                "blind_v3_002000_4x4_u16_le",
                "Auto Table @0x2000",
                0x2000,
                4,
                4,
                DType::U16,
                Endian::Little,
                Some("blind_v3"),
            ),
            mk_map(
                "blind_v3_003000_4x4_u16_le",
                "Auto Table @0x3000",
                0x3000,
                4,
                4,
                DType::U16,
                Endian::Little,
                Some("blind_v3"),
            ),
        ],
        &meta_blind_full,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    assert_eq!(s6.maps.len(), 3);
    let blind_src_sha = s6.maps[0]
        .source_records
        .iter()
        .find(|r| r.source_id == "blind_v3:abc")
        .and_then(|r| r.source_sha256.as_deref());
    assert_eq!(blind_src_sha, Some("rom_sha_full"));

    let s7 = reconcile_workspace_maps(
        s6.maps,
        vec![mk_map(
            "blind_v3_001000_8x8_u16_le",
            "Auto Table @0x1000",
            0x1000,
            8,
            8,
            DType::U16,
            Endian::Little,
            Some("blind_v3"),
        )],
        &meta_blind_inc,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    assert_eq!(s7.maps.len(), 3);
    let preserved_sha = s7.maps[0]
        .source_records
        .iter()
        .find(|r| r.source_id == "blind_v3:abc")
        .and_then(|r| r.source_sha256.as_deref());
    assert_eq!(preserved_sha, Some("rom_sha_full"));
}

#[test]
fn wr_11_merge_incremental_attaches_symmetric_conflicts_for_mismatched_endian() {
    let rom = rom_sample();
    let xdf = mk_map(
        "map_1000",
        "Main Spark Advance",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let blind_be = mk_map(
        "blind_v3_001000_8x8_u16_be",
        "Auto Table BE @0x1000",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Big,
        Some("blind_v3"),
    );
    let meta_xdf = ImportSourceMeta::new("xdf:main.xdf", "main.xdf", "xdf", None, true);
    let meta_blind = ImportSourceMeta::new("blind_v3:abc", "Blind Auto V3", "blind_v3", None, false);

    let s1 = reconcile_workspace_maps(
        Vec::new(),
        vec![xdf],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );
    let s2 = reconcile_workspace_maps(
        s1.maps,
        vec![blind_be],
        &meta_blind,
        Some(&rom),
        0,
        ReconcileMode::MergeIncremental,
    );
    assert_eq!(s2.maps.len(), 2);
    assert!(!s2.maps[0].conflict_records.is_empty());
    assert!(!s2.maps[1].conflict_records.is_empty());
    assert_eq!(s2.maps[0].conflict_records[0].other_map_id, s2.maps[1].id);
    assert_eq!(s2.maps[1].conflict_records[0].other_map_id, s2.maps[0].id);
}

#[test]
fn wr_12_single_xdf_overlapping_maps_never_self_conflict_or_drop() {
    let rom = rom_sample();
    let table_wide = mk_map(
        "xdf_table_main",
        "Main Spark Table",
        0x1000,
        8,
        8,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    let mut scalar_alias = mk_map(
        "xdf_scalar_cell",
        "Base Idle Spark Scalar",
        0x1004,
        1,
        1,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    scalar_alias.kind = MapKind::Constant;

    let mut flag_bit = mk_map(
        "xdf_flag_bit",
        "Idle Advance Enable Flag",
        0x1000,
        1,
        1,
        DType::U8,
        Endian::Little,
        Some("definition"),
    );
    flag_bit.kind = MapKind::Flag;
    flag_bit.bit_mask = Some(0x01);

    let meta_xdf = ImportSourceMeta::new(
        "xdf:32990-test.xdf",
        "32990-test.xdf",
        "xdf",
        Some("sha_single_xdf".into()),
        true,
    );
    let out = reconcile_workspace_maps(
        Vec::new(),
        vec![table_wide, scalar_alias, flag_bit],
        &meta_xdf,
        Some(&rom),
        0,
        ReconcileMode::Merge,
    );

    assert_eq!(out.maps.len(), 3);
    assert_eq!(out.conflict_count, 0);
    assert!(out.maps.iter().all(|m| m.conflict_records.is_empty()));
}

#[test]
fn wr_13_canonical_key_distinguishes_dtype_and_endian_without_bool_rotation_collision() {
    let rom = rom_sample();
    let mut keys = std::collections::BTreeSet::new();
    for dtype in [DType::U8, DType::I8, DType::U16, DType::I16, DType::U32, DType::F32] {
        for endian in [Endian::Little, Endian::Big] {
            let m = mk_map("id", "Map", 0x1000, 4, 4, dtype, endian, Some("definition"));
            let key = compute_workspace_canonical_key(&m, Some(&rom), 0);
            assert!(keys.insert(key.clone()), "duplicate canonical key: {key}");
        }
    }
    assert_eq!(keys.len(), 12);
}

#[test]
fn wr_14_blind_inferred_axis_upgrades_without_conflict_into_rom_backed_xdf() {
    let rom = rom_sample();
    let mut xdf = mk_map(
        "xdf_fuel",
        "Fuel Target",
        0x1000,
        4,
        4,
        DType::U16,
        Endian::Little,
        Some("definition"),
    );
    xdf.x_axis = Some(AxisDef {
        length: 4,
        address: 0x0400,
        dtype: DType::U16,
        endian: Endian::Little,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    });

    let mut blind = mk_map(
        "blind_v3_001000_4x4_u16_le",
        "Auto Fuel @0x1000",
        0x1000,
        4,
        4,
        DType::U16,
        Endian::Little,
        Some("blind_v3"),
    );
    blind.x_axis = Some(AxisDef {
        length: 4,
        address: 0x0520,
        dtype: DType::U16,
        endian: Endian::Little,
        provenance: AxisProvenance::Inferred,
        ..Default::default()
    });

    let m_xdf = ImportSourceMeta::new("xdf:main.xdf", "main.xdf", "xdf", Some("sx".into()), true);
    let m_blind = ImportSourceMeta::new("blind_v3:abc", "Blind V3", "blind_v3", None, false);

    let s1 = reconcile_workspace_maps(Vec::new(), vec![xdf], &m_xdf, Some(&rom), 0, ReconcileMode::Merge);
    let s2 = reconcile_workspace_maps(s1.maps, vec![blind], &m_blind, Some(&rom), 0, ReconcileMode::Merge);

    assert_eq!(s2.maps.len(), 1);
    assert_eq!(s2.conflict_count, 0);
    assert!(s2.maps[0].conflict_records.is_empty());
    assert_eq!(s2.maps[0].source_records.len(), 2);
}

#[test]
fn wr_15_orthogonal_flag_bitmasks_on_same_byte_do_not_conflict() {
    let rom = rom_sample();
    let mut flag_a = mk_map("flag_a", "Feature Flag Bit 0", 0x1800, 1, 1, DType::U8, Endian::Little, Some("definition"));
    flag_a.kind = MapKind::Flag;
    flag_a.bit_mask = Some(0x01);

    let mut flag_b = mk_map("flag_b", "Feature Flag Bit 1", 0x1800, 1, 1, DType::U8, Endian::Little, Some("definition"));
    flag_b.kind = MapKind::Flag;
    flag_b.bit_mask = Some(0x02);

    let m_a = ImportSourceMeta::new("xdf:a.xdf", "a.xdf", "xdf", Some("sa".into()), true);
    let m_b = ImportSourceMeta::new("xdf:b.xdf", "b.xdf", "xdf", Some("sb".into()), true);

    let r1 = reconcile_workspace_maps(Vec::new(), vec![flag_a], &m_a, Some(&rom), 0, ReconcileMode::Merge);
    let r2 = reconcile_workspace_maps(r1.maps, vec![flag_b], &m_b, Some(&rom), 0, ReconcileMode::Merge);

    assert_eq!(r2.maps.len(), 2);
    assert_eq!(r2.conflict_count, 0);
    assert!(r2.maps.iter().all(|m| m.conflict_records.is_empty()));
}

#[test]
fn wr_16_resolve_map_conflict_keep_current_scrubs_three_way_and_rejects_unknown_source() {
    let rom = rom_sample();
    let m1 = mk_map("m1", "Fuel A", 0x1200, 4, 4, DType::U16, Endian::Little, Some("definition"));
    let mut m2 = mk_map("m2", "Fuel B", 0x1200, 4, 4, DType::U16, Endian::Big, Some("definition"));
    m2.scaling.equation = "X * 0.25".to_string();
    let mut m3 = mk_map("m3", "Fuel C", 0x1204, 4, 4, DType::U16, Endian::Little, Some("definition"));
    m3.scaling.equation = "X * 0.75".to_string();

    let meta_1 = ImportSourceMeta::new("xdf:a.xdf", "a.xdf", "xdf", Some("s1".into()), true);
    let meta_2 = ImportSourceMeta::new("xdf:b.xdf", "b.xdf", "xdf", Some("s2".into()), true);
    let meta_3 = ImportSourceMeta::new("xdf:c.xdf", "c.xdf", "xdf", Some("s3".into()), true);

    let r1 = reconcile_workspace_maps(Vec::new(), vec![m1], &meta_1, Some(&rom), 0, ReconcileMode::Merge);
    let r2 = reconcile_workspace_maps(r1.maps, vec![m2], &meta_2, Some(&rom), 0, ReconcileMode::Merge);
    let r3 = reconcile_workspace_maps(r2.maps, vec![m3], &meta_3, Some(&rom), 0, ReconcileMode::Merge);
    assert!(r3.maps[0].conflict_records.len() >= 2);

    let mut maps = r3.maps;
    let target_id = maps[0].id.clone();

    let err = resolve_map_conflict(&mut maps, &target_id, "xdf:nonexistent.xdf", false, Some(&rom), 0, 1, 2)
        .expect_err("unknown source must error");
    assert!(err.contains("nonexistent"));

    resolve_map_conflict(&mut maps, &target_id, "xdf:a.xdf", false, Some(&rom), 0, 1, 2)
        .expect("keep current active source resolves all peers");
    assert_eq!(maps.iter().find(|m| m.id == target_id).unwrap().endian, Endian::Little);
    assert!(maps.iter().all(|m| m.conflict_records.iter().all(|c| c.resolved)));
}
