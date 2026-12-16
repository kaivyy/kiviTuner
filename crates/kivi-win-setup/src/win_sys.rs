use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOS_FORCEFILESYSTEM,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, IShellLinkW,
    IsUserAnAdmin, SHChangeNotify, SHCreateItemFromParsingName, SHGetKnownFolderPath,
    SHELLEXECUTEINFOW, SEE_MASK_NOCLOSEPROCESS, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SIGDN_FILESYSPATH,
    ShellExecuteExW, ShellLink, KNOWN_FOLDER_FLAG,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO, SW_HIDE,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

use crate::payload::{
    embedded_payload_bytes, extract_payload_bytes, read_payload_manifest, verify_payload_integrity,
};
use crate::plan::{
    format_bytes, nearest_existing_dir, validate_install_plan, ExistingEnvironment, InstallMode,
    InstallPlan, ValidationSummary, APP_ID, APP_NAME, FALLBACK_VERSION,
};

const UNINSTALL_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\kiviTuner";
const FILE_EXTS: &[(&str, &str, &str)] = &[
    (".kiviproj", "kiviTuner.Project", "kiviTuner Calibration Project"),
    (".kividef", "kiviTuner.Definition", "kiviTuner Native Definition"),
    (".xdf", "kiviTuner.Definition", "TunerPro XDF Calibration Definition"),
    (".ols", "kiviTuner.Project", "kiviTuner Calibration Project"),
    (".a2l", "kiviTuner.Definition", "ASAP2 A2L Calibration Description"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub pct: u8,
    pub stage: Option<String>,
    pub op: Option<String>,
    pub elapsed_sec: f64,
    pub log: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinishResult {
    pub ok: bool,
    pub version: String,
    pub mode_label: String,
    pub location: String,
    pub integrity: String,
    pub integration: String,
    pub userdata: String,
    pub elapsed_sec: f64,
    pub installed_exe: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerPlanPayload {
    pub mode: InstallMode,
    pub install_dir: PathBuf,
    pub create_desktop_shortcut: bool,
    pub register_file_associations: bool,
    pub verify_integrity: bool,
    pub uninstall: bool,
    #[serde(default)]
    pub wait_pid: Option<u32>,
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_WIN_SETUP_PAYLOAD_BYTES: u64 = 512 * 1024 * 1024;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

fn system32_exe(exe_name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join(exe_name)
}

fn system32_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32")
}

/// Escapes one Windows CLI argument per `CommandLineToArgvW` quoting rules.
fn quote_windows_cli_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            backslashes = 0;
            out.push('"');
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

fn has_reparse_point_in_ancestors(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    let mut cur = path.parent();
    while let Some(p) = cur {
        if p.as_os_str().is_empty() {
            break;
        }
        if let Ok(meta) = fs::symlink_metadata(p) {
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                return true;
            }
        }
        cur = p.parent();
    }
    false
}

fn is_safe_regular_file(path: &Path, allow_missing: bool) -> bool {
    use std::os::windows::fs::MetadataExt;
    if has_reparse_point_in_ancestors(path) {
        return false;
    }
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            !meta.file_type().is_symlink()
                && meta.is_file()
                && (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) == 0
        }
        Err(e) if allow_missing && e.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

fn wait_for_and_close_running_app<F>(
    wait_pid: Option<u32>,
    target_install_dir: &Path,
    started: Instant,
    on_event: &mut F,
) where
    F: FnMut(ProgressEvent),
{
    let has_existing_target = target_install_dir.join("kiviTuner.exe").is_file()
        || target_install_dir.join("kivituner.exe").is_file();
    if wait_pid.is_none() && !has_existing_target {
        return;
    }

    on_event(ProgressEvent {
        pct: 23,
        stage: Some("Waiting for Previous Instance".into()),
        op: Some("Ensuring previous kiviTuner instance has flushed session and closed...".into()),
        elapsed_sec: started.elapsed().as_secs_f64(),
        log: Some("Checking for running kiviTuner processes before replacing files...".into()),
    });

    if let Some(pid) = wait_pid.filter(|&p| p != 0 && p != std::process::id()) {
        if let Ok(handle) = unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                pid,
            )
        } {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let is_kivi = unsafe {
                QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
            }
            .is_ok()
                && String::from_utf16_lossy(&buf[..len as usize])
                    .to_ascii_lowercase()
                    .ends_with(r"\kivituner.exe");

            if is_kivi {
                let mut exited = false;
                for _ in 0..40 {
                    let wait = unsafe { WaitForSingleObject(handle, 200) };
                    if wait != WAIT_TIMEOUT {
                        exited = true;
                        break;
                    }
                }
                if !exited {
                    on_event(ProgressEvent {
                        pct: 24,
                        stage: Some("Closing Previous Instance".into()),
                        op: Some("Stopping running kiviTuner process so files can be updated...".into()),
                        elapsed_sec: started.elapsed().as_secs_f64(),
                        log: Some(format!(
                            "Process PID {pid} stayed active after 8s; requesting termination."
                        )),
                    });
                    let _ = unsafe { TerminateProcess(handle, 0) };
                    let _ = unsafe { WaitForSingleObject(handle, 2000) };
                }
            }
            let _ = unsafe { CloseHandle(handle) };
        }
    }

    let _ = Command::new(system32_exe("taskkill.exe"))
        .args(["/IM", "kiviTuner.exe", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::thread::sleep(Duration::from_millis(350));
}

pub fn load_archive_bytes(override_path: Option<&Path>) -> Result<Vec<u8>, String> {
    use std::io::Read;
    if let Some(p) = override_path {
        if !is_safe_regular_file(p, false) {
            return Err(format!("Unsafe or missing payload file {}", p.display()));
        }
        let file = File::open(p).map_err(|e| format!("Failed opening payload {}: {e}", p.display()))?;
        let meta = file.metadata().map_err(|e| format!("Failed inspecting payload {}: {e}", p.display()))?;
        if meta.len() > MAX_WIN_SETUP_PAYLOAD_BYTES {
            return Err("Payload archive exceeds 512 MiB safety limit".to_string());
        }
        let mut buf = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
        file.take(MAX_WIN_SETUP_PAYLOAD_BYTES.saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed reading payload {}: {e}", p.display()))?;
        if (buf.len() as u64) > MAX_WIN_SETUP_PAYLOAD_BYTES {
            return Err("Payload archive exceeds 512 MiB safety limit".to_string());
        }
        return Ok(buf);
    }
    if let Some(bytes) = embedded_payload_bytes() {
        return Ok(bytes.to_vec());
    }
    Err("No embedded kiviTuner installer payload was compiled into this binary.".to_string())
}

pub fn detect_windows_env(override_payload: Option<&Path>) -> ExistingEnvironment {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Roaming"));
    let localappdata = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
    let prog_files = if cfg!(target_arch = "x86") {
        std::env::var_os("ProgramFiles(x86)").or_else(|| std::env::var_os("ProgramFiles"))
    } else {
        std::env::var_os("ProgramFiles")
    }
    .map(PathBuf::from)
    .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));

    let default_user_dir = localappdata.join(APP_NAME);
    let default_system_dir = prog_files.join(APP_NAME);
    let user_data_dir = appdata.join(APP_ID);
    let local_data_dir = localappdata.join(APP_ID);
    let custom_rulepack_exists = user_data_dir.join("rulepack_custom_v3.json").is_file();

    let reg_install_loc = read_installed_location_from_registry();
    let mut candidates = Vec::new();
    if let Some(loc) = reg_install_loc {
        candidates.push(loc.join("kiviTuner.exe"));
        candidates.push(loc.join("kivituner.exe"));
    }
    candidates.extend([
        default_user_dir.join("kiviTuner.exe"),
        localappdata.join("Programs").join(APP_NAME).join("kiviTuner.exe"),
        default_system_dir.join("kiviTuner.exe"),
    ]);
    let existing_binary = candidates.into_iter().find(|p| p.is_file());

    let (payload_version, payload_arch, payload_present, required_bytes) =
        match load_archive_bytes(override_payload)
            .and_then(|b| read_payload_manifest(&b).map_err(|e| e.to_string()))
        {
            Ok(m) => (m.version, m.arch, true, m.total_uncompressed_bytes),
            Err(_) => (
                FALLBACK_VERSION.to_string(),
                if cfg!(target_arch = "x86") { "x86" } else { "x64" }.to_string(),
                false,
                0,
            ),
        };

    let is_elevated = unsafe { IsUserAnAdmin().as_bool() };

    ExistingEnvironment {
        existing_binary,
        user_data_dir,
        local_data_dir,
        custom_rulepack_exists,
        payload_version,
        payload_arch,
        payload_present,
        required_bytes,
        default_user_dir,
        default_system_dir,
        is_elevated,
    }
}

fn read_installed_location_from_registry() -> Option<PathBuf> {
    for root in [CURRENT_USER, LOCAL_MACHINE] {
        if let Ok(key) = root.open(UNINSTALL_REG_SUBKEY) {
            if let Ok(loc) = key.get_string("InstallLocation") {
                if !loc.trim().is_empty() {
                    return Some(PathBuf::from(loc.trim()));
                }
            }
        }
    }
    None
}

pub fn query_disk_free_bytes(target_path: &Path) -> Option<u64> {
    let anchor = nearest_existing_dir(target_path)?;
    let wide = HSTRING::from(anchor.as_os_str());
    let mut free_avail = 0u64;
    let res = unsafe { GetDiskFreeSpaceExW(&wide, Some(&mut free_avail), None, None) };
    if res.is_ok() { Some(free_avail) } else { None }
}

pub fn validate_with_disk(
    plan: &InstallPlan,
    env: &ExistingEnvironment,
    dry_run: bool,
) -> (ValidationSummary, Option<String>) {
    let free = query_disk_free_bytes(&plan.install_dir);
    let summary = validate_install_plan(plan, env, free, dry_run);
    (summary, free.map(format_bytes))
}

pub fn pick_folder_dialog(owner_hwnd: isize, initial_dir: &Path) -> Option<PathBuf> {
    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = co_hr.is_ok();
        let res = (|| -> windows_core::Result<Option<PathBuf>> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let opts = dialog.GetOptions()?;
            dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
            dialog.SetTitle(&HSTRING::from("Select kiviTuner Install Directory"))?;
            if let Some(existing) = nearest_existing_dir(initial_dir) {
                if let Ok(folder_item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                    &HSTRING::from(existing.as_os_str()),
                    None,
                ) {
                    let _ = dialog.SetFolder(&folder_item);
                }
            }
            let hwnd = if owner_hwnd != 0 {
                Some(HWND(owner_hwnd as *mut core::ffi::c_void))
            } else {
                None
            };
            if dialog.Show(hwnd).is_err() {
                return Ok(None);
            }
            let item = dialog.GetResult()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path_str = pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pwstr.as_ptr() as *const core::ffi::c_void));
            if path_str.is_empty() {
                Ok(None)
            } else {
                Ok(Some(PathBuf::from(path_str)))
            }
        })();
        if did_init {
            CoUninitialize();
        }
        res.ok().flatten()
    }
}

