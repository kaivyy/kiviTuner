//! Cross-platform application update checker, verified downloader, and installer trigger.
//!
//! Uses GitHub Releases metadata as the canonical source when no signed Tauri updater
//! public key is configured, and coordinates smoothly with `tauri-plugin-updater` when
//! release builds supply a signing keypair.

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

static DOWNLOAD_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

struct DownloadInFlightGuard;
impl Drop for DownloadInFlightGuard {
    fn drop(&mut self) {
        DOWNLOAD_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/kaivyy/kiviTuner/releases/latest";
pub const UPDATE_PROGRESS_EVENT: &str = "kivituner:update-progress";
pub const MAX_SHA256_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const MAX_UPDATE_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GithubReleasePayload {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    prerelease: bool,
    draft: bool,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: Option<String>,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub sha256_url: Option<String>,
    pub signed_updater_ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: u8,
    pub phase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInstallResult {
    pub mode: String,
    pub should_exit: bool,
    pub downloaded_path: String,
    pub message: String,
}

/// Parses a clean `major.minor.patch` version (with optional leading `v` and suffix).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let (core, has_pre) = match trimmed.split_once('-') {
        Some((c, _)) => (c, true),
        None => (trimmed, false),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch_raw = parts.next()?.split('+').next()?;
    let patch = patch_raw.parse::<u64>().ok()?;
    Some((major, minor, patch, has_pre))
}

/// Returns `true` when `latest` represents a newer semantic release than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver(current), parse_semver(latest)) else {
        return false;
    };
    let cur_core = (cur.0, cur.1, cur.2);
    let lat_core = (lat.0, lat.1, lat.2);
    if lat_core != cur_core {
        return lat_core > cur_core;
    }
    // Stable release (no pre-release suffix) supersedes same numeric pre-release.
    cur.3 && !lat.3
}

/// Picks the best platform-native installer asset for `(target_os, target_arch)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxPackageMode {
    AppImage,
    SystemDeb,
    Portable,
}

/// Detects whether the Linux binary runs inside an AppImage or a system `.deb` path.
pub fn detect_linux_package_mode_with(
    has_appimage_env: bool,
    exe_path: Option<&std::path::Path>,
) -> LinuxPackageMode {
    if has_appimage_env {
        return LinuxPackageMode::AppImage;
    }
    if let Some(p) = exe_path {
        let s = p.to_string_lossy();
        if s.starts_with("/usr/bin/") || s.starts_with("/usr/local/bin/") || s.starts_with("/opt/") {
            return LinuxPackageMode::SystemDeb;
        }
    }
    LinuxPackageMode::Portable
}

pub fn detect_linux_package_mode() -> LinuxPackageMode {
    let exe = std::env::current_exe().ok();
    detect_linux_package_mode_with(std::env::var_os("APPIMAGE").is_some(), exe.as_deref())
}

struct PartFileCleanup<'a> {
    path: &'a std::path::Path,
    active: bool,
}

impl<'a> PartFileCleanup<'a> {
    fn new(path: &'a std::path::Path) -> Self {
        Self { path, active: true }
    }
    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for PartFileCleanup<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_file(self.path);
        }
    }
}

