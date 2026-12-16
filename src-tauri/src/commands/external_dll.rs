//! IPC commands for scanning external checksum plugins (`DEV###.dll` PE32 metadata
//! + open CLI JSON plugins) and optionally executing unprotected open plugins via an
//!   external subprocess with hard timeout, temp-file RAII cleanup, and stale-revision checks.

use super::window_io::apply_repaired_slice_if_unchanged;
use super::{lock_or_err, read_bounded_file_bytes, AppState, MAX_FILE_READ_BYTES};
use kivi_checksum::external_dll::{
    inspect_external_plugin_file, scan_external_plugins_in_dir, ExternalPluginCompat,
    ExternalPluginInfo, ExternalPluginKind,
};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::State;

const EXTERNAL_PLUGIN_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_PLUGIN_STDOUT_BYTES: u64 = 64 * 1024;
static NEXT_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalPluginScanPayload {
    pub dir_path: String,
    pub plugins: Vec<ExternalPluginInfo>,
    pub wine_available: bool,
    pub platform: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalPluginRunPayload {
    pub status: String,
    pub ok: bool,
    pub modified: bool,
    pub message: String,
    pub applied_to_workspace: bool,
    pub sha256: Option<String>,
    pub repaired_bytes: Option<Vec<u8>>,
    pub compat: ExternalPluginCompat,
}

#[derive(Debug, Deserialize)]
struct BridgeJsonOutput {
    #[serde(default)]
    status: String,
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    modified: bool,
    #[serde(default)]
    message: String,
}

struct TempSandboxDir(PathBuf);

impl TempSandboxDir {
    fn create() -> Result<Self, String> {
        let base = std::env::temp_dir();
        for _ in 0..64 {
            let seq = NEXT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("kivituner_ext_{}_{}", std::process::id(), seq));
            #[cfg(unix)]
            let res = {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new().mode(0o700).create(&dir)
            };
            #[cfg(not(unix))]
            let res = std::fs::create_dir(&dir);
            match res {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(format!("Failed to create temporary plugin directory: {e}"));
                }
            }
        }
        Err("Exhausted unique temporary plugin sandbox names".to_string())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempSandboxDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn is_wine_available() -> bool {
    if cfg!(target_os = "windows") {
        return false;
    }
    if Path::new("/usr/bin/wine").is_file() || Path::new("/usr/local/bin/wine").is_file() {
        return true;
    }
    Command::new("wine")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn validate_regular_file(path: &str, label: &str) -> Result<PathBuf, String> {
    let canon = super::validate_safe_user_read_path(path, None)
        .map_err(|e| format!("Invalid {label} path: {e}"))?;
    if !canon.is_file() {
        return Err(format!("{label} '{}' is not a regular file", canon.display()));
    }
    Ok(canon)
}

fn read_sandbox_output_rom(path: &Path) -> Result<Vec<u8>, String> {
    let sym = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Failed inspecting repaired ROM '{}': {e}", path.display()))?;
    if sym.file_type().is_symlink() || !sym.is_file() {
        return Err(format!(
            "Refusing unsafe plugin output '{}' (symlink or non-regular file)",
            path.display()
        ));
    }
    read_bounded_file_bytes(&path.to_string_lossy(), MAX_FILE_READ_BYTES)
}

pub fn scan_external_checksum_plugins_inner(
    dir_path: &str,
) -> Result<ExternalPluginScanPayload, String> {
    let trimmed = dir_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Plugin folder path cannot be empty".to_string());
    }
    if trimmed.contains("..") || (trimmed.starts_with(r"\\") && !trimmed.to_ascii_lowercase().starts_with(r"\\?\")) {
        return Err("Invalid or blocked plugin folder path".to_string());
    }
    let canon_dir = std::fs::canonicalize(trimmed)
        .map_err(|e| format!("Failed to open plugin folder '{trimmed}': {e}"))?;
    let plugins = scan_external_plugins_in_dir(&canon_dir)?;
    Ok(ExternalPluginScanPayload {
        dir_path: canon_dir.display().to_string(),
        plugins,
        wine_available: is_wine_available(),
        platform: std::env::consts::OS.to_string(),
    })
}

#[tauri::command]
pub fn scan_external_checksum_plugins_cmd(
    dir_path: String,
    state: State<'_, AppState>,
) -> Result<ExternalPluginScanPayload, String> {
    let payload = scan_external_checksum_plugins_inner(&dir_path)?;
    if let Ok(mut allow) = lock_or_err(&state.external_plugin_allowlist, "external_plugin_allowlist") {
        for p in &payload.plugins {
            if let Ok(canon) = std::fs::canonicalize(&p.path) {
                allow.insert(canon);
            }
        }
    }
    Ok(payload)
}

fn spawn_pipe_reader<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(r) = pipe {
            let _ = r.take(MAX_PLUGIN_STDOUT_BYTES).read_to_end(&mut out);
        }
        out
    })
}