pub fn execute_install<F>(
    plan: &InstallPlan,
    env: &ExistingEnvironment,
    override_payload: Option<&Path>,
    wait_pid: Option<u32>,
    dry_run: bool,
    mut on_event: F,
) -> FinishResult
where
    F: FnMut(ProgressEvent),
{
    let started = Instant::now();
    let elapsed = || started.elapsed().as_secs_f64();

    if !env.is_elevated && (plan.mode == InstallMode::AllUsers || crate::plan::targets_privileged_location(&plan.install_dir.to_string_lossy())) {
        if !dry_run {
            return run_elevated_action(
                &WorkerPlanPayload {
                    mode: plan.mode,
                    install_dir: plan.install_dir.clone(),
                    create_desktop_shortcut: plan.create_desktop_shortcut,
                    register_file_associations: plan.register_file_associations,
                    verify_integrity: plan.verify_integrity,
                    uninstall: false,
                    wait_pid,
                },
                override_payload,
                started,
                &mut on_event,
            );
        }
    }

    on_event(ProgressEvent {
        pct: 5,
        stage: Some("Pre-flight Validation".into()),
        op: Some("Validating destination directory and available disk space...".into()),
        elapsed_sec: elapsed(),
        log: Some(format!(
            "Mode={:?} | Dest={} | AppData preserved={}",
            plan.mode,
            plan.install_dir.display(),
            env.user_data_dir.display()
        )),
    });

    let (summary, _) = validate_with_disk(plan, env, dry_run);
    if !summary.valid {
        let msg = if !summary.payload_valid {
            summary.payload_message
        } else {
            summary.dir_message
        };
        return abort_result(env, plan, elapsed(), msg);
    }

    if dry_run {
        on_event(ProgressEvent {
            pct: 100,
            stage: Some("Dry-Run Complete".into()),
            op: Some("Simulated installation validation succeeded cleanly.".into()),
            elapsed_sec: elapsed(),
            log: Some("Dry-run mode: zero disk writes or registry changes performed.".into()),
        });
        return FinishResult {
            ok: true,
            version: env.payload_version.clone(),
            mode_label: plan.mode.display_name().to_string(),
            location: plan.install_dir.display().to_string(),
            integrity: if plan.verify_integrity { "SHA-256 verified (dry-run)".into() } else { "Skipped".into() },
            integration: "Dry-run preview".into(),
            userdata: format!("Preserved at {}", env.user_data_dir.display()),
            elapsed_sec: elapsed(),
            installed_exe: None,
            message: format!("Dry-run complete for {}.", plan.install_dir.display()),
        };
    }

    let archive = match load_archive_bytes(override_payload) {
        Ok(bytes) => bytes,
        Err(e) => return abort_result(env, plan, elapsed(), e),
    };

    if plan.verify_integrity {
        on_event(ProgressEvent {
            pct: 15,
            stage: Some("Verifying Package Integrity".into()),
            op: Some("Checking SHA-256 digests of embedded application files...".into()),
            elapsed_sec: elapsed(),
            log: Some("Running full SHA-256 verification on embedded KIVIPKG1 archive...".into()),
        });
        if let Err(e) = verify_payload_integrity(&archive) {
            return abort_result(env, plan, elapsed(), format!("Integrity verification failed: {e}"));
        }
        on_event(ProgressEvent {
            pct: 22,
            stage: Some("Integrity Verified".into()),
            op: Some("Embedded payload SHA-256 verification succeeded.".into()),
            elapsed_sec: elapsed(),
            log: Some("SHA-256 verification passed cleanly.".into()),
        });
    }

    wait_for_and_close_running_app(wait_pid, &plan.install_dir, started, &mut on_event);

    on_event(ProgressEvent {
        pct: 25,
        stage: Some("Extracting Application Files".into()),
        op: Some(format!("Staging binaries into {}...", plan.install_dir.display())),
        elapsed_sec: elapsed(),
        log: Some(format!("Extracting kiviTuner v{} ({})...", env.payload_version, env.payload_arch)),
    });

    let mut last_reported_pct = 25u8;
    let outcome = match extract_payload_bytes(
        &archive,
        &plan.install_dir,
        plan.verify_integrity,
        |done, total, rel| {
            let frac = if total > 0 {
                (done as f64 / total as f64).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let pct = 25u8.saturating_add((frac * 55.0) as u8).min(80);
            if pct > last_reported_pct || !rel.is_empty() && pct >= last_reported_pct.saturating_add(4) {
                last_reported_pct = pct;
                on_event(ProgressEvent {
                    pct,
                    stage: Some("Extracting Application Files".into()),
                    op: Some(if rel.is_empty() {
                        "Finalizing extracted files...".into()
                    } else {
                        format!("Extracting {rel} ({} / {})", format_bytes(done), format_bytes(total))
                    }),
                    elapsed_sec: started.elapsed().as_secs_f64(),
                    log: None,
                });
            }
        },
    ) {
        Ok(ok) => ok,
        Err(e) => {
            return abort_result(
                env,
                plan,
                elapsed(),
                format!("Failed extracting files (close any running kiviTuner.exe and retry): {e}"),
            );
        }
    };

    let installed_exe = plan.install_dir.join("kiviTuner.exe");
    let uninstall_exe = plan.install_dir.join("uninstall.exe");

    on_event(ProgressEvent {
        pct: 84,
        stage: Some("Creating Uninstaller & Shortcuts".into()),
        op: Some("Installing workstation uninstaller and shortcuts...".into()),
        elapsed_sec: elapsed(),
        log: Some(format!(
            "Extracted {} file(s) ({}).",
            outcome.files_written,
            format_bytes(outcome.bytes_written)
        )),
    });

    if let Ok(cur_exe) = std::env::current_exe() {
        if cur_exe != uninstall_exe {
            let _ = fs::copy(&cur_exe, &uninstall_exe);
        }
    }

    let mut integrations = vec!["Start Menu".to_string()];
    if let Err(e) = create_start_menu_shortcut(plan.mode, &installed_exe, &uninstall_exe) {
        on_event(ProgressEvent {
            pct: 88,
            stage: Some("Creating Shortcuts".into()),
            op: Some("Start Menu warning (continuing)...".into()),
            elapsed_sec: elapsed(),
            log: Some(format!("Warning creating Start Menu shortcut: {e}")),
        });
    }

    if plan.create_desktop_shortcut {
        if let Err(e) = create_desktop_shortcut(&installed_exe) {
            on_event(ProgressEvent {
                pct: 90,
                stage: Some("Creating Desktop Shortcut".into()),
                op: Some("Desktop shortcut warning (continuing)...".into()),
                elapsed_sec: elapsed(),
                log: Some(format!("Warning creating Desktop shortcut: {e}")),
            });
        } else {
            integrations.push("Desktop shortcut".into());
        }
    }

    if plan.register_file_associations {
        on_event(ProgressEvent {
            pct: 92,
            stage: Some("Registering File Associations".into()),
            op: Some("Registering .kiviproj, .kividef, .xdf, .ols and .a2l...".into()),
            elapsed_sec: elapsed(),
            log: Some("Writing Windows file associations and notifying Explorer...".into()),
        });
        if let Err(e) = register_file_associations(plan.mode, &installed_exe) {
            on_event(ProgressEvent {
                pct: 94,
                stage: Some("Registering File Associations".into()),
                op: Some("File association warning (continuing)...".into()),
                elapsed_sec: elapsed(),
                log: Some(format!("Warning registering file associations: {e}")),
            });
        } else {
            integrations.push("File associations".into());
        }
    }

    on_event(ProgressEvent {
        pct: 96,
        stage: Some("Registering Installed Apps Entry".into()),
        op: Some("Registering Windows Uninstall metadata...".into()),
        elapsed_sec: elapsed(),
        log: Some("Writing Windows Uninstall registry metadata...".into()),
    });
    if let Err(e) = write_uninstall_entry(
        plan.mode,
        &outcome.version,
        &plan.install_dir,
        &installed_exe,
        &uninstall_exe,
        outcome.bytes_written,
    ) {
        on_event(ProgressEvent {
            pct: 98,
            stage: Some("Finalizing".into()),
            op: Some("Uninstall entry warning (continuing)...".into()),
            elapsed_sec: elapsed(),
            log: Some(format!("Warning writing Uninstall key: {e}")),
        });
    }

    on_event(ProgressEvent {
        pct: 100,
        stage: Some("Installation Complete".into()),
        op: Some(format!("Installed cleanly to {}", plan.install_dir.display())),
        elapsed_sec: elapsed(),
        log: Some("Installation completed cleanly (AppData and Blind V3 rulepacks preserved).".into()),
    });

    FinishResult {
        ok: true,
        version: outcome.version,
        mode_label: plan.mode.display_name().to_string(),
        location: plan.install_dir.display().to_string(),
        integrity: if plan.verify_integrity {
            "SHA-256 verified against embedded manifest".into()
        } else {
            "Verification skipped".into()
        },
        integration: integrations.join(" · "),
        userdata: format!("Preserved at {}", env.user_data_dir.display()),
        elapsed_sec: elapsed(),
        installed_exe: Some(installed_exe.display().to_string()),
        message: format!(
            "Installed to {} cleanly (user calibration data & Blind V3 rulepacks preserved).",
            plan.install_dir.display()
        ),
    }
}

pub fn execute_uninstall<F>(
    install_dir: &Path,
    env: &ExistingEnvironment,
    wait_pid: Option<u32>,
    dry_run: bool,
    mut on_event: F,
) -> FinishResult
where
    F: FnMut(ProgressEvent),
{
    let started = Instant::now();
    let elapsed = || started.elapsed().as_secs_f64();

    if !env.is_elevated && crate::plan::targets_privileged_location(&install_dir.to_string_lossy()) && !dry_run {
        return run_elevated_action(
            &WorkerPlanPayload {
                mode: InstallMode::AllUsers,
                install_dir: install_dir.to_path_buf(),
                create_desktop_shortcut: false,
                register_file_associations: false,
                verify_integrity: false,
                uninstall: true,
                wait_pid,
            },
            None,
            started,
            &mut on_event,
        );
    }

    if crate::plan::is_forbidden_install_dir(&install_dir.to_string_lossy()) {
        return FinishResult {
            ok: false,
            version: env.payload_version.clone(),
            mode_label: "Uninstall".into(),
            location: install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: format!("Preserved at {}", env.user_data_dir.display()),
            elapsed_sec: elapsed(),
            installed_exe: None,
            message: "Refusing to uninstall from protected system directory.".into(),
        };
    }

    on_event(ProgressEvent {
        pct: 20,
        stage: Some("Removing Shortcuts & Associations".into()),
        op: Some("Cleaning kiviTuner shortcuts and HKCU/HKLM file associations...".into()),
        elapsed_sec: elapsed(),
        log: Some("Removing program shortcuts and registry entries (AppData untouched)...".into()),
    });

    if !dry_run {
        remove_shortcuts();
        remove_registry_entries();
    }

    on_event(ProgressEvent {
        pct: 65,
        stage: Some("Removing Application Files".into()),
        op: Some(format!("Removing binaries from {}...", install_dir.display())),
        elapsed_sec: elapsed(),
        log: Some(format!("Removing binaries in {}", install_dir.display())),
    });

    if !dry_run {
        wait_for_and_close_running_app(wait_pid, install_dir, started, &mut on_event);
        for rel in ["kiviTuner.exe", "kivituner.exe", "LICENSE", "binaries/kivi-j2534-bridge-x86.exe"] {
            let target = install_dir.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
        let bin_dir = install_dir.join("binaries");
        if bin_dir.is_dir() {
            let _ = fs::remove_dir(&bin_dir);
        }
        schedule_self_cleanup_if_inside(install_dir);
    }

    on_event(ProgressEvent {
        pct: 100,
        stage: Some("Uninstall Complete".into()),
        op: Some("kiviTuner removed cleanly (AppData preserved).".into()),
        elapsed_sec: elapsed(),
        log: Some("Uninstall complete.".into()),
    });

    FinishResult {
        ok: true,
        version: env.payload_version.clone(),
        mode_label: "Clean Uninstall".into(),
        location: install_dir.display().to_string(),
        integrity: "-".into(),
        integration: "Shortcuts & file associations removed".into(),
        userdata: format!("Preserved at {}", env.user_data_dir.display()),
        elapsed_sec: elapsed(),
        installed_exe: None,
        message: "Uninstalled cleanly; existing user calibration data and Blind V3 rulepacks remain safe.".into(),
    }
}

fn abort_result(env: &ExistingEnvironment, plan: &InstallPlan, elapsed_sec: f64, msg: String) -> FinishResult {
    FinishResult {
        ok: false,
        version: env.payload_version.clone(),
        mode_label: plan.mode.display_name().to_string(),
        location: plan.install_dir.display().to_string(),
        integrity: "Aborted".into(),
        integration: "No changes applied".into(),
        userdata: format!("Preserved at {}", env.user_data_dir.display()),
        elapsed_sec,
        installed_exe: None,
        message: msg,
    }
}

fn run_elevated_action<F>(
    payload: &WorkerPlanPayload,
    override_payload: Option<&Path>,
    started: Instant,
    on_event: &mut F,
) -> FinishResult
where
    F: FnMut(ProgressEvent),
{
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tag = format!("kivi_worker_{}_{:x}", std::process::id(), nanos);
    let work_dir = std::env::temp_dir().join(&tag);
    if let Err(e) = fs::create_dir(&work_dir) {
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: "-".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: format!("Failed creating isolated elevation work dir: {e}"),
        };
    }
    let plan_path = work_dir.join("plan.json");
    let progress_path = work_dir.join("progress.jsonl");

    let Ok(plan_json) = serde_json::to_vec(payload) else {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: "-".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: "Failed serializing elevation plan.".into(),
        };
    };
    let write_res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&plan_path)
        .and_then(|mut f| f.write_all(&plan_json));
    if let Err(e) = write_res {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: "-".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: format!("Failed preparing elevation plan file: {e}"),
        };
    }
    if let Err(e) = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&progress_path)
    {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: "-".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: format!("Failed preparing elevation progress file: {e}"),
        };
    }

    on_event(ProgressEvent {
        pct: 8,
        stage: Some("Requesting Administrator Privileges".into()),
        op: Some("Approve the Windows UAC elevation prompt to continue system installation...".into()),
        elapsed_sec: started.elapsed().as_secs_f64(),
        log: Some("Launching elevated kiviTuner Setup worker...".into()),
    });

    let Ok(cur_exe) = std::env::current_exe() else {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "-".into(),
            integration: "-".into(),
            userdata: "-".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: "Unable to resolve current setup executable path.".into(),
        };
    };

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(cur_exe.as_os_str());
    let sys32 = HSTRING::from(system32_dir().as_os_str());
    let mut params_str = format!(
        "--worker-plan {} --progress-file {}",
        quote_windows_cli_arg(&plan_path.to_string_lossy()),
        quote_windows_cli_arg(&progress_path.to_string_lossy())
    );
    if cfg!(debug_assertions) {
        if let Some(payload_p) = override_payload {
            params_str.push_str(&format!(
                " --payload {}",
                quote_windows_cli_arg(&payload_p.to_string_lossy())
            ));
        }
    }
    let params = HSTRING::from(params_str);

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(sys32.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    let launch_res = unsafe { ShellExecuteExW(&mut sei) };
    if let Err(e) = launch_res {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "Aborted".into(),
            integration: "Cancelled".into(),
            userdata: "Preserved".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: format!("Administrator elevation was cancelled or failed: {e}"),
        };
    }

    let proc_handle: HANDLE = sei.hProcess;
    if proc_handle.is_invalid() {
        let _ = fs::remove_dir_all(&work_dir);
        return FinishResult {
            ok: false,
            version: FALLBACK_VERSION.into(),
            mode_label: payload.mode.display_name().into(),
            location: payload.install_dir.display().to_string(),
            integrity: "Aborted".into(),
            integration: "Failed".into(),
            userdata: "Preserved".into(),
            elapsed_sec: started.elapsed().as_secs_f64(),
            installed_exe: None,
            message: "Administrator elevation failed to return a valid worker process handle.".into(),
        };
    }

    let mut lines_read = 0usize;
    let mut finish_result: Option<FinishResult> = None;

    loop {
        drain_worker_progress(&progress_path, &mut lines_read, &mut finish_result, on_event);
        let wait = unsafe { WaitForSingleObject(proc_handle, 80) };
        if wait != WAIT_TIMEOUT {
            break;
        }
    }

    let mut exit_code = 1u32;
    unsafe {
        let _ = GetExitCodeProcess(proc_handle, &mut exit_code);
        let _ = CloseHandle(proc_handle);
    }

    drain_worker_progress(&progress_path, &mut lines_read, &mut finish_result, on_event);

    let _ = fs::remove_dir_all(&work_dir);

    finish_result.unwrap_or_else(|| FinishResult {
        ok: exit_code == 0,
        version: FALLBACK_VERSION.into(),
        mode_label: payload.mode.display_name().into(),
        location: payload.install_dir.display().to_string(),
        integrity: "-".into(),
        integration: "-".into(),
        userdata: "Preserved".into(),
        elapsed_sec: started.elapsed().as_secs_f64(),
        installed_exe: None,
        message: format!("Elevated worker exited with code {exit_code}."),
    })
}

