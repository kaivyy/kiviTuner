use kivi_scanner::pair_verify::MatchLevel;
use kivi_scanner::rom_identity::IdentityStatus;
use kivituner::commands::{
    import_files_batch_smart_inner, load_bin_data_inner, load_xdf_workspace_checked_inner,
    load_xdf_workspace_inner, parse_xdf_content_inner, SmartImportFileInput,
};
use kivituner::AppState;

fn optional_ecu_master_db() -> Option<std::path::PathBuf> {
    std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

fn make_smooth_rom(size: usize, table_offset: usize, axis_offset: usize, id_str: &[u8]) -> Vec<u8> {
    let mut rom = vec![0x00u8; size];
    if !id_str.is_empty() && 0x40 + id_str.len() < size {
        rom[0x40..0x40 + id_str.len()].copy_from_slice(id_str);
    }
    for t in 0..4usize {
        let base = table_offset + t * 0x100;
        for r in 0..6usize {
            for c in 0..6usize {
                let off = base + (r * 6 + c) * 2;
                let val = (800 + t * 100 + r * 75 + c * 50) as u16;
                rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
            }
        }
    }
    for i in 0..6usize {
        let xoff = axis_offset + i * 2;
        rom[xoff..xoff + 2].copy_from_slice(&((1000 + i * 500) as u16).to_le_bytes());
        let yoff = axis_offset + 16 + i * 2;
        rom[yoff..yoff + 2].copy_from_slice(&((20 + i * 15) as u16).to_le_bytes());
    }
    rom
}

fn make_xdf(title: &str, table_addr: usize, axis_addr: usize, patch_hex: Option<(&str, &str)>) -> String {
    let tables: String = (0..4usize)
        .map(|t| {
            let a = table_addr + t * 0x100;
            format!(
                r#"  <XDFTABLE uniqueid="0x10{t}" flags="0x0">
    <title>Table {t}</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{ax_x:X}" mmedelementsizebits="16" mmedcolcount="6" mmedtypeflags="0x02" />
      <indexcount>6</indexcount>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{ax_y:X}" mmedelementsizebits="16" mmedrowcount="6" mmedtypeflags="0x02" />
      <indexcount>6</indexcount>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x{a:X}" mmedelementsizebits="16" mmedrowcount="6" mmedcolcount="6" mmedtypeflags="0x02" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>"#,
                ax_x = axis_addr,
                ax_y = axis_addr + 16,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let patch_xml = match patch_hex {
        Some((off, hex_bytes)) => format!(
            r#"
  <XDFPATCH uniqueid="0x900" flags="0x1">
    <title>Default Def Signature</title>
    <XDFPATCHENTRY name="Sig" address="{off}" datasize="4" patchdata="{hex_bytes}" />
  </XDFPATCH>"#
        ),
        None => String::new(),
    };

    format!(
        r#"<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>{title}</deftitle>
  </XDFHEADER>
{tables}
{patch_xml}
</XDFFORMAT>"#
    )
}

#[tokio::test]
async fn smart_import_and_direct_xdf_load_both_gate_signature_identity_conflict_and_warning() {
    // 1. Default Def Signature mismatch blocks BOTH Smart Import and direct XDF load BEFORE hydration!
    let mut rom = make_smooth_rom(8192, 0x200, 0x1000, b"32990-48L2*");
    rom[0x1800..0x1804].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    let bad_sig_xdf = make_xdf("32990-48L20-EU", 0x200, 0x1000, Some(("0x1800", "CAFEBABE")));

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).unwrap();

    let smart_sig = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "32990-48L20-EU.xdf".into(),
            bytes: Some(bad_sig_xdf.as_bytes().to_vec()),
            ..Default::default()
        }],
        None,
        &state,
    )
    .await
    .unwrap();
    assert!(smart_sig.awaiting_confirmation);
    assert!(!smart_sig.loaded_definitions);
    assert!(smart_sig.maps.is_empty());
    assert!(state.maps.lock().unwrap().is_empty());
    assert!(state.xdf_definitions.lock().unwrap().is_none());
    assert!(smart_sig.signature_match.as_ref().is_some_and(|s| s.has_signatures && !s.matched));

    let direct_err = load_xdf_workspace_checked_inner(&bad_sig_xdf, Some("32990-48L20-EU.xdf"), false, &state)
        .expect_err("direct XDF load must block signature mismatch");
    assert!(direct_err.contains("Default Def Signature"), "{direct_err}");
    assert!(state.maps.lock().unwrap().is_empty());

    let parse_err = parse_xdf_content_inner(&bad_sig_xdf, &state)
        .expect_err("parse_xdf_content_inner must also enforce gate");
    assert!(parse_err.contains("Default Def Signature"), "{parse_err}");
    assert!(state.maps.lock().unwrap().is_empty());

    // 2. IdentityConflict (even if table offsets look smooth!) blocks BOTH Smart Import and direct XDF load!
    let conflict_xdf = make_xdf("32990-48L10-US", 0x200, 0x1000, None);
    let smart_conflict = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "32990-48L10-US.xdf".into(),
            bytes: Some(conflict_xdf.as_bytes().to_vec()),
            ..Default::default()
        }],
        None,
        &state,
    )
    .await
    .unwrap();
    assert!(smart_conflict.awaiting_confirmation);
    assert!(!smart_conflict.loaded_definitions);
    assert_eq!(
        smart_conflict.identity_verification.as_ref().map(|i| i.status),
        Some(IdentityStatus::Conflict)
    );
    assert!(state.maps.lock().unwrap().is_empty());

    let direct_conflict = load_xdf_workspace_inner(&conflict_xdf, &state)
        .expect_err("direct load must block identity conflict via deftitle even with no filename");
    assert!(direct_conflict.to_ascii_lowercase().contains("conflict"), "{direct_conflict}");
    assert!(state.maps.lock().unwrap().is_empty());

    // 3. Warning verdict (50% noisy / < 65% smooth, unconfirmed identity) blocks without force_apply.
    let mut warn_rom = make_smooth_rom(8192, 0x200, 0x1000, b"");
    // Corrupt 2 of the 4 tables with pseudo-random bytes so smooth_fraction = 0.50 -> MatchLevel::Warning!
    for t in 2..4usize {
        let base = 0x200 + t * 0x100;
        for i in 0..72usize {
            warn_rom[base + i] = ((i * 197 + t * 53) & 0xFF) as u8;
        }
    }
    let warn_xdf = make_xdf("Generic Warning Def", 0x200, 0x1000, None);
    let warn_state = AppState::default();
    load_bin_data_inner(&warn_rom, &warn_state).unwrap();

    let smart_warn = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "generic_warn.xdf".into(),
            bytes: Some(warn_xdf.as_bytes().to_vec()),
            ..Default::default()
        }],
        None,
        &warn_state,
    )
    .await
    .unwrap();
    assert!(smart_warn.awaiting_confirmation, "Warning verdict must require confirmation");
    assert!(!smart_warn.loaded_definitions);
    assert_eq!(
        smart_warn.verification.as_ref().map(|v| v.match_level),
        Some(MatchLevel::Warning)
    );
    assert_eq!(
        smart_warn.identity_verification.as_ref().map(|i| i.status),
        Some(IdentityStatus::Unknown)
    );
    assert!(load_xdf_workspace_inner(&warn_xdf, &warn_state).is_err());

    // Explicit force_apply succeeds on both paths when user consciously overrides.
    let forced = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "generic_warn.xdf".into(),
            bytes: Some(warn_xdf.as_bytes().to_vec()),
            force_apply: true,
            ..Default::default()
        }],
        None,
        &warn_state,
    )
    .await
    .unwrap();
    assert!(forced.loaded_definitions);
    assert!(!forced.awaiting_confirmation);
    assert_eq!(forced.maps.len(), 4);
}

