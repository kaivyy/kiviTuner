//! Tests for `scanner_v3`: Blind Auto V3 scan, export, workspace hydration and rule training.
//! Extracted from `scanner_v3.rs` to keep both files under the project line budget.

    use super::*;
    use crate::commands::load_bin_data_inner;

    fn synthetic_v3_rom() -> Vec<u8> {
        let mut rom = vec![0xFFu8; 0x1_0000];
        rom[0x90..0x98].copy_from_slice(b"TPROT_V8");
        rom[0x200..0x210].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes().repeat(4)[..16]);
        rom[0xF000..0xF00C].copy_from_slice(b"RSA_SIG_2048");
        for r in 0..8 {
            for c in 0..8 {
                let v = 100u16 + (r * 15 + c * 8) as u16;
                let off = 0x1000 + (r * 8 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        rom
    }

    #[test]
    fn build_checksum_advisory_flags_tricore_tprot_rsa_zones() {
        let rom = synthetic_v3_rom();
        let adv = build_checksum_advisory(&rom, false);
        assert!(adv.rsa_tprot_warning);
        assert!(!adv.tprot_zones.is_empty());
    }

    #[test]
    fn scan_export_and_workspace_load_honor_revision_guard() {
        let rom = synthetic_v3_rom();
        let state = AppState::default();
        load_bin_data_inner(&rom, &state).expect("load bin");
        let rev = state.revisions().rom_revision;

        let report = blind_v3_scan_rom_inner(
            &rom,
            &BlindV3ScanWorkspaceRequest::default(),
            None,
            rev,
            false,
        )
        .expect("v3 scan");
        assert!(report.checksum_summary.rsa_tprot_warning);

        let xdf = export_blind_v3_definition_inner(&report, BlindExportFormat::Xdf, Some("Test"), &rom)
            .expect("xdf export");
        assert!(parse_xdf_full_bytes(xdf.text_payload.as_ref().unwrap().as_bytes()).is_ok());

        let ols = export_blind_v3_definition_inner(&report, BlindExportFormat::Ols, Some("Test"), &rom)
            .expect("ols export");
        assert!(parse_ols(ols.bytes.as_ref().unwrap()).is_ok());

        let loaded = load_blind_v3_into_workspace_inner(&report, true, &state).expect("load workspace");
        assert_eq!(loaded, state.maps.lock().unwrap().len());

        // Bumping ROM invalidates stale report load
        state.bump_rom();
        let stale_err = load_blind_v3_into_workspace_inner(&report, true, &state)
            .expect_err("stale report must be rejected");
        assert!(stale_err.contains("re-run scan"));
    }

    #[test]
    fn trainer_rejects_path_traversal_and_persists_custom_rules() {
        let dir = std::env::temp_dir().join(format!("kivi_v3_train_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let custom_file = dir.join("kivi_custom_rules.json");

        let bad = TrainRulesPairInput {
            def_name: "bad.xdf".to_string(),
            def_path: Some("../etc/passwd".to_string()),
            ..Default::default()
        };
        let err = train_blind_rules_from_defs_inner(
            &[bad],
            &custom_file,
            Some(std::slice::from_ref(&dir)),
            false,
        )
        .expect_err("traversal should be blocked");
        assert!(err.contains("traversal") || err.contains("Blocked"));

        let rom = synthetic_v3_rom();
        let mut xdf = String::from("<XDFFORMAT version=\"1.70\"><XDFHEADER><deftitle>T</deftitle></XDFHEADER>");
        xdf.push_str("<XDFTABLE uniqueid=\"0x1\"><title>Main Spark Ignition</title><XDFAXIS id=\"x\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"y\"><indexcount>8</indexcount></XDFAXIS><XDFAXIS id=\"z\"><EMBEDDEDDATA mmedaddress=\"0x1000\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x2\" mmedrowcount=\"8\" mmedcolcount=\"8\" /><MATH equation=\"X * 0.5\" /><units>deg</units><decimalpl>1</decimalpl></XDFAXIS></XDFTABLE></XDFFORMAT>");

        let good = TrainRulesPairInput {
            def_name: "spark_test.xdf".to_string(),
            def_text: Some(xdf),
            rom_bytes: Some(rom),
            ..Default::default()
        };
        let outcome = train_blind_rules_from_defs_inner(
            &[good],
            &custom_file,
            Some(std::slice::from_ref(&dir)),
            false,
        )
        .expect("train custom rule");
        assert!(outcome.distill_report.rules_generated >= 1);
        assert!(outcome.summary.custom_file_exists);
        assert!(outcome.summary.summary.custom_rules >= 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_v3_db_ref_caches_singleton_instance() {
        let a = default_v3_db_ref() as *const _;
        let b = default_v3_db_ref() as *const _;
        assert_eq!(a, b);
    }

    #[test]
    fn stripped_blind_table_matrix_omits_json_and_preserves_exports_and_workspace_load() {
        let rom = synthetic_v3_rom();
        let state = AppState::default();
        load_bin_data_inner(&rom, &state).expect("load bin");
        let rev = state.revisions().rom_revision;
        let mut report = blind_v3_scan_rom_inner(
            &rom,
            &BlindV3ScanWorkspaceRequest::default(),
            None,
            rev,
            false,
        )
        .expect("v3 scan");
        assert!(!report.core.tables.is_empty());

        for entry in &mut report.core.tables {
            entry.table.matrix.clear();
            entry.table.matrix.shrink_to_fit();
        }
        let encoded = serde_json::to_string(&report).expect("serialize stripped report");
        assert!(
            !encoded.contains("\"matrix\""),
            "stripped matrix vectors should be omitted from IPC payload"
        );
        let decoded: BlindAutoWorkspaceReport =
            serde_json::from_str(&encoded).expect("round-trip stripped report");

        let xdf = export_blind_v3_definition_inner(&decoded, BlindExportFormat::Xdf, Some("Test"), &rom)
            .expect("xdf export with stripped matrix");
        assert!(parse_xdf_full_bytes(xdf.text_payload.as_ref().unwrap().as_bytes()).is_ok());

        let ols = export_blind_v3_definition_inner(&decoded, BlindExportFormat::Ols, Some("Test"), &rom)
            .expect("ols export with stripped matrix");
        assert!(parse_ols(ols.bytes.as_ref().unwrap()).is_ok());

        let loaded =
            load_blind_v3_into_workspace_inner(&decoded, true, &state).expect("load stripped report");
        assert_eq!(loaded, state.maps.lock().unwrap().len());
    }
