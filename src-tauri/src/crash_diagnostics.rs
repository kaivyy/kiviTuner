//! Bounded, PII-scrubbed panic crash diagnostics and exportable support bundle.

use crate::commands::AppState;
use serde::{Deserialize, Serialize};
use std::fs;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;

pub const CRASH_DIR_NAME: &str = "crashes";
pub const MAX_RETAINED_CRASH_FILES: usize = 20;
const MAX_MESSAGE_BYTES: usize = 1024;
const MAX_CRASH_FILE_BYTES: u64 = 64 * 1024;

static CRASH_SEQ: AtomicU64 = AtomicU64::new(0);
static PANIC_HOOK_ONCE: Once = Once::new();

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CrashReportRecord {
    pub schema_version: u32,
    pub report_id: String,
    pub timestamp_ms: u64,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub message: String,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CrashDiagnosticsSummary {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub report_count: usize,
    pub max_retained_reports: usize,
    pub recent_reports: Vec<CrashReportRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticWorkspaceMeta {
    pub rom_loaded: bool,
    pub rom_size: usize,
    pub document_count: usize,
    pub map_count: usize,
    pub rom_revision: u64,
    pub maps_revision: u64,
    pub workspace_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticSupportBundle {
    pub schema_version: u32,
    pub exported_at_ms: u64,
    pub diagnostics: CrashDiagnosticsSummary,
    pub workspace: Option<DiagnosticWorkspaceMeta>,
    pub process_health: crate::procwatch::ProcessMemorySnapshot,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn scrub_prefixed_user_path(text: &str, prefix: &str, replacement: &str, case_insensitive: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0;
    let hay = if case_insensitive {
        text.to_ascii_lowercase()
    } else {
        text.to_string()
    };
    let needle = if case_insensitive {
        prefix.to_ascii_lowercase()
    } else {
        prefix.to_string()
    };

    while idx < text.len() {
        if let Some(rel) = hay[idx..].find(&needle) {
            let match_start = idx + rel;
            out.push_str(&text[idx..match_start]);
            let after_prefix = match_start + prefix.len();
            let rest = &text[after_prefix..];
            let seg_end = rest
                .find(['/', '\\', ' ', '\t', '\n', '\r', ':', '"', '\''])
                .unwrap_or(rest.len());
            out.push_str(replacement);
            idx = after_prefix + seg_end;
        } else {
            out.push_str(&text[idx..]);
            break;
        }
    }
    out
}

fn scrub_windows_drive_users(text: &str) -> String {
    let mut cur = text.to_string();
    for drive in 'a'..='z' {
        let lower_backslash = format!("{drive}:\\users\\");
        let lower_slash = format!("{drive}:/users/");
        if cur.to_ascii_lowercase().contains(&lower_backslash) {
            cur = scrub_prefixed_user_path(&cur, &lower_backslash, "<WIN_HOME>", true);
        }
        if cur.to_ascii_lowercase().contains(&lower_slash) {
            cur = scrub_prefixed_user_path(&cur, &lower_slash, "<WIN_HOME>", true);
        }
    }
    cur
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        if idx + ch.len_utf8() > max_bytes {
            break;
        }
        end = idx + ch.len_utf8();
    }
    let mut out = s[..end].to_string();
    out.push_str("...[truncated]");
    out
}

/// Redacts OS usernames, home directory paths, and bounds text size for safe crash logging.
pub fn sanitize_pii_text(raw: &str) -> String {
    let mut sanitized = raw.replace(['\r', '\0'], " ");

    // Replace runtime environment paths/usernames longest-first so home dir precedes bare username.
    let mut env_tokens: Vec<(String, &'static str)> = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim().to_string();
            if trimmed.len() >= 2 {
                env_tokens.push((trimmed, "<HOME>"));
            }
        }
    }
    for key in ["USER", "USERNAME", "LOGNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim().to_string();
            if trimmed.len() >= 2 && trimmed != "root" {
                env_tokens.push((trimmed, "<USER>"));
            }
        }
    }
    env_tokens.sort_by_key(|t| std::cmp::Reverse(t.0.len()));
    for (needle, repl) in env_tokens {
        if sanitized.contains(&needle) {
            sanitized = sanitized.replace(&needle, repl);
        }
    }

    sanitized = scrub_prefixed_user_path(&sanitized, "/home/", "<HOME>", false);
    sanitized = scrub_prefixed_user_path(&sanitized, "/Users/", "<HOME>", false);
    sanitized = scrub_windows_drive_users(&sanitized);

    truncate_utf8(sanitized.trim(), MAX_MESSAGE_BYTES)
}

fn format_panic_payload(info: &PanicHookInfo<'_>) -> String {
    if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "Non-string panic payload".to_string()
    }
}