/// Picks the preferred installer asset for the given platform and runtime install mode.
pub fn select_platform_asset_for_mode<'a>(
    assets: &'a [ReleaseAsset],
    target_os: &str,
    target_arch: &str,
    linux_mode: LinuxPackageMode,
) -> Option<&'a ReleaseAsset> {
    let candidates: Vec<(&'a ReleaseAsset, i32)> = assets
        .iter()
        .filter_map(|asset| {
            let lower = asset.name.to_lowercase();
            if lower.ends_with(".sig") || lower.ends_with(".json") || lower == "sha256sums.txt" {
                return None;
            }
            let score = match target_os {
                "windows" => {
                    let is_x86_target = target_arch == "x86";
                    let is_x86_asset = (lower.contains("x86") && !lower.contains("x86_64"))
                        || lower.contains("i686")
                        || lower.contains("win32");
                    let is_x64_asset = lower.contains("x64")
                        || lower.contains("x86_64")
                        || lower.contains("amd64");
                    if is_x86_target && !is_x86_asset {
                        return None;
                    }
                    if !is_x86_target && is_x86_asset {
                        return None;
                    }
                    let arch_bonus = if (!is_x86_target && is_x64_asset)
                        || (is_x86_target && is_x86_asset)
                    {
                        20
                    } else {
                        0
                    };
                    if lower.ends_with("-setup.exe") || lower.ends_with(".exe") {
                        100 + arch_bonus
                    } else if lower.ends_with(".msi") {
                        80 + arch_bonus
                    } else {
                        return None;
                    }
                }
                "linux" => {
                    match linux_mode {
                        LinuxPackageMode::SystemDeb => {
                            if lower.ends_with(".deb") {
                                120
                            } else if lower.ends_with(".appimage") {
                                90
                            } else if lower.ends_with(".rpm") {
                                60
                            } else {
                                return None;
                            }
                        }
                        LinuxPackageMode::AppImage | LinuxPackageMode::Portable => {
                            if lower.ends_with(".appimage") {
                                100
                            } else if lower.ends_with(".deb") {
                                80
                            } else if lower.ends_with(".rpm") {
                                60
                            } else {
                                return None;
                            }
                        }
                    }
                }
                "macos" => {
                    let wants_arm = target_arch == "aarch64" || target_arch == "arm64";
                    let is_arm_asset = lower.contains("aarch64") || lower.contains("arm64");
                    let is_x64_asset = lower.contains("x64") || lower.contains("x86_64");
                    if (wants_arm && is_x64_asset) || (!wants_arm && is_arm_asset) {
                        return None;
                    }
                    let arch_bonus = if (wants_arm && is_arm_asset) || (!wants_arm && is_x64_asset)
                    {
                        20
                    } else {
                        10
                    };
                    if lower.ends_with(".dmg") {
                        100 + arch_bonus
                    } else if lower.ends_with(".app.tar.gz") {
                        70 + arch_bonus
                    } else {
                        return None;
                    }
                }
                _ => return None,
            };
            Some((asset, score))
        })
        .collect();

    candidates
        .into_iter()
        .max_by_key(|(_, score)| *score)
        .map(|(asset, _)| asset)
}

pub fn select_platform_asset<'a>(
    assets: &'a [ReleaseAsset],
    target_os: &str,
    target_arch: &str,
) -> Option<&'a ReleaseAsset> {
    select_platform_asset_for_mode(assets, target_os, target_arch, LinuxPackageMode::AppImage)
}

/// Extracts an expected lowercase SHA-256 hex digest for `asset_name` from `SHA256SUMS.txt`.
pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim();
    if target.is_empty() {
        return None;
    }
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name_raw) = parts.next() else {
            continue;
        };
        let clean_name = name_raw.trim_start_matches('*');
        if clean_name == target
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn has_signed_updater_config(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
}

/// Restricts update downloads and manifests to official `kaivyy/kiviTuner` GitHub endpoints.
pub fn is_allowed_release_url_strict(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let target = rest.split(['?', '#']).next().unwrap_or("");
    if target.contains('@') || target.contains('\\') {
        return false;
    }
    let Some((authority, path)) = target.split_once('/') else {
        return false;
    };
    if authority.is_empty() {
        return false;
    }
    let lower_target = target.to_ascii_lowercase();
    if lower_target.contains("%2e") || lower_target.contains("%2f") || lower_target.contains("%5c")
    {
        return false;
    }
    if path.split('/').any(|seg| seg == ".." || seg == ".") {
        return false;
    }
    url.starts_with("https://github.com/kaivyy/kiviTuner/releases/download/")
        || url.starts_with("https://api.github.com/repos/kaivyy/kiviTuner/")
}

