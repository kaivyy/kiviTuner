//! Bounded, cancellable offline ROM scanner adapter reusing `kivi-scanner`.
//!
//! Calls `kivi_scanner::configure_scanner_thread_pool(2)` once so Rayon never spins up
//! unbounded worker stacks on high-core machines.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Once};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{MapDef, MapKind, Scaling};
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::{configure_scanner_thread_pool, scan_rom_with_options};

use crate::app::ScannerTab;
use crate::document::DocumentSession;
use crate::xdf_import::{validate_and_dedup_maps, XdfValidationReport};

static POOL_INIT: Once = Once::new();

/// Ensures the global scanner thread pool stays capped at 2 threads.
pub fn init_bounded_scanner_pool() {
    POOL_INIT.call_once(|| {
        configure_scanner_thread_pool(2);
    });
}

/// Unified candidate row displayed in the Map Scanner dock.
#[derive(Clone, Debug, PartialEq)]
pub struct DomainScanCandidate {
    pub id: String,
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub dtype: DType,
    pub endian: Endian,
    pub confidence: u8,
    pub label: String,
    pub category: String,
    pub is_curve: bool,
    pub source: &'static str,
}

/// Completed result returned by [`AsyncScannerWorker`].
#[derive(Clone, Debug)]
pub struct ScanJobResult {
    pub job_id: u64,
    pub candidates: Vec<DomainScanCandidate>,
    pub elapsed_ms: u64,
    pub note: String,
}

/// Default scanner timeout deadline in milliseconds (cooperative check).
pub const SCAN_TIMEOUT_MS: u64 = 15_000;

enum ScanCmd {
    Run {
        job_id: u64,
        mode: ScannerTab,
        min_conf: u8,
        timeout_ms: u64,
        rom: Vec<u8>,
        cancel: Arc<AtomicBool>,
        reply: Sender<ScanJobResult>,
    },
    Shutdown,
}

