use std::path::PathBuf;

use crate::plan::InstallMode;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub silent: bool,
    pub update_mode: bool,
    pub uninstall: bool,
    pub dry_run: bool,
    pub no_shortcut: bool,
    pub no_mime: bool,
    pub skip_sha256: bool,
    pub show_help: bool,
    pub mode: Option<InstallMode>,
    pub install_dir: Option<PathBuf>,
    pub payload_file: Option<PathBuf>,
    pub worker_plan: Option<PathBuf>,
    pub progress_file: Option<PathBuf>,
    pub preview_html: Option<PathBuf>,
    pub wait_pid: Option<u32>,
}

impl CliArgs {
    /// Parses both Windows (`/S`, `/D=...`) and POSIX (`--silent`, `--dir ...`) CLI flags.
    pub fn parse(argv: &[String]) -> Result<Self, String> {
        let mut out = Self::default();
        let mut idx = 1usize;

        while idx < argv.len() {
            let arg = &argv[idx];
            if let Some(dir_val) = arg.strip_prefix("/D=").or_else(|| arg.strip_prefix("/d=")) {
                if dir_val.trim().is_empty() {
                    return Err("/D= requires a non-empty directory path".to_string());
                }
                out.install_dir = Some(PathBuf::from(dir_val));
                idx += 1;
                continue;
            }
            if let Some(dir_val) = arg.strip_prefix("--dir=") {
                if dir_val.trim().is_empty() {
                    return Err("--dir= requires a non-empty directory path".to_string());
                }
                out.install_dir = Some(PathBuf::from(dir_val));
                idx += 1;
                continue;
            }
            if let Some(mode_val) = arg.strip_prefix("--mode=") {
                out.mode = Some(parse_mode(mode_val)?);
                idx += 1;
                continue;
            }
            if let Some(pid_val) = arg.strip_prefix("--wait-pid=") {
                out.wait_pid = Some(parse_wait_pid(pid_val)?);
                idx += 1;
                continue;
            }

            match arg.as_str() {
                "/S" | "/s" | "--silent" => out.silent = true,
                "/UPDATE" | "/update" | "--update" => out.update_mode = true,
                "/NS" | "/ns" | "--no-shortcut" => out.no_shortcut = true,
                "--no-mime" => out.no_mime = true,
                "--skip-sha256" => out.skip_sha256 = true,
                "--dry-run" => out.dry_run = true,
                "--uninstall" | "/uninstall" => out.uninstall = true,
                "--help" | "-h" | "/?" => out.show_help = true,
                "--mode" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--mode requires 'user' or 'system'")?;
                    out.mode = Some(parse_mode(v)?);
                }
                "--dir" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--dir requires a directory path")?;
                    if v.trim().is_empty() {
                        return Err("--dir requires a non-empty directory path".to_string());
                    }
                    out.install_dir = Some(PathBuf::from(v));
                }
                "--payload" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--payload requires a .kivipkg path")?;
                    out.payload_file = Some(PathBuf::from(v));
                }
                "--worker-plan" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--worker-plan requires a JSON file path")?;
                    out.worker_plan = Some(PathBuf::from(v));
                }
                "--progress-file" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--progress-file requires a JSONL file path")?;
                    out.progress_file = Some(PathBuf::from(v));
                }
                "--preview-html" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--preview-html requires an output HTML path")?;
                    out.preview_html = Some(PathBuf::from(v));
                }
                "--wait-pid" => {
                    idx += 1;
                    let v = argv.get(idx).ok_or("--wait-pid requires a numeric process ID")?;
                    out.wait_pid = Some(parse_wait_pid(v)?);
                }
                other => return Err(format!("Unknown installer argument: {other}")),
            }
            idx += 1;
        }

        Ok(out)
    }

    pub fn usage_text() -> &'static str {
        "kiviTuner Setup (Windows Workstation Installer)\n\n\
         Flags:\n  \
           /S, --silent            Run unattended install/uninstall\n  \
           /D=<path>, --dir <path> Target installation directory\n  \
           --mode user|system      Install for current user or all users\n  \
           --no-shortcut           Skip Desktop shortcut\n  \
           --no-mime               Skip .kiviproj/.xdf/.ols/.a2l associations\n  \
           --skip-sha256           Skip embedded payload SHA-256 verification\n  \
           --update                Upgrade preserving shortcuts/preferences\n  \
           --wait-pid <pid>        Wait for running kiviTuner PID to exit before install\n  \
           --uninstall             Uninstall kiviTuner while keeping user AppData\n  \
           --preview-html <file>   Render setup UI HTML snapshot and exit"
    }
}

fn parse_wait_pid(value: &str) -> Result<u32, String> {
    let trimmed = value.trim();
    let pid = trimmed
        .parse::<u32>()
        .map_err(|_| format!("Invalid --wait-pid '{trimmed}' (expected positive integer)"))?;
    if pid == 0 {
        return Err("Invalid --wait-pid '0' (expected positive integer)".to_string());
    }
    Ok(pid)
}

fn parse_mode(value: &str) -> Result<InstallMode, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "user" | "current_user" | "current-user" => Ok(InstallMode::CurrentUser),
        "system" | "all_users" | "all-users" => Ok(InstallMode::AllUsers),
        other => Err(format!("Invalid --mode '{other}' (expected 'user' or 'system')")),
    }
}