/// Strips path components and rejects filenames outside `[A-Za-z0-9._-]`.
pub fn sanitize_asset_filename_strict(raw: &str) -> Option<String> {
    let name = PathBuf::from(raw).file_name()?.to_string_lossy().to_string();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return None;
    }
    Some(name)
}

/// Fails closed when the release SHA-256 manifest entry is absent or mismatches the download.
pub fn verify_required_sha256(expected: Option<&str>, actual: &str) -> Result<(), String> {
    let exp = expected
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Update blocked: SHA-256 manifest is missing or unavailable".to_string())?;
    if exp != actual {
        return Err(format!(
            "SHA-256 verification failed (expected {exp}, got {actual})"
        ));
    }
    Ok(())
}

pub fn is_allowed_redirect_url_strict(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "objects.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
            )
        )
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many HTTP redirects while fetching release asset")
        } else if is_allowed_redirect_url_strict(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("blocked redirect to untrusted update host")
        }
    });
    reqwest::Client::builder()
        .https_only(true)
        .redirect(policy)
        .user_agent(format!("kiviTuner/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("failed to build update HTTP client: {e}"))
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let signed_updater_ready = has_signed_updater_config(&app);

    let client = build_http_client(12)?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("failed to query release feed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("release server returned status {}", resp.status()));
    }

    let payload: GithubReleasePayload = resp
        .json()
        .await
        .map_err(|e| format!("failed to parse release metadata: {e}"))?;

    if payload.draft || payload.prerelease {
        return Ok(UpdateCheckResult {
            update_available: false,
            current_version: current.clone(),
            latest_version: current,
            release_name: payload.name,
            release_notes: String::new(),
            published_at: payload.published_at,
            release_url: payload.html_url,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            sha256_url: None,
            signed_updater_ready,
        });
    }

    let latest_clean = payload
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let update_available = is_newer_version(&current, &latest_clean);
    let selected = select_platform_asset_for_mode(
        &payload.assets,
        std::env::consts::OS,
        std::env::consts::ARCH,
        detect_linux_package_mode(),
    );
    let sha_asset = payload
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));

    Ok(UpdateCheckResult {
        update_available,
        current_version: current,
        latest_version: latest_clean,
        release_name: payload.name,
        release_notes: payload.body.unwrap_or_default(),
        published_at: payload.published_at,
        release_url: payload.html_url,
        asset_name: selected.map(|a| a.name.clone()),
        asset_url: selected.map(|a| a.browser_download_url.clone()),
        asset_size: selected.map(|a| a.size),
        sha256_url: sha_asset.map(|a| a.browser_download_url.clone()),
        signed_updater_ready,
    })
}

fn emit_progress(app: &AppHandle, downloaded: u64, total: Option<u64>, phase: &str) {
    let percent = match total {
        Some(t) if t > 0 => ((downloaded.saturating_mul(100)) / t).min(100) as u8,
        _ => 0,
    };
    let _ = app.emit(
        UPDATE_PROGRESS_EVENT,
        UpdateProgressEvent {
            downloaded,
            total,
            percent,
            phase: phase.to_string(),
        },
    );
}