fn drain_worker_progress<F>(
    progress_path: &Path,
    lines_read: &mut usize,
    finish_result: &mut Option<FinishResult>,
    on_event: &mut F,
) where
    F: FnMut(ProgressEvent),
{
    if let Ok(f) = File::open(progress_path) {
        let reader = BufReader::new(f);
        for (idx, line_res) in reader.lines().enumerate() {
            if idx < *lines_read {
                continue;
            }
            if let Ok(line) = line_res {
                *lines_read += 1;
                if let Some(rest) = line.strip_prefix("EVENT:") {
                    if let Ok(ev) = serde_json::from_str::<ProgressEvent>(rest) {
                        on_event(ev);
                    }
                } else if let Some(rest) = line.strip_prefix("FINISH:") {
                    if let Ok(fin) = serde_json::from_str::<FinishResult>(rest) {
                        *finish_result = Some(fin);
                    }
                }
            }
        }
    }
}

pub fn run_elevated_worker(plan_path: &Path, progress_path: Option<&Path>, override_payload: Option<&Path>) -> i32 {
    if !cfg!(debug_assertions) && override_payload.is_some() {
        return 1;
    }
    let effective_payload = if cfg!(debug_assertions) { override_payload } else { None };
    if !is_safe_regular_file(plan_path, false) {
        return 1;
    }
    let Ok(bytes) = fs::read(plan_path) else { return 1; };
    let Ok(worker_plan) = serde_json::from_slice::<WorkerPlanPayload>(&bytes) else { return 1; };
    let env = detect_windows_env(effective_payload);

    let emit_line = |prefix: &str, json: String| {
        if let Some(pp) = progress_path {
            if is_safe_regular_file(pp, false) {
                if let Ok(mut f) = OpenOptions::new().write(true).append(true).open(pp) {
                    let _ = writeln!(f, "{prefix}{json}");
                }
            }
        }
    };

    let finish = if worker_plan.uninstall {
        execute_uninstall(&worker_plan.install_dir, &env, worker_plan.wait_pid, false, |ev| {
            if let Ok(j) = serde_json::to_string(&ev) {
                emit_line("EVENT:", j);
            }
        })
    } else {
        let plan = InstallPlan {
            mode: worker_plan.mode,
            install_dir: worker_plan.install_dir,
            create_desktop_shortcut: worker_plan.create_desktop_shortcut,
            register_file_associations: worker_plan.register_file_associations,
            verify_integrity: true,
        };
        execute_install(&plan, &env, effective_payload, worker_plan.wait_pid, false, |ev| {
            if let Ok(j) = serde_json::to_string(&ev) {
                emit_line("EVENT:", j);
            }
        })
    };

    let ok = finish.ok;
    if let Ok(j) = serde_json::to_string(&finish) {
        emit_line("FINISH:", j);
    }
    if ok { 0 } else { 1 }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let pwstr = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let text = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.as_ptr() as *const core::ffi::c_void));
        text.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

