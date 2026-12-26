//! Bounded single-slot coalescing background checksum worker (`Stage E`).
//!
//! - Uses a single reusable `kivi-hash-worker` thread with a **1-slot coalescing queue**
//!   (`Mutex<WorkerSlot>` + `Condvar`), so rapid edits never accumulate unbounded `MemoryMap`
//!   clones in memory.
//! - Clones only `Arc` 4 KiB page pointers (`0 B` ROM data duplication, `0 B` `flat_cache`).
//! - Checks cooperative cancellation every `256 KiB` chunk during `crc32fast`-backed CRC32
//!   and before/after `kivi-core` multi-hash recomputation.
//! - Stamps every result with `(doc_id, revision, generation)` so obsolete, cancelled, or
//!   closed-document results can never overwrite newer document state or cross-contaminate docs.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kivi_checksum::compute_crc32_with_initial;
use kivi_core::memory_map::MemoryMap;

const HASH_CHUNK_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashJobKey {
    pub doc_id: u64,
    pub revision: u64,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashResult {
    pub key: HashJobKey,
    pub crc32: u32,
    pub sha256: String,
    pub queue_delay_us: u64,
    pub compute_us: u64,
    pub e2e_us: u64,
}

struct PendingJob {
    key: HashJobKey,
    mem: MemoryMap,
    cancel: Arc<AtomicBool>,
    enqueued_at: Instant,
}

#[derive(Default)]
struct WorkerSlot {
    pending: Option<PendingJob>,
    result: Option<HashResult>,
    shutdown: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HashWorkerStats {
    pub submitted: u64,
    pub coalesced: u64,
    pub completed: u64,
}

/// Reusable single-thread, 1-slot coalescing checksum worker with clean `Drop` join.
pub struct DeferredHashWorker {
    slot: Arc<(Mutex<WorkerSlot>, Condvar)>,
    handle: Option<JoinHandle<()>>,
    active_cancel: Option<Arc<AtomicBool>>,
    active_key: Option<HashJobKey>,
    next_generation: u64,
    submitted: Arc<AtomicU64>,
    coalesced: Arc<AtomicU64>,
    completed: Arc<AtomicU64>,
}

impl Default for DeferredHashWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl DeferredHashWorker {
    pub fn new() -> Self {
        let slot = Arc::new((Mutex::new(WorkerSlot::default()), Condvar::new()));
        let submitted = Arc::new(AtomicU64::new(0));
        let coalesced = Arc::new(AtomicU64::new(0));
        let completed = Arc::new(AtomicU64::new(0));

        let slot_w = Arc::clone(&slot);
        let completed_w = Arc::clone(&completed);
        let handle = thread::Builder::new()
            .name("kivi-hash-worker".to_owned())
            .spawn(move || loop {
                let job = {
                    let (lock, cv) = &*slot_w;
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    while guard.pending.is_none() && !guard.shutdown {
                        guard = match cv.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    if guard.shutdown {
                        break;
                    }
                    guard.pending.take()
                };
                let Some(mut job) = job else { continue };
                if job.cancel.load(Ordering::Relaxed) {
                    continue;
                }
                let start = Instant::now();
                let queue_delay_us = start.duration_since(job.enqueued_at).as_micros() as u64;
                let Some(crc32) = streaming_crc32(&job.mem, &job.cancel) else {
                    continue;
                };
                if job.cancel.load(Ordering::Relaxed) {
                    continue;
                }
                job.mem.recompute_hashes();
                if job.cancel.load(Ordering::Relaxed) {
                    continue;
                }
                let finish = Instant::now();
                let compute_us = finish.duration_since(start).as_micros() as u64;
                let e2e_us = finish.duration_since(job.enqueued_at).as_micros() as u64;
                let (lock, _) = &*slot_w;
                if let Ok(mut guard) = lock.lock() {
                    if !guard.shutdown && !job.cancel.load(Ordering::Relaxed) {
                        guard.result = Some(HashResult {
                            key: job.key,
                            crc32,
                            sha256: job.mem.hashes().sha256.clone(),
                            queue_delay_us,
                            compute_us,
                            e2e_us,
                        });
                        completed_w.fetch_add(1, Ordering::Relaxed);
                    }
                }
            })
            .ok();

        Self {
            slot,
            handle,
            active_cancel: None,
            active_key: None,
            next_generation: 0,
            submitted,
            coalesced,
            completed,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.active_key.is_some()
    }

    pub fn stats(&self) -> HashWorkerStats {
        HashWorkerStats {
            submitted: self.submitted.load(Ordering::Relaxed),
            coalesced: self.coalesced.load(Ordering::Relaxed),
            completed: self.completed.load(Ordering::Relaxed),
        }
    }

    /// Cancels any active or queued job and replaces the single pending slot with `mem`.
    pub fn submit(&mut self, doc_id: u64, revision: u64, mem: &MemoryMap) -> Option<HashJobKey> {
        self.cancel();
        self.handle.as_ref()?;
        self.next_generation = self.next_generation.saturating_add(1);
        let key = HashJobKey {
            doc_id,
            revision,
            generation: self.next_generation,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (lock, cv) = &*self.slot;
        let Ok(mut guard) = lock.lock() else {
            return None;
        };
        if guard.shutdown {
            return None;
        }
        if let Some(prev) = guard.pending.take() {
            prev.cancel.store(true, Ordering::Relaxed);
            self.coalesced.fetch_add(1, Ordering::Relaxed);
        }
        guard.result = None;
        guard.pending = Some(PendingJob {
            key,
            mem: mem.clone(),
            cancel: Arc::clone(&cancel),
            enqueued_at: Instant::now(),
        });
        self.submitted.fetch_add(1, Ordering::Relaxed);
        self.active_cancel = Some(cancel);
        self.active_key = Some(key);
        cv.notify_one();
        Some(key)
    }

    /// Cancels the currently active or queued job regardless of document identity.
    pub fn cancel(&mut self) {
        if let Some(flag) = self.active_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_key = None;
        let (lock, _) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            if let Some(prev) = guard.pending.take() {
                prev.cancel.store(true, Ordering::Relaxed);
            }
            guard.result = None;
        }
    }

    /// Cancels active/queued work only if it belongs to `doc_id` (used on document close).
    pub fn cancel_doc(&mut self, doc_id: u64) {
        if self.active_key.is_some_and(|k| k.doc_id == doc_id) {
            self.cancel();
        }
    }

    /// Returns the finished result only if its `(doc_id, revision, generation)` matches
    /// the current active job key; any stale or superseded result is discarded.
    pub fn poll_any_current(&mut self) -> Option<HashResult> {
        let active = self.active_key?;
        let (lock, _) = &*self.slot;
        let mut guard = lock.lock().ok()?;
        let res = guard.result.take()?;
        if res.key == active {
            self.active_key = None;
            self.active_cancel = None;
            Some(res)
        } else {
            None
        }
    }

    /// Polls for a completed result matching `(doc_id, revision)` specifically.
    #[cfg(test)]
    pub fn poll_current(&mut self, doc_id: u64, revision: u64) -> Option<HashResult> {
        let res = self.poll_any_current()?;
        (res.key.doc_id == doc_id && res.key.revision == revision).then_some(res)
    }

    /// Blocks up to `timeout` waiting for the active job (used in deterministic tests/benches).
    pub fn wait_current(&mut self, timeout: Duration) -> Option<HashResult> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(res) = self.poll_any_current() {
                return Some(res);
            }
            thread::sleep(Duration::from_millis(2));
        }
        None
    }
}

impl Drop for DeferredHashWorker {
    fn drop(&mut self) {
        self.cancel();
        let (lock, cv) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            guard.pending = None;
            guard.result = None;
            cv.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Fast `crc32fast`-backed chunked CRC32 without flattening `MemoryMap` into `flat_cache`.
pub fn streaming_crc32(mem: &MemoryMap, cancel: &AtomicBool) -> Option<u32> {
    let len = mem.len();
    let mut crc = 0u32;
    let mut off = 0usize;
    while off < len {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let take = (len - off).min(HASH_CHUNK_BYTES);
        let chunk = mem.read_window_vec(off, take);
        crc = compute_crc32_with_initial(&chunk, crc);
        off += take;
    }
    Some(crc)
}

/// Computes both IEEE CRC32 and byte-sum mod-256 in a single chunked pass without flattening.
pub fn streaming_crc32_and_mod256(mem: &MemoryMap) -> (u32, u8) {
    let len = mem.len();
    let mut crc = 0u32;
    let mut sum = 0u8;
    let mut off = 0usize;
    while off < len {
        let take = (len - off).min(HASH_CHUNK_BYTES);
        let chunk = mem.read_window_vec(off, take);
        for &b in &chunk {
            sum = sum.wrapping_add(b);
        }
        crc = compute_crc32_with_initial(&chunk, crc);
        off += take;
    }
    (crc, sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kivi_checksum::compute_crc32;
    use kivi_core::hash::compute_hashes;

    #[test]
    fn streaming_crc32_matches_reference_and_worker_discards_stale_results() {
        let mut data = vec![0x5Au8; 600 * 1024];
        data[1234] = 0xDE;
        data[500_000] = 0xAD;
        let mem1 = MemoryMap::new(data.clone());
        let cancel = AtomicBool::new(false);
        assert_eq!(
            streaming_crc32(&mem1, &cancel),
            Some(compute_crc32(&data)),
            "chunked crc32fast must match compute_crc32 bit-for-bit"
        );
        assert_eq!(mem1.flat_cache_bytes(), 0, "must never allocate flat_cache");

        // Rapid submit revision 1 then revision 2: rev 1 must be discarded as stale.
        let mut worker = DeferredHashWorker::new();
        let _ = worker.submit(1, 1, &mem1);
        let mut mem2 = mem1.clone();
        let _ = mem2.write_slice_deferred_hash(100, &[0x42, 0x99]);
        let expected_data = mem2.read_window_vec(0, mem2.len());
        let expected_crc = compute_crc32(&expected_data);
        let expected_sha = compute_hashes(&expected_data).sha256;
        let _ = worker.submit(1, 2, &mem2);

        let res = worker
            .wait_current(Duration::from_secs(5))
            .expect("expected rev 2 hash result");
        assert_eq!(res.key.revision, 2);
        assert_eq!(res.crc32, expected_crc);
        assert_eq!(res.sha256, expected_sha);
        assert!(worker.poll_current(1, 1).is_none());
    }

    #[test]
    fn adversarial_100_rapid_edits_coalesce_and_never_cross_contaminate_docs() {
        let base = vec![0x33u8; 4 * 1024 * 1024];
        let mut doc_a = MemoryMap::new(base.clone());
        let mut doc_b = MemoryMap::new(vec![0x77u8; 1024 * 1024]);
        let mut worker = DeferredHashWorker::new();

        // 100 rapid edits on doc A: single-slot queue must coalesce aggressively.
        for rev in 1u64..=100 {
            let _ = doc_a.write_slice_deferred_hash((rev as usize) * 16, &[rev as u8]);
            let _ = worker.submit(10, rev, &doc_a);
        }
        let stats_mid = worker.stats();
        assert_eq!(stats_mid.submitted, 100);
        assert!(
            stats_mid.completed <= 10,
            "100 rapid edits must stay bounded, completed={}",
            stats_mid.completed
        );

        let final_a = doc_a.read_window_vec(0, doc_a.len());
        let exp_a_crc = compute_crc32(&final_a);
        let exp_a_sha = compute_hashes(&final_a).sha256;
        let res_a = worker
            .wait_current(Duration::from_secs(10))
            .expect("final doc A hash");
        assert_eq!(res_a.key.doc_id, 10);
        assert_eq!(res_a.key.revision, 100);
        assert_eq!(res_a.crc32, exp_a_crc);
        assert_eq!(res_a.sha256, exp_a_sha);
        assert_eq!(doc_a.flat_cache_bytes(), 0);

        // Close-doc cancel on doc B prevents doc B result from leaking onto doc A.
        let _ = doc_b.write_slice_deferred_hash(64, &[0xAB]);
        let _ = worker.submit(20, 1, &doc_b);
        worker.cancel_doc(10); // wrong doc: must NOT cancel doc 20
        assert!(worker.is_busy());
        worker.cancel_doc(20); // matching doc: cancels cleanly
        assert!(!worker.is_busy());
        thread::sleep(Duration::from_millis(20));
        assert!(worker.poll_any_current().is_none());

        // Doc A and B switch/submit final reference check
        let _ = worker.submit(20, 2, &doc_b);
        let res_b = worker
            .wait_current(Duration::from_secs(5))
            .expect("doc B hash");
        let bytes_b = doc_b.read_window_vec(0, doc_b.len());
        assert_eq!(res_b.key.doc_id, 20);
        assert_eq!(res_b.crc32, compute_crc32(&bytes_b));
        assert_eq!(res_b.sha256, compute_hashes(&bytes_b).sha256);
    }

    #[test]
    fn drop_shuts_down_worker_cleanly_while_hashing_large_rom() {
        let large = MemoryMap::new(vec![0x55u8; 16 * 1024 * 1024]);
        let mut worker = DeferredHashWorker::new();
        let _ = worker.submit(99, 1, &large);
        let t0 = Instant::now();
        drop(worker);
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "worker Drop must cancel cooperatively and exit promptly"
        );
    }
}
