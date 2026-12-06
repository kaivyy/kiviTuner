use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisSource, MapDef, Scaling};
use kivi_defs::xdf::parse_xdf_full;
use kivituner::commands::{
    copy_map_cells_from_document_inner, export_kiviproj_bundle_inner, export_xdf_xml_inner,
    import_files_batch_smart_inner, import_kiviproj_bundle_inner, load_bin_data_inner,
    open_rom_document_bytes_inner, patch_coupled_map_cells_inner,
    patch_map_axis_and_resample_inner, patch_map_cells_inner, patch_map_raw_cells_inner,
    revert_map_cells_to_original_inner, update_map_matrix_inner, AppState, CellWriteInput,
    CoupledSlaveInput, MapCouplingModeInput, SmartImportFileInput,
};

fn make_map(id: &str, addr: usize, read_only: bool) -> MapDef {
    MapDef {
        id: id.to_string(),
        name: id.to_string(),
        category: "Test".to_string(),
        address: addr,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "".to_string(),
            decimals: 0,
        },
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::default(),
            values: vec![10.0, 20.0],
            source: AxisSource::External,
            link_obj_id: None,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            labels: Vec::new(),
            output_type: 1,
            min_val: None,
            max_val: None,
            use_low_range: false,
            use_high_range: false,
            da_link_id: None,
            base_flags: if read_only { 0x02 } else { 0x00 },
            read_only,
            vis_level: 0,
            fine_step: None,
            coarse_step: None,
            data_type: None,
            unit_type: None,
            ..Default::default()
        }),
        y_axis: None,
        description: String::new(),
        unique_id: Some(format!("0x{:X}", addr)),
        kind: Default::default(),
        bit_mask: None,
        cell_equations: Vec::new(),
        math_vars: Vec::new(),
        origin: Some("definition".to_string()),
        base_flags: if read_only { 0x02 } else { 0x00 },
        read_only,
        vis_level: 0,
        fine_step: None,
        coarse_step: None,
        data_type: None,
        unit_type: None,
        da_link_id: None,
        lookup_ref_id: None,
        inline_lookup: None,
        disable_arbitrary_input: false,
        output_type: 1,
        min_val: None,
        max_val: None,
        use_low_range: false,
        use_high_range: false,
        ..Default::default()
    }
}

#[test]
fn backend_rejects_all_map_mutations_when_read_only_is_set() {
    let mut rom = vec![10u8; 256];
    rom[0x40] = 10;
    rom[0x41] = 20;

    let state = AppState::default();
    let doc1 = open_rom_document_bytes_inner(Some("doc1.bin"), None, None, &rom, &state).unwrap();
    let doc2 = open_rom_document_bytes_inner(Some("doc2.bin"), None, None, &rom, &state).unwrap();
    assert_ne!(doc1.active_doc_id, doc2.active_doc_id);
    load_bin_data_inner(&rom, &state).unwrap();

    let ro_map = make_map("ro_map", 0x10, true);
    let rw_map = make_map("rw_map", 0x20, false);

    let edits = [CellWriteInput {
        row: 0,
        col: 0,
        value: 99.0,
    }];

    assert!(patch_map_cells_inner(&ro_map, &edits, None, &state).is_err());
    assert!(patch_map_raw_cells_inner(&ro_map, &edits, None, &state).is_err());
    assert!(update_map_matrix_inner(&ro_map, &[vec![99.0, 10.0], vec![10.0, 10.0]], &state).is_err());
    assert!(revert_map_cells_to_original_inner(&ro_map, None, None, &state).is_err());
    assert!(patch_map_axis_and_resample_inner(&ro_map, "x", &[15.0, 25.0], false, None, &state).is_err());

    // Coupled write must reject if slave map is read-only!
    let ro_slave = CoupledSlaveInput {
        map_def: ro_map.clone(),
        mode: MapCouplingModeInput::Delta,
    };
    assert!(patch_coupled_map_cells_inner(&rw_map, &edits, &[ro_slave], None, &state).is_err());

    // Copy from source document to read-only target map must reject!
    let doc1_id = doc1.active_doc_id.expect("doc1 id");
    assert!(copy_map_cells_from_document_inner(&doc1_id, &rw_map, &ro_map, None, None, &state).is_err());
}

#[test]
fn smart_import_export_xdf_and_kiviproj_preserve_extended_metadata() {
    let rom = vec![0x11u8; 512];
    let xdf = r#"<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>Wave1 Extended Suite</deftitle>
    <author>kiviTuner</author>
    <BASEOFFSET offset="0" subtract="0" />
  </XDFHEADER>
  <XDFCHECKSUM uniqueid="0x1">
    <title>Body Sum</title>
    <REGION type="0xFFFFFFFF" startaddress="0x00" endaddress="0xFE" datasize="1" storesize="2" storeaddress="0xFE" />
  </XDFCHECKSUM>
  <XDFPATCH uniqueid="0x2">
    <title>Hard Cut Enable</title>
    <XDFPATCHENTRY name="Cut" address="0x20" datasize="2" patchdata="1234" basedata="1111" />
  </XDFPATCH>
  <XDFTABLE uniqueid="0x3" flags="0x0">
    <title>Fuel Main</title>
    <XDFAXIS id="x" uniqueid="0x0"><indexcount>2</indexcount></XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0"><indexcount>2</indexcount></XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
      <MATH equation="X * 1.0"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#;

    let state = AppState::default();
    let outcome = tauri::async_runtime::block_on(import_files_batch_smart_inner(
        &[
            SmartImportFileInput {
                file_name: "ecu.bin".to_string(),
                path: None,
                bytes: Some(rom),
                bytes_b64: None,
                force_apply: true,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
            SmartImportFileInput {
                file_name: "defs.xdf".to_string(),
                path: None,
                bytes: Some(xdf.as_bytes().to_vec()),
                bytes_b64: None,
                force_apply: true,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
        ],
        None,
        &state,
    ))
    .expect("smart batch import");

    assert!(outcome.loaded_rom);
    assert!(outcome.loaded_definitions);
    let details = outcome
        .xdf_details
        .expect("SmartBatchImportOutcome must include full xdf_details");
    assert_eq!(details.checksums.len(), 1);
    assert_eq!(details.patches.len(), 1);
    assert_eq!(details.header.title, "Wave1 Extended Suite");

    let exported_xdf = export_xdf_xml_inner(None, None, &state).expect("export xdf");
    let reparsed_xdf = parse_xdf_full(&exported_xdf).expect("reparse exported xdf");
    assert_eq!(reparsed_xdf.checksums.len(), 1);
    assert_eq!(reparsed_xdf.patches.len(), 1);
    assert_eq!(reparsed_xdf.maps.len(), 1);

    let bundle_json = export_kiviproj_bundle_inner(Some("Wave1 Proj"), Vec::new(), &state)
        .expect("export kiviproj");
    let fresh_state = AppState::default();
    let imported =
        import_kiviproj_bundle_inner(&bundle_json, &fresh_state).expect("import kiviproj");
    let proj_details = imported
        .xdf_details
        .expect(".kiviproj round-trip must preserve xdf_details");
    assert_eq!(proj_details.checksums.len(), 1);
    assert_eq!(proj_details.patches.len(), 1);
    assert_eq!(proj_details.header.title, "Wave1 Extended Suite");
}
