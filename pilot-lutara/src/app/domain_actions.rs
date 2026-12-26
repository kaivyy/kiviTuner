//! Centralized Phase 6B-5 offline domain state and action dispatch for `PilotApp`.
//!
//! Keeps `actions.rs`, `file_actions.rs`, and `app/mod.rs` compact and under 1,000 LOC.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use kivi_checksum::xdf_checksum::XdfChecksumSpec;
use kivi_core::memory_map::MemoryMap;
use kivi_diff::DEFAULT_MAX_GAP;
use kivi_project::delta::Commit;
use kivi_project::savepoints::SavepointManager;

use super::{Document, EditFeedback, PilotApp, PilotTab, ScannerTab};
use crate::checksum_engine::{
    repair_session_checksums_shadow_only, verify_session_checksums, ChecksumAuditSnapshot,
};
use crate::document::{DocumentSession, EditOutcome};
use crate::domain_diff::{
    compare_sessions_for_multi_rom, compute_domain_diff, regions_to_diff_clusters,
    MultiRomMatrixDiff,
};
use crate::fixture::DiffCluster;
use crate::formats_import::ContainerSummary;
use crate::hex_srec::FirmwareImage;
use crate::project_bundle::{
    checkout_checkpoint, create_checkpoint, create_session_savepoint, restore_session_savepoint,
    save_kiviproj_with_savepoints_atomic, MAX_SAVEPOINT_BYTES, MAX_SAVEPOINT_ENTRIES,
};
use crate::scanner_engine::{
    promote_candidate_to_session, AsyncScannerWorker, DomainScanCandidate,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct BinDiffCacheKey {
    base_doc_id: u64,
    base_revision: u64,
    base_len: usize,
    target_doc_id: Option<u64>,
    target_revision: u64,
    target_len: usize,
    donor: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MultiRomCacheKey {
    base_doc_id: u64,
    base_revision: u64,
    base_defs_rev: u64,
    map_idx: usize,
    target_doc_id: Option<u64>,
    target_revision: u64,
    target_len: usize,
}

/// Cached zero-copy BinDiff view summary avoiding per-frame full-ROM cloning.
pub struct CachedBinDiff {
    pub clusters: Vec<DiffCluster>,
    pub changed_bytes: usize,
    pub max_delta: i32,
    pub mean_delta: f64,
    pub target_label: String,
}

fn summarize_byte_deltas(base: &[u8], target: &[u8], changed_bytes: usize) -> (i32, f64) {
    let mut max_delta = 0i32;
    let mut sum_delta = 0i64;
    for (&o, &m) in base.iter().zip(target.iter()) {
        if o != m {
            let d = (i32::from(m) - i32::from(o)).abs();
            max_delta = max_delta.max(d);
            sum_delta += i64::from(d);
        }
    }
    let mean_delta = if changed_bytes > 0 {
        sum_delta as f64 / changed_bytes as f64
    } else {
        0.0
    };
    (max_delta, mean_delta)
}

/// Offline domain parity state attached to [`PilotApp`].
pub struct DomainParityState {
    pub project_commits: HashMap<u64, Vec<Commit>>,
    pub savepoints_by_doc: HashMap<u64, SavepointManager>,
    pub xdf_checksums: HashMap<u64, Vec<XdfChecksumSpec>>,
    pub checksum_audit: Option<ChecksumAuditSnapshot>,
    pub checksum_feedback: Option<EditFeedback>,
    pub checksum_repair_armed: Option<String>,
    pub scanner_worker: AsyncScannerWorker,
    pub scanner_results: Vec<DomainScanCandidate>,
    pub scanner_status: String,
    pub diff_target_doc_id: Option<u64>,
    pub last_container_summary: Option<ContainerSummary>,
    pub checkpoint_note: String,
    bindiff_cache: RefCell<Option<(BinDiffCacheKey, Rc<CachedBinDiff>)>>,
    multi_rom_cache: RefCell<Option<(MultiRomCacheKey, Rc<MultiRomMatrixDiff>)>>,
}

impl Default for DomainParityState {
    fn default() -> Self {
        Self {
            project_commits: HashMap::new(),
            savepoints_by_doc: HashMap::new(),
            xdf_checksums: HashMap::new(),
            checksum_audit: None,
            checksum_feedback: None,
            checksum_repair_armed: None,
            scanner_worker: AsyncScannerWorker::default(),
            scanner_results: Vec::new(),
            scanner_status: "Ready. Click Run Scan to analyze active ROM offline.".to_owned(),
            diff_target_doc_id: None,
            last_container_summary: None,
            checkpoint_note: String::new(),
            bindiff_cache: RefCell::new(None),
            multi_rom_cache: RefCell::new(None),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn default_kiviproj_dest(app: &PilotApp) -> PathBuf {
    if let Some(src) = app.session.source_path.as_ref() {
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_owned());
        let parent = src.parent().unwrap_or_else(|| std::path::Path::new("."));
        parent.join(format!("{stem}.kiviproj"))
    } else {
        let base = app
            .session
            .name
            .strip_suffix(".bin")
            .unwrap_or(&app.session.name);
        std::env::temp_dir().join(format!("{base}.kiviproj"))
    }
}

impl PilotApp {
    pub fn active_commits(&self) -> &[Commit] {
        self.domain
            .project_commits
            .get(&self.session.doc_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn active_xdf_checksums(&self) -> &[XdfChecksumSpec] {
        self.domain
            .xdf_checksums
            .get(&self.session.doc_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Computes and caches zero-copy `kivi-diff` clusters for BinDiff without cloning target ROMs.
    pub fn compute_bindiff_view(&self) -> Rc<CachedBinDiff> {
        let base = self.session.original().as_slice();
        let other = self
            .domain
            .diff_target_doc_id
            .and_then(|id| self.other_docs.iter().find(|d| d.doc_id == id));
        let key = if let Some(doc) = other {
            BinDiffCacheKey {
                base_doc_id: self.session.doc_id,
                base_revision: self.session.defs_revision,
                base_len: base.len(),
                target_doc_id: Some(doc.doc_id),
                target_revision: doc.revision,
                target_len: doc.shadow().len(),
                donor: false,
            }
        } else {
            match self.diff_source {
                super::DiffSourceMode::SessionShadow => BinDiffCacheKey {
                    base_doc_id: self.session.doc_id,
                    base_revision: self.session.revision,
                    base_len: base.len(),
                    target_doc_id: Some(self.session.doc_id),
                    target_revision: self.session.defs_revision,
                    target_len: self.session.shadow().len(),
                    donor: false,
                },
                super::DiffSourceMode::DonorFixture => BinDiffCacheKey {
                    base_doc_id: self.session.doc_id,
                    base_revision: self.session.defs_revision,
                    base_len: base.len(),
                    target_doc_id: None,
                    target_revision: 0,
                    target_len: self.fixture.modified.len(),
                    donor: true,
                },
            }
        };
        if let Some((cached_key, cached)) = self.domain.bindiff_cache.borrow().as_ref() {
            if cached_key == &key {
                return Rc::clone(cached);
            }
        }
        let result = if let Some(doc) = other {
            let target = doc.shadow().as_slice();
            match compute_domain_diff(base, target, None, None, DEFAULT_MAX_GAP) {
                Ok((regions, _)) => {
                    let changed_bytes: usize = regions.iter().map(|r| r.changed_byte_count).sum();
                    let clusters =
                        regions_to_diff_clusters(base, target, &regions, &self.session.defs);
                    let (max_delta, mean_delta) =
                        summarize_byte_deltas(base, target, changed_bytes);
                    CachedBinDiff {
                        clusters,
                        changed_bytes,
                        max_delta,
                        mean_delta,
                        target_label: doc.name.clone(),
                    }
                }
                Err(_) => CachedBinDiff {
                    clusters: Vec::new(),
                    changed_bytes: 0,
                    max_delta: 0,
                    mean_delta: 0.0,
                    target_label: doc.name.clone(),
                },
            }
        } else {
            match self.diff_source {
                super::DiffSourceMode::SessionShadow => {
                    let target = self.session.shadow().as_slice();
                    let (clusters, changed_bytes) =
                        match compute_domain_diff(base, target, None, None, DEFAULT_MAX_GAP) {
                            Ok((regions, _)) => {
                                let ch: usize = regions.iter().map(|r| r.changed_byte_count).sum();
                                let cl = regions_to_diff_clusters(
                                    base,
                                    target,
                                    &regions,
                                    &self.session.defs,
                                );
                                (cl, ch)
                            }
                            Err(_) => (
                                self.session.diff_clusters().to_vec(),
                                self.session.changed_byte_count(),
                            ),
                        };
                    let (max_delta, mean_delta) =
                        summarize_byte_deltas(base, target, changed_bytes);
                    CachedBinDiff {
                        clusters,
                        changed_bytes,
                        max_delta,
                        mean_delta,
                        target_label: format!("{} (shadow)", self.session.name),
                    }
                }
                super::DiffSourceMode::DonorFixture => {
                    let target = self.fixture.modified.as_slice();
                    let (clusters, changed_bytes) =
                        match compute_domain_diff(base, target, None, None, DEFAULT_MAX_GAP) {
                            Ok((regions, _)) => {
                                let ch: usize = regions.iter().map(|r| r.changed_byte_count).sum();
                                let cl = regions_to_diff_clusters(
                                    base,
                                    target,
                                    &regions,
                                    &self.session.defs,
                                );
                                (cl, ch)
                            }
                            Err(_) => (
                                self.fixture.diff_clusters.clone(),
                                self.fixture.modified_byte_count,
                            ),
                        };
                    let (max_delta, mean_delta) =
                        summarize_byte_deltas(base, target, changed_bytes);
                    CachedBinDiff {
                        clusters,
                        changed_bytes,
                        max_delta,
                        mean_delta,
                        target_label: "Donor Fixture".to_owned(),
                    }
                }
            }
        };
        let rc = Rc::new(result);
        *self.domain.bindiff_cache.borrow_mut() = Some((key, Rc::clone(&rc)));
        rc
    }

    /// Computes and caches the bounded 6x8 Multi-ROM matrix delta preview.
    pub fn compute_multi_rom_view(
        &self,
        target_bytes: &[u8],
        target_name: &str,
        target_doc_id: Option<u64>,
        target_revision: u64,
    ) -> Rc<MultiRomMatrixDiff> {
        let key = MultiRomCacheKey {
            base_doc_id: self.session.doc_id,
            base_revision: self.session.revision,
            base_defs_rev: self.session.defs_revision,
            map_idx: self.selected_map,
            target_doc_id,
            target_revision,
            target_len: target_bytes.len(),
        };
        if let Some((cached_key, cached)) = self.domain.multi_rom_cache.borrow().as_ref() {
            if cached_key == &key {
                return Rc::clone(cached);
            }
        }
        let rc = Rc::new(compare_sessions_for_multi_rom(
            &self.session,
            target_bytes,
            target_name,
            self.selected_map,
        ));
        *self.domain.multi_rom_cache.borrow_mut() = Some((key, Rc::clone(&rc)));
        rc
    }

    /// Polls the bounded offline scanner worker without triggering idle redraws.
    pub fn poll_scanner_worker(&mut self) -> bool {
        let Some(res) = self.domain.scanner_worker.poll() else {
            return false;
        };
        let status = format!("{} ({} ms)", res.note, res.elapsed_ms);
        self.domain.scanner_results = res.candidates;
        self.domain.scanner_status = status;
        true
    }

    pub fn verify_active_checksums(&mut self) {
        let specs = self.active_xdf_checksums().to_vec();
        let snap = verify_session_checksums(&mut self.session, &specs);
        let msg = snap.summary.clone();
        self.domain.checksum_audit = Some(snap);
        self.domain.checksum_feedback = Some(EditFeedback::ok(msg));
    }

    pub fn repair_active_checksums_shadow(&mut self, algo_id: Option<&str>) {
        let specs = self.active_xdf_checksums().to_vec();
        match repair_session_checksums_shadow_only(&mut self.session, &specs, algo_id) {
            Ok((outcome, snap)) => {
                let msg = match outcome {
                    EditOutcome::Applied { changed_bytes, .. } => {
                        format!("Repaired shadow RAM ({changed_bytes} B). {}", snap.summary)
                    }
                    EditOutcome::NoOp => format!("Checksums already clean. {}", snap.summary),
                };
                self.sync_sources();
                self.refresh_edit_inputs();
                self.domain.checksum_audit = Some(snap);
                self.domain.checksum_feedback = Some(EditFeedback::ok(msg.clone()));
                self.file_feedback = Some(EditFeedback::ok(msg));
            }
            Err(err) => {
                self.domain.checksum_feedback = Some(EditFeedback::err(err.clone()));
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub fn create_project_checkpoint(&mut self) {
        let orig = self.session.original().as_slice().to_vec();
        let cur = self.session.shadow().as_slice().to_vec();
        let note = self.domain.checkpoint_note.clone();
        let history = self
            .domain
            .project_commits
            .entry(self.session.doc_id)
            .or_default();
        match create_checkpoint(&orig, &cur, history, &note, now_ms()) {
            Ok(commit) => {
                self.domain.checkpoint_note.clear();
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Saved checkpoint #{} ({} delta bytes)",
                    commit.id,
                    commit.deltas.len()
                )));
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub fn checkout_project_checkpoint(&mut self, commit_id: usize) {
        let history = self.active_commits().to_vec();
        match checkout_checkpoint(&mut self.session, &history, commit_id) {
            Ok(EditOutcome::Applied { label, .. }) => {
                self.sync_sources();
                self.refresh_edit_inputs();
                self.file_feedback = Some(EditFeedback::ok(label));
            }
            Ok(EditOutcome::NoOp) => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Already at checkpoint #{commit_id}"
                )));
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub fn save_project_bundle(&mut self) {
        if self.active_commits().is_empty() && self.session.is_dirty() {
            self.create_project_checkpoint();
        }
        let dest = if self.save_path_input.trim().ends_with(".kiviproj") {
            PathBuf::from(self.save_path_input.trim())
        } else {
            default_kiviproj_dest(self)
        };
        let commits = self.active_commits().to_vec();
        let savepoints = self.domain.savepoints_by_doc.get(&self.session.doc_id);
        match save_kiviproj_with_savepoints_atomic(
            &dest,
            self.session.source_path.as_deref(),
            &self.session,
            &commits,
            savepoints,
            self.save_overwrite,
        ) {
            Ok(written) => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Saved .kiviproj ({} KiB): {}",
                    written.div_ceil(1024),
                    dest.display()
                )));
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err.to_string()));
            }
        }
    }

    pub(crate) fn handle_domain_action(
        &mut self,
        scope: &str,
        key: &str,
        item: Option<u64>,
    ) -> bool {
        match (scope, key) {
            ("scanner_ctrl", "run_scan") => {
                if !self.document.has_rom() {
                    self.domain.scanner_status = "Open a ROM before scanning.".to_owned();
                    return true;
                }
                let min_conf = match self.scanner_sensitivity {
                    0 => 82,
                    1 => 70,
                    _ => 50,
                };
                let rom = self.session.shadow().as_slice().to_vec();
                self.domain.scanner_status = match self.scanner_tab {
                    ScannerTab::BlindV3 => "Scanning ROM (Blind V3, max 2 threads)...".to_owned(),
                    ScannerTab::Heuristics => {
                        "Scanning ROM (Heuristics, max 2 threads)...".to_owned()
                    }
                    ScannerTab::Window16 => {
                        "Scanning ROM (16-bit Win, max 2 threads)...".to_owned()
                    }
                };
                self.domain
                    .scanner_worker
                    .start_scan(self.scanner_tab, min_conf, rom);
                true
            }
            ("scanner_ctrl", "cancel_scan") => {
                self.domain.scanner_worker.cancel();
                self.domain.scanner_status = "Scan cancelled.".to_owned();
                true
            }
            ("scanner_items", "cand_add") => {
                if let Some(idx) = item.and_then(|i| usize::try_from(i.checked_sub(1)?).ok()) {
                    if let Some(cand) = self.domain.scanner_results.get(idx).cloned() {
                        match promote_candidate_to_session(&mut self.session, &cand) {
                            Ok(map_idx) => {
                                self.document = Document::Defined;
                                self.selected_map = map_idx;
                                self.sync_sources();
                                self.refresh_edit_inputs();
                                self.open_view(PilotTab::Maps);
                                self.domain.scanner_status =
                                    format!("Added '{}' to active definitions.", cand.label);
                            }
                            Err(err) => self.domain.scanner_status = err,
                        }
                        return true;
                    }
                }
                false
            }
            ("inspector_ver", "proj_checkpoint") => {
                self.create_project_checkpoint();
                true
            }
            ("inspector_ver", "proj_savepoint") => {
                self.create_named_savepoint("");
                true
            }
            ("inspector_ver", "proj_save") | ("save_as_actions", "save_kiviproj") => {
                self.save_project_bundle();
                true
            }
            ("inspector_ver_2", "proj_checkout_stock") => {
                self.checkout_project_checkpoint(0);
                true
            }
            ("inspector_commit", "checkout_commit") => {
                if let Some(commit_id) = item.map(|v| v as usize) {
                    self.checkout_project_checkpoint(commit_id);
                    return true;
                }
                false
            }
            ("inspector_sp", "restore_sp") => {
                if let Some(rev_idx) = item.and_then(|v| usize::try_from(v.checked_sub(1)?).ok()) {
                    let sp_id = self
                        .domain
                        .savepoints_by_doc
                        .get(&self.session.doc_id)
                        .and_then(|mgr| {
                            let list = mgr.list_savepoints();
                            list.iter().rev().nth(rev_idx).map(|sp| sp.id.clone())
                        });
                    if let Some(id) = sp_id {
                        self.restore_named_savepoint(&id);
                        return true;
                    }
                }
                false
            }
            ("inspector_csum", "repair_shadow")
            | ("save_as_actions", "repair_shadow")
            | ("cs_c_b", "repair") => {
                // Respect user preference for 2-step arm/confirm before mutating shadow RAM checksums.
                let target = self
                    .domain
                    .checksum_repair_armed
                    .clone()
                    .unwrap_or_else(|| "auto".to_owned());
                if !self.parity.confirm_checksum_repair
                    || self.domain.checksum_repair_armed.is_some()
                {
                    self.domain.checksum_repair_armed = None;
                    let algo = (target != "auto").then_some(target.as_str());
                    self.repair_active_checksums_shadow(algo);
                } else {
                    self.domain.checksum_repair_armed = Some("auto".to_owned());
                    self.domain.checksum_feedback = Some(EditFeedback::ok(
                        "Repair armed: click Confirm Repair to update shadow RAM (undoable) or Cancel.",
                    ));
                }
                true
            }
            ("cs_c_b", "repair_cancel") | ("inspector_csum", "repair_cancel") => {
                self.domain.checksum_repair_armed = None;
                self.domain.checksum_feedback =
                    Some(EditFeedback::ok("Checksum repair cancelled."));
                true
            }
            ("cs_btns", "cs_moto") | ("cs_btns", "cs_all") => {
                self.verify_active_checksums();
                true
            }
            ("diff_source", "ds_session") => {
                self.domain.diff_target_doc_id = None;
                self.diff_source = super::DiffSourceMode::SessionShadow;
                true
            }
            ("diff_source", "ds_donor") => {
                self.domain.diff_target_doc_id = None;
                self.diff_source = super::DiffSourceMode::DonorFixture;
                true
            }
            ("diff_source", "ds_other") => {
                if let Some(other_id) = self.other_docs.first().map(|d| d.doc_id) {
                    self.domain.diff_target_doc_id = Some(other_id);
                    return true;
                }
                false
            }
            ("mr_slots", "mr_toggle_target") => {
                if self.domain.diff_target_doc_id.is_some() {
                    self.domain.diff_target_doc_id = None;
                } else {
                    self.domain.diff_target_doc_id = self.other_docs.first().map(|d| d.doc_id);
                }
                true
            }
            _ => false,
        }
    }

    pub(crate) fn mount_ols_import(
        &mut self,
        path: PathBuf,
        outcome: crate::formats_import::OlsImportOutcome,
    ) {
        self.record_recent_file(path);
        let summary = outcome.report.summary_line();
        if let Some(rom) = outcome.rom_bytes {
            let id = self.next_doc_id();
            let doc = DocumentSession::from_loaded_bin(
                outcome.rom_name.clone(),
                None,
                MemoryMap::new(rom),
                outcome.defs,
                Some(outcome.report),
                id,
            );
            self.open_new_document(doc);
            self.file_feedback = Some(EditFeedback::ok(format!(
                "Imported OLS {}: {summary}",
                outcome.rom_name
            )));
            self.active_modal = None;
        } else if self.document.has_rom() {
            self.session
                .replace_definitions(outcome.defs, Some(outcome.report));
            self.sync_sources();
            self.refresh_edit_inputs();
            self.file_feedback = Some(EditFeedback::ok(format!(
                "Imported OLS defs (no ROM image): {summary}"
            )));
            self.active_modal = None;
        } else {
            self.file_feedback = Some(EditFeedback::err(
                "OLS has no embedded ROM; open a BIN first",
            ));
        }
    }

    pub fn mount_kiviproj_import(
        &mut self,
        path: PathBuf,
        project: crate::project_bundle::LoadedKiviProject,
    ) {
        self.record_recent_file(path);
        let id = self.next_doc_id();
        let mut doc = DocumentSession::from_loaded_bin(
            project.rom_label.clone(),
            None,
            MemoryMap::new(project.original_rom),
            project.defs,
            Some(project.report),
            id,
        );
        doc.base_address = project.base_address;
        if project.current_rom != doc.original().as_slice() {
            let _ =
                doc.apply_shadow_snapshot(&project.current_rom, "Load .kiviproj tip".to_owned());
        }
        let commit_count = project.commits.len();
        self.domain.project_commits.insert(id, project.commits);
        self.domain.savepoints_by_doc.insert(id, project.savepoints);
        self.open_new_document(doc);
        self.file_feedback = Some(EditFeedback::ok(format!(
            "Loaded .kiviproj {} ({commit_count} commits)",
            project.rom_label
        )));
        self.active_modal = None;
    }

    pub(crate) fn mount_firmware_import(&mut self, path: PathBuf, image: FirmwareImage) {
        self.record_recent_file(path.clone());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "firmware.bin".to_owned());
        let id = self.next_doc_id();
        let mut doc = DocumentSession::from_loaded_bin(
            name.clone(),
            Some(path),
            MemoryMap::new(image.bytes),
            Vec::new(),
            None,
            id,
        );
        doc.base_address = image.base_address;
        doc.source_format = image.format_label.clone();
        let base_txt = image
            .base_address
            .map_or_else(|| "unknown".to_owned(), |a| format!("0x{a:08X}"));
        let warn_txt = if image.warnings.is_empty() {
            String::new()
        } else {
            format!(" | {} warnings", image.warnings.len())
        };
        self.open_new_document(doc);
        self.file_feedback = Some(EditFeedback::ok(format!(
            "Loaded {} {name} (base {base_txt}, {} segs, {} recs{warn_txt})",
            image.format_label,
            image.segments.len(),
            image.record_count
        )));
        self.active_modal = None;
    }

    pub fn create_named_savepoint(&mut self, label: &str) {
        let doc_id = self.session.doc_id;
        let mgr = self
            .domain
            .savepoints_by_doc
            .entry(doc_id)
            .or_insert_with(|| {
                SavepointManager::with_limits(MAX_SAVEPOINT_ENTRIES, MAX_SAVEPOINT_BYTES)
            });
        match create_session_savepoint(mgr, &self.session, label, now_ms()) {
            Ok(meta) => {
                self.file_feedback = Some(EditFeedback::ok(format!(
                    "Created savepoint '{}' ({})",
                    meta.label, meta.id
                )));
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub fn restore_named_savepoint(&mut self, sp_id: &str) {
        let Some(mgr) = self.domain.savepoints_by_doc.get(&self.session.doc_id) else {
            self.file_feedback = Some(EditFeedback::err("No savepoints for active document"));
            return;
        };
        match restore_session_savepoint(mgr, &mut self.session, sp_id) {
            Ok(EditOutcome::Applied { label, .. }) => {
                self.sync_sources();
                self.refresh_edit_inputs();
                self.file_feedback = Some(EditFeedback::ok(label));
            }
            Ok(EditOutcome::NoOp) => {
                self.file_feedback = Some(EditFeedback::ok("Already matches savepoint"));
            }
            Err(err) => {
                self.file_feedback = Some(EditFeedback::err(err));
            }
        }
    }

    pub(crate) fn mount_container_summary(&mut self, summary: ContainerSummary) {
        self.file_feedback = Some(EditFeedback::ok(format!(
            "{} {}: {}",
            summary.kind, summary.file_name, summary.detail
        )));
        self.domain.last_container_summary = Some(summary);
    }
}