pub fn resolve_crash_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?;
    Ok(base.join(CRASH_DIR_NAME))
}

fn enforce_crash_retention(crash_dir: &Path, max_files: usize) {
    let Ok(entries) = fs::read_dir(crash_dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_string_lossy().to_string();
            if name.starts_with("crash-") && name.ends_with(".json") {
                Some((name, p))
            } else {
                None
            }
        })
        .collect();

    if files.len() <= max_files {
        return;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let excess = files.len() - max_files;
    for (_, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

/// Writes one sanitized panic report into `crash_dir`, pruning old files past retention limit.
pub fn write_crash_report_to_dir(
    crash_dir: &Path,
    raw_message: &str,
    raw_location: Option<&str>,
) -> Result<CrashReportRecord, String> {
    fs::create_dir_all(crash_dir)
        .map_err(|e| format!("Failed to create crash directory: {e}"))?;

    let ts = now_ms();
    let seq = CRASH_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let report_id = format!("crash-{ts:013}-{pid}-{seq:04}");

    let record = CrashReportRecord {
        schema_version: 1,
        report_id: report_id.clone(),
        timestamp_ms: ts,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        message: sanitize_pii_text(raw_message),
        location: raw_location.map(sanitize_pii_text),
    };

    let json = serde_json::to_string_pretty(&record)
        .map_err(|e| format!("Failed to serialize crash report: {e}"))?;
    let target_path = crash_dir.join(format!("{report_id}.json"));
    let tmp_path = crash_dir.join(format!(".{report_id}.tmp"));
    fs::write(&tmp_path, json.as_bytes())
        .map_err(|e| format!("Failed to write temp crash file: {e}"))?;
    fs::rename(&tmp_path, &target_path)
        .map_err(|e| format!("Failed to commit crash report: {e}"))?;

    enforce_crash_retention(crash_dir, MAX_RETAINED_CRASH_FILES);
    Ok(record)
}

/// Reads sanitized crash reports from `crash_dir` newest-first, ignoring corrupt/oversized files.
pub fn read_crash_reports_from_dir(crash_dir: &Path) -> Vec<CrashReportRecord> {
    let Ok(entries) = fs::read_dir(crash_dir) else {
        return Vec::new();
    };
    let mut records: Vec<CrashReportRecord> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_string_lossy();
            if !name.starts_with("crash-") || !name.ends_with(".json") {
                return None;
            }
            let meta = fs::metadata(&p).ok()?;
            if meta.len() > MAX_CRASH_FILE_BYTES {
                return None;
            }
            let raw = fs::read_to_string(&p).ok()?;
            let mut rec: CrashReportRecord = serde_json::from_str(&raw).ok()?;
            rec.message = sanitize_pii_text(&rec.message);
            rec.location = rec.location.as_deref().map(sanitize_pii_text);
            Some(rec)
        })
        .collect();

    records.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms).then_with(|| b.report_id.cmp(&a.report_id)));
    records.truncate(MAX_RETAINED_CRASH_FILES);
    records
}

pub fn summarize_crash_dir(crash_dir: &Path) -> CrashDiagnosticsSummary {
    let recent_reports = read_crash_reports_from_dir(crash_dir);
    CrashDiagnosticsSummary {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        report_count: recent_reports.len(),
        max_retained_reports: MAX_RETAINED_CRASH_FILES,
        recent_reports,
    }
}