#[tokio::test]
async fn real_corpus_k64_and_suzuki_variant_gates_block_mismatches_and_allow_exact_pairs() {
    let Some(db_root) = optional_ecu_master_db() else {
        return;
    };
    let k64_dir = db_root.join("01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR");
    if k64_dir.exists() {
        let n01_bin = std::fs::read(k64_dir.join("38770-K64-N01.bin")).unwrap();
        let n04_bin = std::fs::read(db_root.join("01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin")).unwrap();
        let n04_xdf = String::from_utf8_lossy(
            &std::fs::read(k64_dir.join("CBR250RR_38770-K64-N04_PUBLIC_v1.xdf")).unwrap(),
        )
        .into_owned();

        // Wrong variant: N04 XDF on N01 BIN MUST be blocked on BOTH Smart Import and Direct XDF load!
        let st_wrong = AppState::default();
        load_bin_data_inner(&n01_bin, &st_wrong).unwrap();
        let gated = import_files_batch_smart_inner(
            &[SmartImportFileInput {
                file_name: "CBR250RR_38770-K64-N04_PUBLIC_v1.xdf".into(),
                bytes: Some(n04_xdf.as_bytes().to_vec()),
                ..Default::default()
            }],
            None,
            &st_wrong,
        )
        .await
        .unwrap();
        assert!(gated.awaiting_confirmation);
        assert!(!gated.loaded_definitions);
        assert!(st_wrong.maps.lock().unwrap().is_empty());
        assert!(st_wrong.xdf_definitions.lock().unwrap().is_none());
        assert_ne!(
            gated.verification.as_ref().unwrap().match_level,
            MatchLevel::Verified
        );

        let direct_err = load_xdf_workspace_checked_inner(
            &n04_xdf,
            Some("CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
            false,
            &st_wrong,
        )
        .expect_err("direct N04 XDF on N01 BIN must be blocked");
        assert!(!direct_err.is_empty());
        assert!(st_wrong.maps.lock().unwrap().is_empty());

        // Matching variant: N04 XDF on N04 BIN MUST succeed & hydrate cleanly!
        let st_ok = AppState::default();
        load_bin_data_inner(&n04_bin, &st_ok).unwrap();
        let ok_res = import_files_batch_smart_inner(
            &[SmartImportFileInput {
                file_name: "CBR250RR_38770-K64-N04_PUBLIC_v1.xdf".into(),
                bytes: Some(n04_xdf.as_bytes().to_vec()),
                ..Default::default()
            }],
            None,
            &st_ok,
        )
        .await
        .unwrap();
        assert!(ok_res.loaded_definitions, "warnings={:?}", ok_res.warnings);
        assert!(!ok_res.awaiting_confirmation);
        assert_eq!(ok_res.verification.unwrap().match_level, MatchLevel::Verified);

        let st_direct_ok = AppState::default();
        load_bin_data_inner(&n04_bin, &st_direct_ok).unwrap();
        let direct_ok = load_xdf_workspace_checked_inner(
            &n04_xdf,
            Some("CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
            false,
            &st_direct_ok,
        )
        .expect("matching N04 direct load must succeed");
        assert_eq!(direct_ok.verification.unwrap().match_level, MatchLevel::Verified);
    }

    let suz_dir = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA");
    if suz_dir.exists() {
        let rom_48l20 = std::fs::read(suz_dir.join("32990-48L20-EU.bin")).unwrap();
        let xdf_48l10 = String::from_utf8_lossy(
            &std::fs::read(suz_dir.join("32990-48L10-US.xdf")).unwrap(),
        )
        .into_owned();
        let xdf_48l20 = String::from_utf8_lossy(
            &std::fs::read(suz_dir.join("32990-48L20-EU.xdf")).unwrap(),
        )
        .into_owned();

        let st_wrong = AppState::default();
        load_bin_data_inner(&rom_48l20, &st_wrong).unwrap();
        let gated_suz = import_files_batch_smart_inner(
            &[SmartImportFileInput {
                file_name: "32990-48L10-US.xdf".into(),
                bytes: Some(xdf_48l10.as_bytes().to_vec()),
                ..Default::default()
            }],
            None,
            &st_wrong,
        )
        .await
        .unwrap();
        assert!(gated_suz.awaiting_confirmation);
        assert!(!gated_suz.loaded_definitions);
        assert_eq!(
            gated_suz.identity_verification.as_ref().map(|i| i.status),
            Some(IdentityStatus::Conflict)
        );
        assert!(load_xdf_workspace_inner(&xdf_48l10, &st_wrong).is_err());

        let st_ok = AppState::default();
        load_bin_data_inner(&rom_48l20, &st_ok).unwrap();
        let ok_suz = import_files_batch_smart_inner(
            &[SmartImportFileInput {
                file_name: "32990-48L20-EU.xdf".into(),
                bytes: Some(xdf_48l20.as_bytes().to_vec()),
                ..Default::default()
            }],
            None,
            &st_ok,
        )
        .await
        .unwrap();
        assert!(ok_suz.loaded_definitions, "warnings={:?}", ok_suz.warnings);
        assert!(!ok_suz.awaiting_confirmation);
        assert_eq!(
            ok_suz.identity_verification.as_ref().map(|i| i.status),
            Some(IdentityStatus::Confirmed)
        );
    }
}
