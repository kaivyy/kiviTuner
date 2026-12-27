//! Versioned, zero-dependency persistence for recent files and workspace layout,
//! plus per-document view-state snapshots for lossless multi-ROM tab switching.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static WS_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

use crate::app::{DisplayMode, PilotTab, RightDock, WorkspaceMode};
use crate::theme::HeatmapPalette;

/// Current persistence schema version (unsupported versions reset cleanly to defaults).
pub const WORKSPACE_SCHEMA_VERSION: u32 = 1;
/// Maximum persisted recent file paths.
pub const PERSIST_MAX_RECENTS: usize = 10;
/// Maximum persisted window outer-position entries.
pub const PERSIST_MAX_WINDOW_POSITIONS: usize = 16;

/// Per-document view state retained across ROM tab switches (never duplicates ROM bytes).
#[derive(Clone, Debug)]
pub struct DocViewState {
    pub selected_map: usize,
    pub explorer_scroll_px: i32,
    pub matrix_focused_cell: (usize, usize),
    pub hex_address: usize,
    pub waveform_offset: usize,
    pub open_views: Vec<PilotTab>,
    pub active_tab: PilotTab,
    pub workspace_mode: WorkspaceMode,
    pub collapsed_categories: HashSet<String>,
}

impl Default for DocViewState {
    fn default() -> Self {
        Self {
            selected_map: 0,
            explorer_scroll_px: 0,
            matrix_focused_cell: (0, 0),
            hex_address: 0,
            waveform_offset: 0,
            open_views: vec![PilotTab::Waveform, PilotTab::Hex, PilotTab::Maps],
            active_tab: PilotTab::Maps,
            workspace_mode: WorkspaceMode::Table2D,
            collapsed_categories: HashSet::new(),
        }
    }
}

/// Application-owned workspace layout & recent-file persistence snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistedWorkspace {
    pub explorer_open: bool,
    pub explorer_width: u16,
    pub inspector_width: u16,
    pub right_dock: RightDock,
    pub split_3d_ratio: f32,
    pub split_wave_ratio: f32,
    pub dark_mode: bool,
    pub heatmap_palette: HeatmapPalette,
    pub display_mode: DisplayMode,
    pub confirm_checksum_repair: bool,
    pub recent_files: Vec<PathBuf>,
    pub window_positions: Vec<(u64, [i32; 2])>,
}

impl Default for PersistedWorkspace {
    fn default() -> Self {
        Self {
            explorer_open: true,
            explorer_width: 264,
            inspector_width: 296,
            right_dock: RightDock::None,
            split_3d_ratio: 0.52,
            split_wave_ratio: 0.54,
            dark_mode: true,
            heatmap_palette: HeatmapPalette::Classic,
            display_mode: DisplayMode::Eng,
            confirm_checksum_repair: true,
            recent_files: Vec::new(),
            window_positions: Vec::new(),
        }
    }
}

impl PersistedWorkspace {
    pub fn clamp(&mut self) {
        self.explorer_width = self.explorer_width.clamp(200, 420);
        self.inspector_width = self.inspector_width.clamp(240, 420);
        self.split_3d_ratio = if self.split_3d_ratio.is_finite() {
            self.split_3d_ratio.clamp(0.25, 0.75)
        } else {
            0.52
        };
        self.split_wave_ratio = if self.split_wave_ratio.is_finite() {
            self.split_wave_ratio.clamp(0.25, 0.75)
        } else {
            0.54
        };
        self.recent_files.truncate(PERSIST_MAX_RECENTS);
        self.window_positions
            .retain(|(_, [x, y])| (-32_768..=32_768).contains(x) && (-32_768..=32_768).contains(y));
        self.window_positions.truncate(PERSIST_MAX_WINDOW_POSITIONS);
    }

    pub fn serialize(&self) -> String {
        let mut s = format!(
            "schema_version={WORKSPACE_SCHEMA_VERSION}\nexplorer_open={}\nexplorer_width={}\ninspector_width={}\nright_dock={}\nsplit_3d_ratio={:.4}\nsplit_wave_ratio={:.4}\ndark_mode={}\nheatmap_palette={}\ndisplay_mode={}\nconfirm_checksum_repair={}\n",
            self.explorer_open,
            self.explorer_width.clamp(200, 420),
            self.inspector_width.clamp(240, 420),
            match self.right_dock {
                RightDock::None => "none",
                RightDock::Inspector => "inspector",
                RightDock::Scanner => "scanner",
            },
            self.split_3d_ratio.clamp(0.25, 0.75),
            self.split_wave_ratio.clamp(0.25, 0.75),
            self.dark_mode,
            self.heatmap_palette.label().to_ascii_lowercase(),
            match self.display_mode {
                DisplayMode::Eng => "eng",
                DisplayMode::RawDec => "dec",
                DisplayMode::RawHex => "hex",
                DisplayMode::Delta => "delta",
                DisplayMode::PctDelta => "pct_delta",
            },
            self.confirm_checksum_repair,
        );
        for p in self.recent_files.iter().take(PERSIST_MAX_RECENTS) {
            let line = p.display().to_string().replace(['\n', '\r'], "");
            if !line.is_empty() {
                s.push_str("recent=");
                s.push_str(&line);
                s.push('\n');
            }
        }
        for &(id, [x, y]) in self
            .window_positions
            .iter()
            .take(PERSIST_MAX_WINDOW_POSITIONS)
        {
            s.push_str(&format!("win_pos.{id}={x},{y}\n"));
        }
        s
    }