#[tauri::command]
pub async fn download_and_install_update(
    asset_url: String,
    asset_name: String,
    sha256_url: Option<String>,
    app: AppHandle,
) -> Result<UpdateInstallResult, String> {
    if has_signed_updater_config(&app) {
        return Err(
            "Unsigned update fallback is disabled when signed Tauri updater is configured."
                .to_string(),
        );
    }

    if DOWNLOAD_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return Err("An update download is already in progress.".to_string());
    }
    let _in_flight_guard = DownloadInFlightGuard;

    if !is_allowed_release_url_strict(&asset_url) {
        return Err("Refusing update download from unverified host".to_string());
    }
    if let Some(ref sum_url) = sha256_url {
        if !is_allowed_release_url_strict(sum_url) {
            return Err("Refusing checksum manifest from unverified host".to_string());
        }
    }

    let clean_name = sanitize_asset_filename_strict(&asset_name)
        .ok_or_else(|| "Invalid asset filename".to_string())?;
    let temp_nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let (base_dir, used_temp_fallback) = match app.path().app_cache_dir() {
        Ok(dir) => (dir, false),
        Err(_) => (
            std::env::temp_dir().join(format!(
                "kivituner-updates-{}-{temp_nonce}",
                std::process::id()
            )),
            true,
        ),
    };
    let update_dir = base_dir.join("updates");
    #[cfg(unix)]
    if used_temp_fallback {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&base_dir)
            .map_err(|e| format!("failed to prepare secure update directory: {e}"))?;
    }
    std::fs::create_dir_all(&update_dir)
        .map_err(|e| format!("failed to prepare update directory: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&update_dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("failed to restrict update directory permissions: {e}"))?;
    }
    #[cfg(not(unix))]
    let _ = used_temp_fallback;
    let dest_path = update_dir.join(&clean_name);

    let client = build_http_client(300)?;
    emit_progress(&app, 0, None, "Connecting to release server...");

    let expected_sha = if let Some(ref sum_url) = sha256_url {
        let resp = client
            .get(sum_url)
            .send()
            .await
            .map_err(|e| format!("checksum manifest request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "checksum manifest returned status {}",
                resp.status()
            ));
        }
        if resp
            .content_length()
            .is_some_and(|len| len > MAX_SHA256_MANIFEST_BYTES)
        {
            return Err("checksum manifest exceeds maximum allowed size".to_string());
        }
        let mut sum_buf = Vec::new();
        let mut sum_stream = resp.bytes_stream();
        while let Some(chunk_res) = sum_stream.next().await {
            let chunk = chunk_res.map_err(|e| format!("checksum manifest read failed: {e}"))?;
            if (sum_buf.len() as u64).saturating_add(chunk.len() as u64)
                > MAX_SHA256_MANIFEST_BYTES
            {
                return Err("checksum manifest exceeds 1 MiB limit".to_string());
            }
            sum_buf.extend_from_slice(&chunk);
        }
        let txt = String::from_utf8(sum_buf)
            .map_err(|_| "checksum manifest is not valid UTF-8".to_string())?;
        parse_sha256_for_asset(&txt, &clean_name)
    } else {
        None
    };
    let expected_sha = expected_sha
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Update blocked: SHA-256 manifest is missing or unavailable".to_string())?;

    let resp = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("asset download returned status {}", resp.status()));
    }
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_UPDATE_DOWNLOAD_BYTES)
    {
        return Err("Update download rejected: package exceeds 512 MiB safety limit".to_string());
    }

    let total = resp.content_length();
    emit_progress(&app, 0, total, "Downloading update package...");

    let part_path = update_dir.join(format!("{clean_name}.part"));
    let _ = std::fs::remove_file(&part_path);
    let mut part_guard = PartFileCleanup::new(&part_path);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part_path)
        .map_err(|e| format!("failed to create update file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut stream = resp.bytes_stream();
    let mut last_emit = Instant::now();

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("stream error while downloading: {e}"))?;
        let next_total = downloaded
            .checked_add(chunk.len() as u64)
            .ok_or_else(|| "Update download size overflow".to_string())?;
        if next_total > MAX_UPDATE_DOWNLOAD_BYTES {
            return Err("Update download aborted: exceeded 512 MiB safety limit".to_string());
        }
        file.write_all(&chunk)
            .map_err(|e| format!("disk write error: {e}"))?;
        hasher.update(&chunk);
        downloaded = next_total;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            emit_progress(&app, downloaded, total, "Downloading update package...");
            last_emit = Instant::now();
        }
    }
    file.flush()
        .map_err(|e| format!("failed to flush update file: {e}"))?;
    drop(file);

    let digest_hex = format!("{:x}", hasher.finalize());
    verify_required_sha256(Some(&expected_sha), &digest_hex)?;

    if dest_path.exists() {
        let _ = std::fs::remove_file(&dest_path);
    }
    std::fs::rename(&part_path, &dest_path)
        .map_err(|e| format!("failed to finalize update package: {e}"))?;
    part_guard.disarm();

    crate::workspace_session::save_workspace_session_best_effort(&app);
    emit_progress(&app, downloaded, total.or(Some(downloaded)), "Applying update...");

    apply_downloaded_package(&app, &dest_path, &clean_name)
}