fn wait_with_timeout(
    mut child: std::process::Child,
    timeout: Duration,
) -> Result<(std::process::ExitStatus, String, String), String> {
    // Drain stdout and stderr concurrently to avoid >64 KiB OS pipe deadlocks.
    let stdout_handle = spawn_pipe_reader(child.stdout.take());
    let stderr_handle = spawn_pipe_reader(child.stderr.take());
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out_bytes = stdout_handle.join().unwrap_or_default();
                let err_bytes = stderr_handle.join().unwrap_or_default();
                return Ok((
                    status,
                    String::from_utf8_lossy(&out_bytes).into_owned(),
                    String::from_utf8_lossy(&err_bytes).into_owned(),
                ));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(format!(
                        "External checksum plugin timed out after {}s",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(format!("Failed while waiting for external plugin: {e}"));
            }
        }
    }
}

fn snapshot_workspace_rom_for_external(
    state: &AppState,
    expected_rom_revision: Option<u64>,
) -> Result<(Option<String>, Vec<u8>, String), String> {
    let docs_guard = lock_or_err(&state.documents, "documents")?;
    let mem_guard = lock_or_err(&state.memory, "memory")?;
    let rev = state.revisions().rom_revision;
    if let Some(exp) = expected_rom_revision {
        if rev != exp {
            return Err(format!(
                "Workspace ROM revision changed (expected {exp}, actual {rev}); re-run verify before applying external plugin."
            ));
        }
    }
    let mem = mem_guard.as_ref().ok_or_else(|| "No binary loaded".to_string())?;
    Ok((
        docs_guard.active_id.clone(),
        mem.as_slice().to_vec(),
        mem.hashes().sha256.clone(),
    ))
}

#[cfg(unix)]
fn write_temp_rom_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("Failed to write temp ROM file: {e}"))?;
    f.write_all(bytes)
        .map_err(|e| format!("Failed to flush temp ROM bytes: {e}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn write_temp_rom_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("Failed to write temp ROM file: {e}"))
}

fn build_plugin_command(
    info: &ExternalPluginInfo,
    canon_plugin: &Path,
    bridge_path: Option<&str>,
    action: &str,
    in_rom: &Path,
    out_rom: &Path,
) -> Result<Command, String> {
    match info.kind {
        ExternalPluginKind::WinOlsDefDll => {
            let bridge_raw = bridge_path
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    "Bridge helper executable (`winols_bridge.exe`) path is required for external PE DLL plugins.".to_string()
                })?;
            let canon_bridge = validate_regular_file(bridge_raw, "WinOLS bridge executable")?;
            let bridge_name = canon_bridge
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(bridge_name.as_str(), "winols_bridge.exe" | "winols_bridge") {
                return Err(format!(
                    "Refusing unapproved bridge binary '{}'; expected 'winols_bridge.exe' / 'winols_bridge'",
                    canon_bridge.display()
                ));
            }
            let flag = if action == "repair" {
                "--correct"
            } else {
                "--verify"
            };
            #[cfg(target_os = "windows")]
            let mut cmd = Command::new(&canon_bridge);
            #[cfg(not(target_os = "windows"))]
            let mut cmd = {
                if !is_wine_available() {
                    return Err(
                        "Wine was not found on PATH; cannot run Windows 32-bit plugin bridge on this OS. Use native kiviTuner OEM engines or custom JSON CLI plugins."
                            .to_string(),
                    );
                }
                let mut c = Command::new("wine");
                c.arg(&canon_bridge);
                c
            };
            cmd.arg(flag).arg(canon_plugin).arg(in_rom);
            if action == "repair" {
                cmd.arg(out_rom);
            }
            Ok(cmd)
        }
        ExternalPluginKind::CliJsonPlugin => {
            let mut cmd = Command::new(canon_plugin);
            cmd.arg("--action")
                .arg(action)
                .arg("--rom")
                .arg(in_rom)
                .arg("--out")
                .arg(out_rom);
            Ok(cmd)
        }
        ExternalPluginKind::Unknown => Err("Unsupported external plugin type".to_string()),
    }
}