fn sort_candidates_deterministic(candidates: &mut [DomainScanCandidate]) {
    candidates.sort_by(|a, b| {
        b.confidence
            .cmp(&a.confidence)
            .then_with(|| a.address.cmp(&b.address))
            .then_with(|| a.rows.cmp(&b.rows))
            .then_with(|| a.cols.cmp(&b.cols))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn run_scan_sync(
    job_id: u64,
    mode: ScannerTab,
    min_conf: u8,
    timeout_ms: u64,
    rom: &[u8],
    cancel: &AtomicBool,
) -> ScanJobResult {
    init_bounded_scanner_pool();
    let t0 = Instant::now();
    let deadline = Duration::from_millis(timeout_ms);
    if cancel.load(Ordering::Relaxed) {
        return ScanJobResult {
            job_id,
            candidates: Vec::new(),
            elapsed_ms: 0,
            note: "Scan cancelled".to_owned(),
        };
    }
    if timeout_ms == 0 {
        return ScanJobResult {
            job_id,
            candidates: Vec::new(),
            elapsed_ms: 0,
            note: "Scan timed out (0 ms budget)".to_owned(),
        };
    }

    let (candidates, note) = match mode {
        ScannerTab::BlindV3 => {
            let opts = BlindV3ScanOptions {
                include_curves: true,
                include_8bit: None,
                include_32bit: None,
                include_flat: false,
                max_tables: Some(64),
                dtc_min_entries: 10,
                custom_rules_json: None,
            };
            let report = discover_blind_v3(rom, &opts);
            let list = report
                .tables
                .into_iter()
                .take(64)
                .map(|entry| {
                    let t = entry.table;
                    let dtype = match (t.cell_bits, t.is_signed, t.is_float) {
                        (32, _, true) => DType::F32,
                        (32, true, false) => DType::I32,
                        (32, false, false) => DType::U32,
                        (16, true, false) => DType::I16,
                        (16, false, false) => DType::U16,
                        (_, true, false) => DType::I8,
                        _ => DType::U8,
                    };
                    let endian = if t.little_endian {
                        Endian::Little
                    } else {
                        Endian::Big
                    };
                    let conf = (t.quality_score.clamp(0.0, 100.0)).round() as u8;
                    let category = entry
                        .classification
                        .map(|c| c.category)
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "Scanned".to_owned());
                    DomainScanCandidate {
                        id: format!("scan_{:06X}_{}x{}", t.address, t.rows, t.cols),
                        address: t.address,
                        rows: t.rows.max(1),
                        cols: t.cols.max(1),
                        dtype,
                        endian,
                        confidence: conf,
                        label: if t.label.trim().is_empty() {
                            format!("Candidate @ 0x{:04X}", t.address)
                        } else {
                            t.label
                        },
                        category,
                        is_curve: t.is_curve || t.rows <= 1,
                        source: "Blind V3",
                    }
                })
                .filter(|c| c.confidence >= min_conf)
                .collect::<Vec<_>>();
            let note = format!(
                "Blind V3: {} candidates ({} classified)",
                list.len(),
                report.classified_count
            );
            (list, note)
        }
        ScannerTab::Heuristics | ScannerTab::Window16 => {
            let pitches: Option<&[usize]> = if mode == ScannerTab::Window16 {
                Some(&[8, 12, 16])
            } else {
                None
            };
            let list = scan_rom_with_options(rom, min_conf, pitches)
                .into_iter()
                .take(64)
                .map(|c| DomainScanCandidate {
                    id: format!("scan_{:06X}_{}x{}", c.start_addr, c.rows, c.cols),
                    address: c.start_addr,
                    rows: c.rows.max(1),
                    cols: c.cols.max(1),
                    dtype: c.dtype,
                    endian: c.endian,
                    confidence: c.confidence,
                    label: c.name_hint,
                    category: if c.category_hint.trim().is_empty() {
                        "Scanned".to_owned()
                    } else {
                        c.category_hint
                    },
                    is_curve: c.rows <= 1,
                    source: if mode == ScannerTab::Window16 {
                        "16-bit Win"
                    } else {
                        "Heuristics"
                    },
                })
                .collect::<Vec<_>>();
            let note = format!(
                "{}: {} candidates (min conf {min_conf}%)",
                if mode == ScannerTab::Window16 {
                    "16-bit Win"
                } else {
                    "Heuristics"
                },
                list.len()
            );
            (list, note)
        }
    };

    if cancel.load(Ordering::Relaxed) {
        return ScanJobResult {
            job_id,
            candidates: Vec::new(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            note: "Scan cancelled".to_owned(),
        };
    }
    if t0.elapsed() > deadline {
        return ScanJobResult {
            job_id,
            candidates: Vec::new(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            note: format!("Scan timed out after {timeout_ms} ms"),
        };
    }
    let mut candidates = candidates;
    sort_candidates_deterministic(&mut candidates);
    ScanJobResult {
        job_id,
        candidates,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        note,
    }
}

/// Reusable single-thread background scanner with cooperative cancellation and stale-job discard.
pub struct AsyncScannerWorker {
    active_job_id: u64,
    cancel: Arc<AtomicBool>,
    cmd_tx: Option<Sender<ScanCmd>>,
    worker: Option<JoinHandle<()>>,
    rx: Option<Receiver<ScanJobResult>>,
}

impl Default for AsyncScannerWorker {
    fn default() -> Self {
        Self {
            active_job_id: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            cmd_tx: None,
            worker: None,
            rx: None,
        }
    }
}

impl Drop for AsyncScannerWorker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(ScanCmd::Shutdown);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl AsyncScannerWorker {
    fn ensure_worker(&mut self) -> &Sender<ScanCmd> {
        if self.cmd_tx.is_none() {
            let (tx, rx) = mpsc::channel::<ScanCmd>();
            let handle = thread::spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        ScanCmd::Run {
                            job_id,
                            mode,
                            min_conf,
                            timeout_ms,
                            rom,
                            cancel,
                            reply,
                        } => {
                            let res =
                                run_scan_sync(job_id, mode, min_conf, timeout_ms, &rom, &cancel);
                            let _ = reply.send(res);
                        }
                        ScanCmd::Shutdown => break,
                    }
                }
            });
            self.cmd_tx = Some(tx);
            self.worker = Some(handle);
        }
        self.cmd_tx.as_ref().expect("scanner worker initialized")
    }

    pub fn is_scanning(&self) -> bool {
        self.rx.is_some()
    }

    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.active_job_id = self.active_job_id.wrapping_add(1);
        self.rx = None;
    }

    pub fn start_scan(&mut self, mode: ScannerTab, min_conf: u8, rom: Vec<u8>) -> u64 {
        self.cancel();
        let job_id = self.active_job_id.wrapping_add(1);
        self.active_job_id = job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let (reply, rx) = mpsc::channel();
        self.rx = Some(rx);
        let tx = self.ensure_worker();
        let _ = tx.send(ScanCmd::Run {
            job_id,
            mode,
            min_conf,
            timeout_ms: SCAN_TIMEOUT_MS,
            rom,
            cancel,
            reply,
        });
        job_id
    }

    /// Non-blocking poll discarding any stale or cancelled scan result.
    pub fn poll(&mut self) -> Option<ScanJobResult> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(res) => {
                self.rx = None;
                (res.job_id == self.active_job_id).then_some(res)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                None
            }
        }
    }
}

/// Promotes a scanned candidate into `session.defs` and rebuilds `DefinitionIndex`.
/// Reuses existing index if a map with the same canonical scanner ID is already present.
pub fn promote_candidate_to_session(
    session: &mut DocumentSession,
    cand: &DomainScanCandidate,
) -> Result<usize, String> {
    if let Some(pos) = session.defs.iter().position(|d| d.id == cand.id) {
        return Ok(pos);
    }
    let kind = if cand.is_curve || cand.rows <= 1 {
        MapKind::Function
    } else {
        MapKind::Table
    };
    let map = MapDef {
        id: cand.id.clone(),
        name: cand.label.clone(),
        category: cand.category.clone(),
        address: cand.address,
        rows: cand.rows.max(1),
        cols: cand.cols.max(1),
        dtype: cand.dtype,
        endian: cand.endian,
        scaling: Scaling::raw(cand.dtype),
        kind,
        origin: Some(format!("scanner:{}", cand.source)),
        read_only: false,
        ..MapDef::default()
    };
    let mut defs = session.defs.clone();
    defs.push(map);
    let mut report = XdfValidationReport::default();
    let validated = validate_and_dedup_maps(defs, session.shadow().len(), &mut report);
    let idx = validated
        .iter()
        .position(|d| d.id == cand.id)
        .ok_or_else(|| "Promoted candidate missing after validation".to_owned())?;
    session.replace_definitions(validated, Some(report));
    Ok(idx)
}
