//! Versioned, zero-dependency persistence for recent files and workspace layout,
//! plus per-document view-state snapshots for lossless multi-ROM tab switching.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::app::{PilotTab, RightDock, WorkspaceMode};

/// Current persistence schema version (unsupported versions reset cleanly to defaults).
pub const WORKSPACE_SCHEMA_VERSION: u32 = 1;
/// Maximum persisted recent file paths.
pub const PERSIST_MAX_RECENTS: usize = 10;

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
    pub recent_files: Vec<PathBuf>,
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
            recent_files: Vec::new(),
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
    }

    pub fn serialize(&self) -> String {
        let mut s = format!(
            "schema_version={WORKSPACE_SCHEMA_VERSION}\nexplorer_open={}\nexplorer_width={}\ninspector_width={}\nright_dock={}\nsplit_3d_ratio={:.4}\nsplit_wave_ratio={:.4}\ndark_mode={}\n",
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
        );
        for p in self.recent_files.iter().take(PERSIST_MAX_RECENTS) {
            let line = p.display().to_string().replace(['\n', '\r'], "");
            if !line.is_empty() {
                s.push_str("recent=");
                s.push_str(&line);
                s.push('\n');
            }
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
        out.recent_files = recents;
        out.clamp();
        out
    }

    #[cfg(test)]
    pub fn prune_missing_recents(&mut self) -> usize {
        let before = self.recent_files.len();
        self.recent_files.retain(|p| p.is_file());
        before.saturating_sub(self.recent_files.len())
    }
}

pub fn state_file_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("KIVITUNER_STATE_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("workspace-v1.cfg"));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(
                PathBuf::from(trimmed)
                    .join("kivituner-pilot")
                    .join("workspace-v1.cfg"),
            );
        }
    }
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .map(|h| {
            PathBuf::from(h)
                .join(".config")
                .join("kivituner-pilot")
                .join("workspace-v1.cfg")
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
    let tmp = parent.join(format!(".workspace-v1-{}.tmp", std::process::id()));
    let mut clamped = ws.clone();
    clamped.clamp();
    fs::write(&tmp, clamped.serialize())?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}