pub fn run_external_checksum_plugin_inner(
    plugin_path: &str,
    action: &str,
    bridge_path: Option<&str>,
    apply_to_loaded: bool,
    expected_rom_revision: Option<u64>,
    state: &AppState,
) -> Result<ExternalPluginRunPayload, String> {
    let action_norm = action.trim().to_ascii_lowercase();
    if action_norm != "verify" && action_norm != "repair" {
        return Err(format!(
            "Unsupported external plugin action '{action}'; expected 'verify' or 'repair'"
        ));
    }

    let canon_plugin = validate_regular_file(plugin_path, "External plugin")?;
    let info = inspect_external_plugin_file(&canon_plugin)?;

    match info.compat {
        ExternalPluginCompat::OpenDefDll | ExternalPluginCompat::CliExecutable => {}
        ExternalPluginCompat::PackedUpx => {
            return Err(format!(
                "{} is UPX-packed ({}). Unpack offline with `upx -d` or select its native kiviTuner equivalent.",
                info.file_name, info.compat_reason
            ));
        }
        ExternalPluginCompat::HostAuthRequired => {
            return Err(format!(
                "{} requires official host-application authentication ({}).",
                info.file_name, info.compat_reason
            ));
        }
        ExternalPluginCompat::Unsupported => {
            return Err(format!(
                "{} cannot be executed: {}",
                info.file_name, info.compat_reason
            ));
        }
    }

    let (doc_id, rom_bytes, snap_sha) =
        snapshot_workspace_rom_for_external(state, expected_rom_revision)?;

    let sandbox = TempSandboxDir::create()?;
    let in_rom = sandbox.path().join("input_rom.bin");
    let out_rom = sandbox.path().join("repaired_rom.bin");
    write_temp_rom_file(&in_rom, &rom_bytes)?;

    let mut cmd = build_plugin_command(
        &info,
        &canon_plugin,
        bridge_path,
        &action_norm,
        &in_rom,
        &out_rom,
    )?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn external plugin process: {e}"))?;
    let (exit_status, stdout, stderr) = wait_with_timeout(child, EXTERNAL_PLUGIN_TIMEOUT)?;

    let last_line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(str::trim)
        .unwrap_or("");
    let parsed: BridgeJsonOutput = serde_json::from_str(last_line).map_err(|_| {
        let err_snippet = stderr.trim();
        format!(
            "External plugin exited ({}) without valid JSON result. stdout='{}' stderr='{}'",
            exit_status,
            last_line,
            err_snippet.chars().take(240).collect::<String>()
        )
    })?;

    if parsed.status == "host_auth_required" {
        return Ok(ExternalPluginRunPayload {
            status: "host_auth_required".to_string(),
            ok: false,
            modified: false,
            message: if parsed.message.is_empty() {
                "Plugin declined standalone call without WinOLS host authentication".to_string()
            } else {
                parsed.message
            },
            applied_to_workspace: false,
            sha256: None,
            repaired_bytes: None,
            compat: ExternalPluginCompat::HostAuthRequired,
        });
    }

    if action_norm == "repair" && parsed.ok && out_rom.is_file() {
        let repaired = read_sandbox_output_rom(&out_rom)?;
        if repaired.len() != rom_bytes.len() {
            return Err(format!(
                "External plugin changed ROM length from {} to {} bytes (rejected for safety)",
                rom_bytes.len(),
                repaired.len()
            ));
        }
        let changed = repaired != rom_bytes;
        if changed && apply_to_loaded {
            let label = format!("External checksum repair: {}", info.file_name);
            let maybe_hashes = apply_repaired_slice_if_unchanged(
                state,
                &repaired,
                doc_id.as_deref(),
                &snap_sha,
                &label,
            )?;
            let Some(hashes) = maybe_hashes else {
                return Err(
                    "Active ROM changed or switched while external plugin was running; repaired output was discarded to protect your workspace."
                        .to_string(),
                );
            };
            return Ok(ExternalPluginRunPayload {
                status: "ok".to_string(),
                ok: true,
                modified: true,
                message: parsed.message,
                applied_to_workspace: true,
                sha256: Some(hashes.sha256),
                repaired_bytes: None,
                compat: info.compat,
            });
        }
        return Ok(ExternalPluginRunPayload {
            status: parsed.status,
            ok: parsed.ok,
            modified: changed,
            message: parsed.message,
            applied_to_workspace: false,
            sha256: None,
            repaired_bytes: if changed { Some(repaired) } else { None },
            compat: info.compat,
        });
    }

    Ok(ExternalPluginRunPayload {
        status: if parsed.status.is_empty() {
            if parsed.ok { "ok" } else { "stale" }.to_string()
        } else {
            parsed.status
        },
        ok: parsed.ok,
        modified: parsed.modified,
        message: parsed.message,
        applied_to_workspace: false,
        sha256: None,
        repaired_bytes: None,
        compat: info.compat,
    })
}