pub fn try_collect_workspace_meta(state: &AppState) -> Option<DiagnosticWorkspaceMeta> {
    let mem_guard = state.memory.try_lock().ok()?;
    let docs_guard = state.documents.try_lock().ok()?;
    let maps_guard = state.maps.try_lock().ok()?;
    Some(DiagnosticWorkspaceMeta {
        rom_loaded: mem_guard.is_some(),
        rom_size: mem_guard.as_ref().map_or(0, |m| m.len()),
        document_count: docs_guard.docs.len(),
        map_count: maps_guard.len(),
        rom_revision: state.rom_revision.load(Ordering::Relaxed),
        maps_revision: state.maps_revision.load(Ordering::Relaxed),
        workspace_revision: state.workspace_revision.load(Ordering::Relaxed),
    })
}

pub fn build_diagnostic_bundle_json(crash_dir: &Path, state: &AppState) -> Result<String, String> {
    let bundle = DiagnosticSupportBundle {
        schema_version: 1,
        exported_at_ms: now_ms(),
        diagnostics: summarize_crash_dir(crash_dir),
        workspace: try_collect_workspace_meta(state),
        process_health: crate::procwatch::capture_process_memory_snapshot_with_state(state),
    };
    serde_json::to_string_pretty(&bundle)
        .map_err(|e| format!("Failed to serialize diagnostic bundle: {e}"))
}

/// Installs the process panic hook once, logging sanitized diagnostics cleanly without deadlocking.
pub fn install_panic_hook(app_handle: tauri::AppHandle) {
    let Ok(crash_dir) = resolve_crash_dir(&app_handle) else {
        return;
    };
    PANIC_HOOK_ONCE.call_once(move || {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = format_panic_payload(info);
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));

            if let Ok(rec) = write_crash_report_to_dir(&crash_dir, &msg, loc.as_deref()) {
                eprintln!(
                    "[kiviTuner crash_diagnostics] Saved {} ({})",
                    rec.report_id, rec.message
                );
            }

            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::workspace_session::try_save_workspace_session_non_blocking(&app_handle);
            }));

            prev(info);
        }));
    });
}

#[tauri::command]
pub fn get_crash_diagnostics_summary_cmd(
    app: tauri::AppHandle,
) -> Result<CrashDiagnosticsSummary, String> {
    let crash_dir = resolve_crash_dir(&app)?;
    Ok(summarize_crash_dir(&crash_dir))
}

#[tauri::command]
pub fn export_diagnostic_bundle_cmd(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let crash_dir = resolve_crash_dir(&app)?;
    build_diagnostic_bundle_json(&crash_dir, &state)
}

#[tauri::command]
pub fn get_process_health_cmd(
    state: tauri::State<'_, AppState>,
) -> crate::procwatch::ProcessMemorySnapshot {
    crate::procwatch::capture_process_memory_snapshot_with_state(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "kivituner_diag_{tag}_{}_{}",
                std::process::id(),
                now_ms()
            ));
            let _ = fs::create_dir_all(&dir);
            Self(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn sanitize_pii_text_redacts_home_and_user_paths_across_platforms() {
        let raw = "panic at /home/alice/secret_tunes/bin.rom and /Users/bob/Desktop/test and C:\\Users\\carol\\AppData\\Local\\file.json";
        let clean = sanitize_pii_text(raw);
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("bob"));
        assert!(!clean.contains("carol"));
        assert!(clean.contains("<HOME>"));
        assert!(clean.contains("<WIN_HOME>"));
    }

    #[test]
    fn write_crash_report_enforces_bounded_retention_and_readable_bundle() {
        let tmp = TempDirGuard::new("retention");
        for idx in 0..25 {
            write_crash_report_to_dir(
                tmp.path(),
                &format!("boom #{idx} /home/tester/tune_{idx}.bin"),
                Some("/home/tester/repo/src-tauri/src/lib.rs:10:1"),
            )
            .expect("write crash");
        }

        let summary = summarize_crash_dir(tmp.path());
        assert_eq!(summary.report_count, MAX_RETAINED_CRASH_FILES);
        assert!(summary.recent_reports.iter().all(|r| !r.message.contains("tester")));
        assert!(summary
            .recent_reports
            .iter()
            .all(|r| r.location.as_deref().is_some_and(|l| !l.contains("tester"))));

        let state = AppState::default();
        let bundle_json = build_diagnostic_bundle_json(tmp.path(), &state).expect("bundle");
        assert!(!bundle_json.contains("tester"));
        assert!(bundle_json.contains("\"schema_version\": 1"));
        assert!(bundle_json.contains("\"process_health\""));
    }
}