fn shutdown_all_windows_and_exit(app: &AppHandle) {
    if SHUTTING_DOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::workspace_session::save_workspace_session_best_effort(app);
    for (_, window) in app.webview_windows() {
        let _ = window.destroy();
    }
    app.exit(0);
}

#[cfg(any(target_os = "linux", test))]
fn replace_appimage_atomic(new_pkg: &std::path::Path, target: &std::path::Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "AppImage target has no parent directory".to_string())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = parent.join(format!(".kivituner-appimage.{}.{nonce}.tmp", std::process::id()));

    let mut src = std::fs::File::open(new_pkg)
        .map_err(|e| format!("failed to open staged AppImage: {e}"))?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| format!("failed to create sibling temp AppImage: {e}"))?;

    let write_res = (|| -> Result<(), String> {
        std::io::copy(&mut src, &mut dst)
            .map_err(|e| format!("failed to copy AppImage binary: {e}"))?;
        dst.sync_all()
            .map_err(|e| format!("failed to flush AppImage binary: {e}"))?;
        drop(dst);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&tmp)
                .map_err(|e| format!("failed to inspect temp AppImage: {e}"))?
                .permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&tmp, perms)
                .map_err(|e| format!("failed to mark AppImage executable: {e}"))?;
        }
        std::fs::rename(&tmp, target)
            .map_err(|e| format!("failed to atomically replace AppImage binary: {e}"))?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    write_res
}