#[tauri::command]
pub fn run_external_checksum_plugin_cmd(
    plugin_path: String,
    action: String,
    bridge_path: Option<String>,
    apply_to_loaded: Option<bool>,
    expected_rom_revision: Option<u64>,
    state: State<'_, AppState>,
) -> Result<ExternalPluginRunPayload, String> {
    let canon_plugin = validate_regular_file(&plugin_path, "External plugin")?;
    let is_scanned = lock_or_err(&state.external_plugin_allowlist, "external_plugin_allowlist")?
        .contains(&canon_plugin);
    if !is_scanned {
        return Err(
            "External checksum plugin must be scanned in the Plugins directory before execution."
                .to_string(),
        );
    }
    run_external_checksum_plugin_inner(
        &canon_plugin.to_string_lossy(),
        &action,
        bridge_path.as_deref(),
        apply_to_loaded.unwrap_or(true),
        expected_rom_revision,
        &state,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn scans_runs_cli_plugin_and_rejects_stale_revision_commit() {
        use std::os::unix::fs::PermissionsExt;
        let sandbox = TempSandboxDir::create().unwrap();
        let plugin = sandbox.path().join("mock_cs_plugin.py");
        let script = r#"#!/usr/bin/env python3
import argparse, json, pathlib
p = argparse.ArgumentParser()
p.add_argument("--action", required=True)
p.add_argument("--rom", required=True)
p.add_argument("--out", required=True)
a = p.parse_args()
b = bytearray(pathlib.Path(a.rom).read_bytes())
expected = sum(b[:-1]) & 0xFF
if a.action == "verify":
    ok = b[-1] == expected
    print(json.dumps({"status": "ok" if ok else "stale", "ok": ok, "modified": False, "message": "Sum8 check"}))
else:
    changed = b[-1] != expected
    b[-1] = expected
    pathlib.Path(a.out).write_bytes(bytes(b))
    print(json.dumps({"status": "ok", "ok": True, "modified": changed, "message": "Sum8 repaired"}))
"#;
        std::fs::write(&plugin, script).unwrap();
        let mut perms = std::fs::metadata(&plugin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&plugin, perms).unwrap();

        let scan = scan_external_checksum_plugins_inner(&sandbox.path().to_string_lossy()).unwrap();
        assert_eq!(scan.plugins.len(), 1);
        assert_eq!(scan.plugins[0].compat, ExternalPluginCompat::CliExecutable);

        let state = AppState::default();
        let mut rom = vec![1u8; 64];
        rom[63] = 0xFF; // intentionally stale (expected 63)
        crate::commands::rom::load_bin_data_with_meta(&rom, Some("test.bin"), None, &state).unwrap();

        let verify_bad = run_external_checksum_plugin_inner(
            &plugin.to_string_lossy(),
            "verify",
            None,
            false,
            None,
            &state,
        )
        .unwrap();
        assert!(!verify_bad.ok);
        assert_eq!(verify_bad.status, "stale");

        let rev_before = state.revisions().rom_revision;
        let rep = run_external_checksum_plugin_inner(
            &plugin.to_string_lossy(),
            "repair",
            None,
            true,
            Some(rev_before),
            &state,
        )
        .unwrap();
        assert!(rep.ok);
        assert!(rep.modified);
        assert!(rep.applied_to_workspace);

        let verify_ok = run_external_checksum_plugin_inner(
            &plugin.to_string_lossy(),
            "verify",
            None,
            false,
            None,
            &state,
        )
        .unwrap();
        assert!(verify_ok.ok);

        // Stale revision guard must refuse repair if expected_rom_revision mismatches current revision.
        let stale_err = run_external_checksum_plugin_inner(
            &plugin.to_string_lossy(),
            "repair",
            None,
            true,
            Some(rev_before),
            &state,
        )
        .unwrap_err();
        assert!(stale_err.contains("revision"));
    }
}