    /// Parses a persisted workspace file gracefully, resetting to defaults on mismatch or corruption.
    pub fn deserialize(text: &str) -> Self {
        let mut map = HashMap::<&str, &str>::new();
        let mut recents = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("recent=") {
                if !rest.is_empty() && recents.len() < PERSIST_MAX_RECENTS {
                    recents.push(PathBuf::from(rest));
                }
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim(), v.trim());
            }
        }
        let ver = map
            .get("schema_version")
            .and_then(|v| v.parse::<u32>().ok());
        if ver != Some(WORKSPACE_SCHEMA_VERSION) {
            return Self::default();
        }
        let mut out = Self::default();
        if let Some(v) = map.get("explorer_open").and_then(|s| s.parse().ok()) {
            out.explorer_open = v;
        }
        if let Some(v) = map.get("explorer_width").and_then(|s| s.parse().ok()) {
            out.explorer_width = v;
        }
        if let Some(v) = map.get("inspector_width").and_then(|s| s.parse().ok()) {
            out.inspector_width = v;
        }
        if let Some(v) = map.get("right_dock") {
            out.right_dock = match *v {
                "inspector" => RightDock::Inspector,
                "scanner" => RightDock::Scanner,
                _ => RightDock::None,
            };
        }
        if let Some(v) = map.get("split_3d_ratio").and_then(|s| s.parse().ok()) {
            out.split_3d_ratio = v;
        }
        if let Some(v) = map.get("split_wave_ratio").and_then(|s| s.parse().ok()) {
            out.split_wave_ratio = v;
        }
        if let Some(v) = map.get("dark_mode").and_then(|s| s.parse().ok()) {
            out.dark_mode = v;
        }
        if let Some(v) = map.get("heatmap_palette") {
            out.heatmap_palette = match *v {
                "thermal" => HeatmapPalette::Thermal,
                "spectrum" => HeatmapPalette::Spectrum,
                "mono" => HeatmapPalette::Monochrome,
                _ => HeatmapPalette::Classic,
            };
        }
        if let Some(v) = map.get("display_mode") {
            out.display_mode = match *v {
                "dec" => DisplayMode::RawDec,
                "hex" => DisplayMode::RawHex,
                "delta" => DisplayMode::Delta,
                "pct_delta" => DisplayMode::PctDelta,
                _ => DisplayMode::Eng,
            };
        }
        if let Some(v) = map
            .get("confirm_checksum_repair")
            .and_then(|s| s.parse().ok())
        {
            out.confirm_checksum_repair = v;
        }
        out.recent_files = recents;
        let mut win_positions = Vec::new();
        for (k, v) in &map {
            let Some(id_str) = k.strip_prefix("win_pos.") else {
                continue;
            };
            let Ok(id) = id_str.parse::<u64>() else {
                continue;
            };
            let Some((xs, ys)) = v.split_once(',') else {
                continue;
            };
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                if !win_positions.iter().any(|&(prev, _)| prev == id) {
                    win_positions.push((id, [x, y]));
                }
            }
        }
        win_positions.sort_by_key(|&(id, _)| id);
        out.window_positions = win_positions;
        out.clamp();
        out
    }

    #[cfg(test)]
    pub fn prune_missing_recents(&mut self) -> usize {
        prune_missing_paths(&mut self.recent_files)
    }
}

pub(crate) fn prune_missing_paths(paths: &mut Vec<PathBuf>) -> usize {
    let before = paths.len();
    paths.retain(|p| p.is_file());
    before.saturating_sub(paths.len())
}

pub fn resolve_state_file_path_for(
    os: &str,
    env_lookup: impl Fn(&str) -> Option<String>,
) -> Option<PathBuf> {
    let non_empty = |key: &str| {
        env_lookup(key)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    if let Some(dir) = non_empty("KIVITUNER_STATE_DIR") {
        return Some(PathBuf::from(dir).join("workspace-v1.cfg"));
    }
    match os {
        "windows" => non_empty("APPDATA")
            .or_else(|| non_empty("LOCALAPPDATA"))
            .map(|d| {
                PathBuf::from(d)
                    .join("kivituner-pilot")
                    .join("workspace-v1.cfg")
            }),
        "macos" => non_empty("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("kivituner-pilot")
                .join("workspace-v1.cfg")
        }),
        _ => non_empty("XDG_CONFIG_HOME")
            .map(|xdg| {
                PathBuf::from(xdg)
                    .join("kivituner-pilot")
                    .join("workspace-v1.cfg")
            })
            .or_else(|| {
                non_empty("HOME").map(|h| {
                    PathBuf::from(h)
                        .join(".config")
                        .join("kivituner-pilot")
                        .join("workspace-v1.cfg")
                })
            }),
    }
}