fn create_lnk(link_path: &Path, target_exe: &Path, args: &str, desc: &str) -> Result<(), String> {
    if let Some(parent) = link_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = co_hr.is_ok();
        let res = (|| -> windows_core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target_exe.as_os_str()))?;
            if let Some(wd) = target_exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(wd.as_os_str()))?;
            }
            if !args.is_empty() {
                link.SetArguments(&HSTRING::from(args))?;
            }
            link.SetDescription(&HSTRING::from(desc))?;
            link.SetIconLocation(&HSTRING::from(target_exe.as_os_str()), 0)?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(&HSTRING::from(link_path.as_os_str()), true)?;
            Ok(())
        })();
        if did_init {
            CoUninitialize();
        }
        res.map_err(|e| e.to_string())
    }
}

fn create_desktop_shortcut(installed_exe: &Path) -> Result<(), String> {
    let desktop = known_folder(&FOLDERID_Desktop).ok_or("Desktop folder not found")?;
    create_lnk(
        &desktop.join("kiviTuner.lnk"),
        installed_exe,
        "",
        "kiviTuner ECU Calibration & Diagnostics Studio",
    )
}

fn create_start_menu_shortcut(
    mode: InstallMode,
    installed_exe: &Path,
    uninstall_exe: &Path,
) -> Result<(), String> {
    let programs = match mode {
        InstallMode::AllUsers => known_folder(&FOLDERID_CommonPrograms).or_else(|| known_folder(&FOLDERID_Programs)),
        InstallMode::CurrentUser => known_folder(&FOLDERID_Programs),
    }
    .ok_or("Start Menu Programs folder not found")?;
    let folder = programs.join(APP_NAME);
    create_lnk(
        &folder.join("kiviTuner.lnk"),
        installed_exe,
        "",
        "kiviTuner ECU Calibration & Diagnostics Studio",
    )?;
    if uninstall_exe.is_file() {
        let _ = create_lnk(
            &folder.join("Uninstall kiviTuner.lnk"),
            uninstall_exe,
            "--uninstall",
            "Uninstall kiviTuner",
        );
    }
    Ok(())
}

