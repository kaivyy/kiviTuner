use std::path::PathBuf;

use kivi_win_setup::cli::CliArgs;
use kivi_win_setup::payload::{
    build_kivipkg_bytes, extract_payload_bytes, read_payload_manifest, PayloadError,
};
use kivi_win_setup::plan::{
    detect_environment_with, validate_install_plan, InstallMode, InstallPlan,
};

#[test]
fn cli_parses_silent_nsis_and_unix_style_flags() {
    let args: Vec<String> = vec![
        "kiviTuner-setup.exe".into(),
        "/S".into(),
        "--mode".into(),
        "system".into(),
        "--no-shortcut".into(),
        "--skip-sha256".into(),
        r"/D=C:\Program Files\kiviTuner Custom".into(),
    ];
    let parsed = CliArgs::parse(&args).expect("CLI should parse cleanly");
    assert!(parsed.silent);
    assert_eq!(parsed.mode, Some(InstallMode::AllUsers));
    assert!(parsed.no_shortcut);
    assert!(parsed.skip_sha256);
    assert_eq!(
        parsed.install_dir,
        Some(PathBuf::from(r"C:\Program Files\kiviTuner Custom"))
    );
}

#[test]
fn cli_parses_worker_and_uninstall_flags() {
    let args: Vec<String> = vec![
        "uninstall.exe".into(),
        "--uninstall".into(),
        "--silent".into(),
        "--dir".into(),
        r"D:\Apps\kiviTuner".into(),
    ];
    let parsed = CliArgs::parse(&args).expect("CLI should parse uninstall flags");
    assert!(parsed.uninstall);
    assert!(parsed.silent);
    assert_eq!(parsed.install_dir, Some(PathBuf::from(r"D:\Apps\kiviTuner")));
}

#[test]
fn payload_roundtrip_extracts_files_and_verifies_sha256() {
    let temp = tempfile_dir("payload_ok");
    let exe_bytes = b"MZ-MOCK-KIVITUNER-BINARY-0123456789".repeat(256);
    let bridge_bytes = b"MZ-MOCK-J2534-BRIDGE".repeat(64);
    let lic_bytes = b"GNU GENERAL PUBLIC LICENSE Version 3";

    let archive = build_kivipkg_bytes(
        "0.1.5",
        "x64",
        &[
            ("kiviTuner.exe", &exe_bytes),
            ("binaries/kivi-j2534-bridge-x86.exe", &bridge_bytes),
            ("LICENSE", lic_bytes),
        ],
    )
    .expect("build archive");

    let manifest = read_payload_manifest(&archive).expect("read manifest");
    assert_eq!(manifest.version, "0.1.5");
    assert_eq!(manifest.arch, "x64");
    assert_eq!(manifest.entries.len(), 3);

    let dest = temp.join("install");
    let mut progress_points = Vec::new();
    let outcome = extract_payload_bytes(&archive, &dest, true, |done, total, rel| {
        progress_points.push((done, total, rel.to_string()));
    })
    .expect("extract archive cleanly");

    assert_eq!(outcome.files_written, 3);
    assert_eq!(std::fs::read(dest.join("kiviTuner.exe")).unwrap(), exe_bytes);
    assert_eq!(
        std::fs::read(dest.join("binaries").join("kivi-j2534-bridge-x86.exe")).unwrap(),
        bridge_bytes
    );
    assert_eq!(std::fs::read(dest.join("LICENSE")).unwrap(), lic_bytes);
    assert!(progress_points.windows(2).all(|w| w[0].0 <= w[1].0));
    assert_eq!(progress_points.last().unwrap().0, manifest.total_uncompressed_bytes);

    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn payload_rejects_path_traversal_and_corrupted_sha256_with_clean_rollback() {
    let traversal = build_kivipkg_bytes("0.1.5", "x64", &[("../evil.exe", b"nope")]);
    assert!(matches!(traversal, Err(PayloadError::UnsafePath(_))));

    let temp = tempfile_dir("payload_corrupt");
    let dest = temp.join("install");
    std::fs::create_dir_all(&dest).unwrap();
    let sentinel = dest.join("kiviTuner.exe");
    std::fs::write(&sentinel, b"EXISTING-GOOD-BINARY").unwrap();

    let mut archive =
        build_kivipkg_bytes("0.1.5", "x64", &[("kiviTuner.exe", b"NEW-PAYLOAD-CONTENT")]).unwrap();
    // Flip a compressed payload byte near EOF so zlib/SHA verification fails cleanly.
    let last = archive.len() - 2;
    archive[last] ^= 0xFF;

    let err = extract_payload_bytes(&archive, &dest, true, |_, _, _| {}).unwrap_err();
    assert!(matches!(err, PayloadError::Decompress(_) | PayloadError::ChecksumMismatch { .. } | PayloadError::CorruptArchive(_)));
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"EXISTING-GOOD-BINARY");

    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn validation_protects_drive_roots_and_checks_disk_space() {
    let temp = tempfile_dir("plan_val");
    let good_dir = temp.join("kiviTuner");
    let env = detect_environment_with(
        Some(good_dir.join("kiviTuner.exe")),
        temp.join("Roaming/com.kivituner.app"),
        temp.join("Local/com.kivituner.app"),
        true,
        "0.1.5",
        "x64",
        true,
        10_000_000,
    );

    let ok_plan = InstallPlan {
        mode: InstallMode::CurrentUser,
        install_dir: good_dir.clone(),
        create_desktop_shortcut: true,
        register_file_associations: true,
        verify_integrity: true,
    };
    let ok = validate_install_plan(&ok_plan, &env, Some(500_000_000), false);
    assert!(ok.valid);
    assert!(!ok.requires_elevation);

    let low_disk = validate_install_plan(&ok_plan, &env, Some(1_000_000), false);
    assert!(!low_disk.valid);
    assert!(!low_disk.dir_valid);

    let bare_root = InstallPlan {
        mode: InstallMode::AllUsers,
        install_dir: PathBuf::from(r"C:\"),
        ..ok_plan
    };
    let bad = validate_install_plan(&bare_root, &env, Some(500_000_000), false);
    assert!(!bad.valid);
    assert!(bad.requires_elevation);

    let _ = std::fs::remove_dir_all(&temp);
}

fn tempfile_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "kivi_win_setup_{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}