pub fn state_file_path() -> Option<PathBuf> {
    resolve_state_file_path_for(std::env::consts::OS, |k| std::env::var(k).ok())
}

/// Safe read-only snapshot of legacy Tauri preferences imported without touching the source file.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LegacyPrefsImport {
    pub dark_mode: Option<bool>,
    pub heatmap_palette: Option<HeatmapPalette>,
    pub display_mode: Option<DisplayMode>,
}

/// Reads legacy JSON preferences (`theme`, `palette`, `displayMode`) strictly read-only.
#[cfg(test)]
pub fn import_legacy_prefs_readonly(path: &Path) -> Option<LegacyPrefsImport> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let obj = val.as_object()?;
    let dark_mode = obj.get("theme").and_then(|v| v.as_str()).and_then(|s| {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    });
    let heatmap_palette = obj.get("palette").and_then(|v| v.as_str()).and_then(|s| {
        match s.trim().to_ascii_lowercase().as_str() {
            "classic" => Some(HeatmapPalette::Classic),
            "thermal" => Some(HeatmapPalette::Thermal),
            "spectrum" => Some(HeatmapPalette::Spectrum),
            "mono" | "monochrome" => Some(HeatmapPalette::Monochrome),
            _ => None,
        }
    });
    let display_mode = obj
        .get("displayMode")
        .and_then(|v| v.as_str())
        .and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
            "eng" => Some(DisplayMode::Eng),
            "dec" | "raw" => Some(DisplayMode::RawDec),
            "hex" => Some(DisplayMode::RawHex),
            "delta" => Some(DisplayMode::Delta),
            "pct_delta" => Some(DisplayMode::PctDelta),
            _ => None,
        });
    Some(LegacyPrefsImport {
        dark_mode,
        heatmap_palette,
        display_mode,
    })
}

pub fn load_workspace_state(path: &Path) -> PersistedWorkspace {
    let Ok(text) = fs::read_to_string(path) else {
        return PersistedWorkspace::default();
    };
    PersistedWorkspace::deserialize(&text)
}

pub fn save_workspace_state(path: &Path, ws: &PersistedWorkspace) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent)?;
    let seq = WS_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".workspace-v1-{}-{seq}.tmp", std::process::id()));
    let mut clamped = ws.clone();
    clamped.clamp();
    let payload = clamped.serialize();
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(payload.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(first_err) = fs::rename(&tmp, path) {
        #[cfg(target_os = "windows")]
        {
            if path.exists() {
                let _ = fs::remove_file(path);
                if fs::rename(&tmp, path).is_ok() {
                    return Ok(());
                }
            }
        }
        let _ = fs::remove_file(&tmp);
        return Err(first_err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_config_paths_and_readonly_legacy_import_work() {
        let lin = resolve_state_file_path_for("linux", |k| match k {
            "XDG_CONFIG_HOME" => Some("/cfg".to_owned()),
            _ => None,
        })
        .unwrap();
        assert!(lin.ends_with("kivituner-pilot/workspace-v1.cfg"));

        let mac = resolve_state_file_path_for("macos", |k| match k {
            "HOME" => Some("/users/demo".to_owned()),
            _ => None,
        })
        .unwrap();
        let mac_norm = mac.to_string_lossy().replace('\\', "/");
        assert!(mac_norm.contains("Library/Application Support/kivituner-pilot/workspace-v1.cfg"));

        let win = resolve_state_file_path_for("windows", |k| match k {
            "APPDATA" => Some("C:\\AppData".to_owned()),
            _ => None,
        })
        .unwrap();
        assert!(win.to_string_lossy().contains("kivituner-pilot"));

        let ov = resolve_state_file_path_for("linux", |k| match k {
            "KIVITUNER_STATE_DIR" => Some("/custom".to_owned()),
            _ => None,
        })
        .unwrap();
        assert_eq!(ov, PathBuf::from("/custom").join("workspace-v1.cfg"));

        // Read-only legacy prefs import must never modify the legacy file.
        let dir = std::env::temp_dir().join(format!("kivi-legacy-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("tauri-prefs.json");
        let original = r#"{"theme":"light","palette":"thermal","displayMode":"hex"}"#;
        fs::write(&legacy, original).unwrap();
        let imported = import_legacy_prefs_readonly(&legacy).expect("valid legacy JSON");
        assert_eq!(imported.dark_mode, Some(false));
        assert_eq!(imported.heatmap_palette, Some(HeatmapPalette::Thermal));
        assert_eq!(imported.display_mode, Some(DisplayMode::RawHex));
        assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
        assert!(import_legacy_prefs_readonly(&dir.join("missing.json")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