fn register_file_associations(mode: InstallMode, installed_exe: &Path) -> Result<(), String> {
    let root = if mode == InstallMode::AllUsers { LOCAL_MACHINE } else { CURRENT_USER };
    let exe_str = installed_exe.display().to_string();
    let icon_val = format!("\"{exe_str}\",0");
    let open_cmd = format!("\"{exe_str}\" \"%1\"");

    for (ext, prog_id, label) in FILE_EXTS {
        let prog_key = root.create(format!(r"Software\Classes\{prog_id}")).map_err(|e| e.to_string())?;
        prog_key.set_string("", label).map_err(|e| e.to_string())?;
        let ico_key = root.create(format!(r"Software\Classes\{prog_id}\DefaultIcon")).map_err(|e| e.to_string())?;
        ico_key.set_string("", &icon_val).map_err(|e| e.to_string())?;
        let cmd_key = root.create(format!(r"Software\Classes\{prog_id}\shell\open\command")).map_err(|e| e.to_string())?;
        cmd_key.set_string("", &open_cmd).map_err(|e| e.to_string())?;

        if *ext == ".kiviproj" {
            let ext_key = root.create(r"Software\Classes\.kiviproj").map_err(|e| e.to_string())?;
            ext_key.set_string("", prog_id).map_err(|e| e.to_string())?;
        } else {
            let open_with = root
                .create(format!(r"Software\Classes\{ext}\OpenWithProgids"))
                .map_err(|e| e.to_string())?;
            open_with.set_string(prog_id, "").map_err(|e| e.to_string())?;
        }
    }

    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

fn write_uninstall_entry(
    mode: InstallMode,
    version: &str,
    install_dir: &Path,
    installed_exe: &Path,
    uninstall_exe: &Path,
    bytes_written: u64,
) -> Result<(), String> {
    let root = if mode == InstallMode::AllUsers { LOCAL_MACHINE } else { CURRENT_USER };
    let key = root.create(UNINSTALL_REG_SUBKEY).map_err(|e| e.to_string())?;
    let exe_str = installed_exe.display().to_string();
    let uninst_cmd = format!("\"{}\" --uninstall", uninstall_exe.display());
    let quiet_cmd = format!("\"{}\" --uninstall --silent", uninstall_exe.display());

    key.set_string("DisplayName", APP_NAME).map_err(|e| e.to_string())?;
    key.set_string("DisplayVersion", version).map_err(|e| e.to_string())?;
    key.set_string("Publisher", "kiviTuner Community").map_err(|e| e.to_string())?;
    key.set_string("DisplayIcon", format!("{exe_str},0")).map_err(|e| e.to_string())?;
    key.set_string("InstallLocation", install_dir.display().to_string()).map_err(|e| e.to_string())?;
    key.set_string("UninstallString", &uninst_cmd).map_err(|e| e.to_string())?;
    key.set_string("QuietUninstallString", &quiet_cmd).map_err(|e| e.to_string())?;
    key.set_u32("NoModify", 1).map_err(|e| e.to_string())?;
    key.set_u32("NoRepair", 1).map_err(|e| e.to_string())?;
    key.set_u32("EstimatedSize", (bytes_written / 1024).max(1) as u32)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn remove_shortcuts() {
    if let Some(desktop) = known_folder(&FOLDERID_Desktop) {
        let _ = fs::remove_file(desktop.join("kiviTuner.lnk"));
    }
    for base in [known_folder(&FOLDERID_Programs), known_folder(&FOLDERID_CommonPrograms)].into_iter().flatten() {
        let dir = base.join(APP_NAME);
        if dir.is_dir() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn remove_registry_entries() {
    for root in [CURRENT_USER, LOCAL_MACHINE] {
        let _ = root.remove_tree(UNINSTALL_REG_SUBKEY);
        let _ = root.remove_tree(r"Software\Classes\kiviTuner.Project");
        let _ = root.remove_tree(r"Software\Classes\kiviTuner.Definition");
        if let Ok(k) = root.options().write().open(r"Software\Classes\.kiviproj") {
            let _ = k.remove_value("");
        }
        for ext in [".kividef", ".xdf", ".ols", ".a2l"] {
            if let Ok(k) = root
                .options()
                .write()
                .open(format!(r"Software\Classes\{ext}\OpenWithProgids"))
            {
                let _ = k.remove_value("kiviTuner.Definition");
                let _ = k.remove_value("kiviTuner.Project");
            }
        }
    }
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

fn schedule_self_cleanup_if_inside(install_dir: &Path) {
    if let Ok(cur_exe) = std::env::current_exe() {
        let same_dir = cur_exe
            .parent()
            .is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&install_dir.to_string_lossy()));
        if same_dir {
            let _ = Command::new(system32_exe("cmd.exe"))
                .env("KIVI_PING", system32_exe("ping.exe"))
                .env("KIVI_SELF", &cur_exe)
                .env("KIVI_DIR", install_dir)
                .args([
                    "/C",
                    r#""%KIVI_PING%" -n 2 127.0.0.1 >nul & del /f /q "%KIVI_SELF%" & rmdir "%KIVI_DIR%""#,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

pub fn launch_installed_app(exe_path: &Path) -> Result<(), String> {
    let dir = exe_path.parent().map(|p| p.to_path_buf());
    let mut cmd = Command::new(exe_path);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    cmd.spawn().map_err(|e| format!("Failed launching kiviTuner: {e}"))?;
    Ok(())
}

pub fn show_missing_webview_prompt() -> bool {
    unsafe {
        let title = HSTRING::from("kiviTuner Setup");
        let msg = HSTRING::from(
            "Microsoft Edge WebView2 Runtime is not installed on this Windows machine.\n\nInstall kiviTuner automatically with default settings right now?",
        );
        MessageBoxW(None, &msg, &title, MB_YESNO | MB_ICONINFORMATION) == IDYES
    }
}

pub fn show_error_box(message: &str) {
    unsafe {
        let title = HSTRING::from("kiviTuner Setup");
        let msg = HSTRING::from(message);
        let _ = MessageBoxW(None, &msg, &title, MB_OK | MB_ICONERROR);
    }
}