fn apply_downloaded_package(
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))] app: &AppHandle,
    dest_path: &PathBuf,
    clean_name: &str,
) -> Result<UpdateInstallResult, String> {
    let path_str = dest_path.to_string_lossy().to_string();
    #[cfg_attr(
        not(any(target_os = "linux", target_os = "windows")),
        allow(unused_variables)
    )]
    let lower = clean_name.to_lowercase();

    #[cfg(target_os = "linux")]
    {
        if lower.ends_with(".appimage") {
            if let Ok(appimage_env) = std::env::var("APPIMAGE") {
                let target = PathBuf::from(&appimage_env);
                if target.exists() {
                    replace_appimage_atomic(dest_path, &target)?;
                    return Ok(UpdateInstallResult {
                        mode: "restart_ready".to_string(),
                        should_exit: false,
                        downloaded_path: appimage_env,
                        message: "Update installed cleanly (existing data preserved). Click Restart App Now to launch the new version."
                            .to_string(),
                    });
                }
            }
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(dest_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = std::fs::set_permissions(dest_path, perms);
            }
        }

        if lower.ends_with(".deb") {
            if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
                let _ = Command::new("xdg-open").arg(&path_str).spawn();
            }
            return Ok(UpdateInstallResult {
                mode: "deb_package_ready".to_string(),
                should_exit: false,
                downloaded_path: path_str.clone(),
                message: format!(
                    "Verified .deb downloaded to {path_str}. Upgrade via your package manager (e.g. sudo apt install \"{path_str}\"). Existing projects & preferences are preserved."
                ),
            });
        }

        if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let _ = Command::new("xdg-open").arg(&path_str).spawn();
        }
        return Ok(UpdateInstallResult {
            mode: "package_opened".to_string(),
            should_exit: false,
            downloaded_path: path_str,
            message: format!(
                "Update downloaded ({clean_name}). Complete installation in your system package handler and reopen kiviTuner."
            ),
        });
    }

    #[cfg(target_os = "windows")]
    {
        if lower.ends_with(".msi") || lower.ends_with(".exe") {
            if app
                .try_state::<crate::flash_commands::FlashEngineState>()
                .is_some_and(|s| s.is_flash_in_progress())
            {
                return Err(
                    "Update installer paused while an ECU flash operation is in progress. Retry once flashing completes."
                        .to_string(),
                );
            }
            let mut cmd = if lower.ends_with(".msi") {
                let sys32_msiexec = std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
                    .join("System32")
                    .join("msiexec.exe");
                let mut c = Command::new(sys32_msiexec);
                c.args(["/i", &path_str]);
                c
            } else {
                let mut c = Command::new(&path_str);
                let pid = std::process::id().to_string();
                c.args(["--update", "--wait-pid", &pid]);
                c
            };
            cmd.spawn()
                .map_err(|e| format!("failed to launch installer: {e}"))?;
            let app_exit = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(900));
                shutdown_all_windows_and_exit(&app_exit);
            });
            return Ok(UpdateInstallResult {
                mode: "installer_launched".to_string(),
                should_exit: true,
                downloaded_path: path_str,
                message: "Installer launched. kiviTuner will close automatically and relaunch the updated version after installation."
                    .to_string(),
            });
        }
        return Ok(UpdateInstallResult {
            mode: "downloaded".to_string(),
            should_exit: false,
            downloaded_path: path_str,
            message: format!("Downloaded {clean_name}."),
        });
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&path_str).spawn();
        return Ok(UpdateInstallResult {
            mode: "package_opened".to_string(),
            should_exit: false,
            downloaded_path: path_str,
            message: format!(
                "Opened {clean_name}. Drag the new kiviTuner bundle to Applications and relaunch."
            ),
        });
    }

    #[allow(unreachable_code)]
    Ok(UpdateInstallResult {
        mode: "downloaded".to_string(),
        should_exit: false,
        downloaded_path: path_str,
        message: format!("Downloaded {clean_name}."),
    })
}

#[tauri::command]
pub fn exit_for_installer(app: AppHandle) -> Result<(), String> {
    if app
        .try_state::<crate::flash_commands::FlashEngineState>()
        .is_some_and(|s| s.is_flash_in_progress())
    {
        return Err(
            "Cannot exit application while an ECU flash operation is in progress.".to_string(),
        );
    }
    shutdown_all_windows_and_exit(&app);
    Ok(())
}

