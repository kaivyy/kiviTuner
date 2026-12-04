use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const APP_ID: &str = "com.kivituner.app";
pub const APP_NAME: &str = "kiviTuner";
pub const FALLBACK_VERSION: &str = env!("CARGO_PKG_VERSION");
const DISK_HEADROOM_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    CurrentUser,
    AllUsers,
}

impl InstallMode {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::CurrentUser => "Current User Install",
            Self::AllUsers => "System Install (All Users)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExistingEnvironment {
    pub existing_binary: Option<PathBuf>,
    pub user_data_dir: PathBuf,
    pub local_data_dir: PathBuf,
    pub custom_rulepack_exists: bool,
    pub payload_version: String,
    pub payload_arch: String,
    pub payload_present: bool,
    pub required_bytes: u64,
    pub default_user_dir: PathBuf,
    pub default_system_dir: PathBuf,
    pub is_elevated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallPlan {
    pub mode: InstallMode,
    pub install_dir: PathBuf,
    pub create_desktop_shortcut: bool,
    pub register_file_associations: bool,
    pub verify_integrity: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationSummary {
    pub valid: bool,
    pub dir_valid: bool,
    pub dir_message: String,
    pub payload_valid: bool,
    pub payload_message: String,
    pub free_bytes: Option<u64>,
    pub required_bytes: u64,
    pub requires_elevation: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn detect_environment_with(
    existing_binary: Option<PathBuf>,
    user_data_dir: PathBuf,
    local_data_dir: PathBuf,
    custom_rulepack_exists: bool,
    payload_version: &str,
    payload_arch: &str,
    payload_present: bool,
    required_bytes: u64,
) -> ExistingEnvironment {
    ExistingEnvironment {
        existing_binary,
        user_data_dir,
        local_data_dir,
        custom_rulepack_exists,
        payload_version: payload_version.to_string(),
        payload_arch: payload_arch.to_string(),
        payload_present,
        required_bytes,
        default_user_dir: PathBuf::from(r"C:\Users\User\AppData\Local\kiviTuner"),
        default_system_dir: PathBuf::from(r"C:\Program Files\kiviTuner"),
        is_elevated: false,
    }
}

pub fn resolve_initial_install_target(
    env: &ExistingEnvironment,
    explicit_mode: Option<InstallMode>,
    explicit_dir: Option<&Path>,
    update_mode: bool,
    uninstall_mode: bool,
) -> (InstallMode, PathBuf) {
    let existing_dir = env
        .existing_binary
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf);

    let inferred_existing_mode = existing_dir.as_ref().map(|d| {
        if targets_privileged_location(&d.to_string_lossy()) {
            InstallMode::AllUsers
        } else {
            InstallMode::CurrentUser
        }
    });

    let mode = explicit_mode
        .or(if update_mode || uninstall_mode {
            inferred_existing_mode
        } else {
            None
        })
        .unwrap_or(InstallMode::CurrentUser);

    let install_dir = explicit_dir
        .map(Path::to_path_buf)
        .or(if update_mode || uninstall_mode {
            existing_dir
        } else {
            None
        })
        .unwrap_or_else(|| match mode {
            InstallMode::AllUsers => env.default_system_dir.clone(),
            InstallMode::CurrentUser => env.default_user_dir.clone(),
        });

    (mode, install_dir)
}

pub fn validate_install_plan(
    plan: &InstallPlan,
    env: &ExistingEnvironment,
    free_bytes: Option<u64>,
    allow_missing_payload: bool,
) -> ValidationSummary {
    let payload_valid = env.payload_present || allow_missing_payload;
    let payload_message = if env.payload_present {
        format!(
            "Ready: kiviTuner v{} ({}) · {} uncompressed",
            env.payload_version,
            env.payload_arch,
            format_bytes(env.required_bytes)
        )
    } else if allow_missing_payload {
        "Dry-run preview mode (no embedded payload required).".to_string()
    } else {
        "Embedded application payload missing from this installer build.".to_string()
    };

    let raw_dir = plan.install_dir.to_string_lossy();
    let trimmed = raw_dir.trim();
    let needed = env.required_bytes.saturating_add(DISK_HEADROOM_BYTES);

    let (dir_valid, dir_message) = if trimmed.is_empty() {
        (false, "Choose a destination directory.".to_string())
    } else if is_forbidden_install_dir(trimmed) {
        (
            false,
            "Choose a dedicated subfolder (drive roots and Windows system folders are blocked)."
                .to_string(),
        )
    } else if !is_absolute_install_path(trimmed) {
        (
            false,
            "Install directory must be an absolute path.".to_string(),
        )
    } else if let Some(free) = free_bytes {
        if env.payload_present && free < needed {
            (
                false,
                format!(
                    "Insufficient disk space ({} free, at least {} needed).",
                    format_bytes(free),
                    format_bytes(needed)
                ),
            )
        } else {
            (
                true,
                format!("Valid destination ({} free).", format_bytes(free)),
            )
        }
    } else {
        (true, "Destination path ready.".to_string())
    };

    let targets_system_area = targets_privileged_location(trimmed);
    let requires_elevation =
        !env.is_elevated && (plan.mode == InstallMode::AllUsers || targets_system_area);

    ValidationSummary {
        valid: payload_valid && dir_valid,
        dir_valid,
        dir_message,
        payload_valid,
        payload_message,
        free_bytes,
        required_bytes: env.required_bytes,
        requires_elevation,
    }
}

pub fn format_bytes(num_bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if num_bytes < 1024 {
        return format!("{num_bytes} B");
    }
    let mut val = num_bytes as f64;
    for unit in &UNITS[1..] {
        val /= 1024.0;
        if val < 1024.0 || *unit == "TB" {
            return if *unit == "KB" {
                format!("{val:.0} {unit}")
            } else {
                format!("{val:.1} {unit}")
            };
        }
    }
    format!("{num_bytes} B")
}

pub fn is_absolute_install_path(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return bytes[2] == b'\\' || bytes[2] == b'/';
    }
    raw.starts_with('/') || raw.starts_with(r"\\")
}

fn strip_drive_prefix(norm_lower: &str) -> &str {
    let bytes = norm_lower.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        &norm_lower[2..]
    } else {
        norm_lower
    }
}

pub fn is_forbidden_install_dir(raw: &str) -> bool {
    let norm = raw.trim().replace('/', "\\");
    let no_trail = norm.trim_end_matches('\\');
    if no_trail.is_empty() {
        return true;
    }
    // Reject bare drive roots like "C:" or "D:\"
    if no_trail.len() == 2 && no_trail.as_bytes()[0].is_ascii_alphabetic() && no_trail.as_bytes()[1] == b':' {
        return true;
    }
    let lower = no_trail.to_ascii_lowercase();
    let without_drive = strip_drive_prefix(&lower);
    matches!(
        without_drive,
        r"\windows"
            | r"\windows\system32"
            | r"\windows\syswow64"
            | r"\program files"
            | r"\program files (x86)"
            | r"\users"
            | "/usr"
            | "/bin"
            | "/etc"
    )
}

pub fn targets_privileged_location(raw: &str) -> bool {
    let lower = raw.trim().replace('/', "\\").to_ascii_lowercase();
    let without_drive = strip_drive_prefix(&lower);
    lower.contains(r"\program files")
        || without_drive.starts_with(r"\programdata")
        || without_drive.starts_with(r"\windows")
}

pub fn nearest_existing_dir(path: &Path) -> Option<PathBuf> {
    let mut cur = Some(path);
    while let Some(dir) = cur {
        if dir.exists() && dir.is_dir() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}