#[tauri::command]
pub fn restart_app(app: AppHandle) -> Result<(), String> {
    if app
        .try_state::<crate::flash_commands::FlashEngineState>()
        .is_some_and(|s| s.is_flash_in_progress())
    {
        return Err(
            "Cannot restart application while an ECU flash operation is in progress.".to_string(),
        );
    }
    crate::workspace_session::save_workspace_session_best_effort(&app);
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_asset(name: &str) -> ReleaseAsset {
        ReleaseAsset {
            name: name.to_string(),
            browser_download_url: format!(
                "https://github.com/kaivyy/kiviTuner/releases/download/v0.2.0/{name}"
            ),
            size: 12_345_678,
        }
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.9", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.1", "v0.2.0"));
        assert!(is_newer_version("0.2.0-rc.1", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
    }

    #[test]
    fn platform_asset_selection_picks_preferred_native_installers() {
        let assets = vec![
            mk_asset("SHA256SUMS.txt"),
            mk_asset("kiviTuner_0.2.0_x64-setup.exe"),
            mk_asset("kiviTuner_0.2.0_x64_en-US.msi"),
            mk_asset("kiviTuner_0.2.0_x86-setup.exe"),
            mk_asset("kiviTuner_0.2.0_amd64.deb"),
            mk_asset("kiviTuner_0.2.0_amd64.AppImage"),
            mk_asset("kiviTuner_0.2.0_amd64.AppImage.sig"),
            mk_asset("kiviTuner_0.2.0_aarch64.dmg"),
            mk_asset("kiviTuner_0.2.0_x64.dmg"),
        ];

        assert_eq!(
            select_platform_asset(&assets, "windows", "x86_64").map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_x64-setup.exe")
        );
        assert_eq!(
            select_platform_asset(&assets, "windows", "x86").map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_x86-setup.exe")
        );
        assert_eq!(
            select_platform_asset(&assets, "linux", "x86_64").map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_amd64.AppImage")
        );
        assert_eq!(
            select_platform_asset(&assets, "macos", "aarch64").map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_aarch64.dmg")
        );
        assert_eq!(
            select_platform_asset(&assets, "macos", "x86_64").map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_x64.dmg")
        );
    }

    #[test]
    fn sha256_manifest_parser_matches_exact_asset_and_rejects_malformed() {
        let manifest = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  kiviTuner_0.2.0_amd64.AppImage
abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *kiviTuner_0.2.0_x64-setup.exe
short_hash  bad.exe
";
        assert_eq!(
            parse_sha256_for_asset(manifest, "kiviTuner_0.2.0_amd64.AppImage").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256_for_asset(manifest, "kiviTuner_0.2.0_x64-setup.exe").as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert_eq!(parse_sha256_for_asset(manifest, "bad.exe"), None);
        assert_eq!(parse_sha256_for_asset(manifest, "missing.exe"), None);
    }

    #[test]
    fn linux_package_mode_respects_deb_vs_appimage_conventions() {
        assert_eq!(
            detect_linux_package_mode_with(true, Some(std::path::Path::new("/usr/bin/kivituner"))),
            LinuxPackageMode::AppImage
        );
        assert_eq!(
            detect_linux_package_mode_with(false, Some(std::path::Path::new("/usr/bin/kivituner"))),
            LinuxPackageMode::SystemDeb
        );
        assert_eq!(
            detect_linux_package_mode_with(false, Some(std::path::Path::new("/home/user/kiviTuner"))),
            LinuxPackageMode::Portable
        );

        let assets = vec![
            mk_asset("kiviTuner_0.2.0_amd64.deb"),
            mk_asset("kiviTuner_0.2.0_amd64.AppImage"),
        ];
        assert_eq!(
            select_platform_asset_for_mode(&assets, "linux", "x86_64", LinuxPackageMode::SystemDeb)
                .map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_amd64.deb")
        );
        assert_eq!(
            select_platform_asset_for_mode(&assets, "linux", "x86_64", LinuxPackageMode::AppImage)
                .map(|a| a.name.as_str()),
            Some("kiviTuner_0.2.0_amd64.AppImage")
        );
    }

    #[test]
    fn part_file_cleanup_removes_aborted_download_and_preserves_atomic_swap() {
        let dir = std::env::temp_dir().join(format!("kivi_updater_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let part = dir.join("update.part");
        std::fs::write(&part, b"corrupt-partial").unwrap();
        {
            let _guard = PartFileCleanup::new(&part);
        }
        assert!(!part.exists(), "dropped guard must delete aborted .part file");

        let target = dir.join("kiviTuner.AppImage");
        let new_pkg = dir.join("kiviTuner_0.2.0.AppImage");
        std::fs::write(&target, b"old-binary-v0.1.3").unwrap();
        std::fs::write(&new_pkg, b"new-binary-v0.2.0").unwrap();
        replace_appimage_atomic(&new_pkg, &target).expect("atomic swap");
        assert_eq!(std::fs::read(&target).unwrap(), b"new-binary-v0.2.0");
        assert!(!target.with_extension("AppImage.bak").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
