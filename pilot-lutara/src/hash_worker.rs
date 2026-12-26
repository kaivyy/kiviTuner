//! Bounded single-thread generation-aware deferred checksum worker (`Stage G1`).
//!
//! Clones only `Arc` 4 KiB page pointers (`0 B` ROM data duplication), checks cooperative
//! cancellation every `256 KiB` chunk during fast `crc32fast`-backed CRC32 computation,
//! and stamps results with `(doc_id, revision, generation)` so obsolete computations can
//! never overwrite newer document state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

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
}

enum WorkerMsg {
    Compute {
        key: HashJobKey,
        mem: MemoryMap,
        cancel: Arc<AtomicBool>,
    },
    Shutdown,
}

/// Reusable single-thread background checksum worker with clean `Drop` join.
pub struct DeferredHashWorker {
    tx: Option<Sender<WorkerMsg>>,
    rx: Receiver<HashResult>,
    handle: Option<JoinHandle<()>>,
    active_cancel: Option<Arc<AtomicBool>>,
    active_key: Option<HashJobKey>,
    next_generation: u64,
}

impl Default for DeferredHashWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl DeferredHashWorker {
    pub fn new() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<WorkerMsg>();
        let (res_tx, res_rx) = mpsc::channel::<HashResult>();
        let handle = thread::Builder::new()
            .name("kivi-hash-worker".to_owned())
            .spawn(move || {
                while let Ok(msg) = job_rx.recv() {
                    match msg {
                        WorkerMsg::Shutdown => break,
                        WorkerMsg::Compute {
                            key,
                            mut mem,
                            cancel,
                        } => {
                            let Some(crc32) = streaming_crc32(&mem, &cancel) else {
                                continue;
                            };
                            if cancel.load(Ordering::Relaxed) {
                                continue;
                            }
                            mem.recompute_hashes();
                            if cancel.load(Ordering::Relaxed) {
                                continue;
                            }
                            let _ = res_tx.send(HashResult {
                                key,
                                crc32,
                                sha256: mem.hashes().sha256.clone(),
                            });
                        }
                    }
                }
            })
            .ok();
        Self {
            tx: handle.is_some().then_some(job_tx),
            rx: res_rx,
            handle,
            active_cancel: None,
            active_key: None,
            next_generation: 0,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.active_key.is_some()
    }

    /// Cancels any in-flight calculation and queues a coalesced CoW snapshot job.
    pub fn submit(&mut self, doc_id: u64, revision: u64, mem: &MemoryMap) -> Option<HashJobKey> {
        self.cancel();
        let tx = self.tx.as_ref()?;
        self.next_generation = self.next_generation.saturating_add(1);
        let key = HashJobKey {
            doc_id,
            revision,
            generation: self.next_generation,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let sent = tx
            .send(WorkerMsg::Compute {
                key,
                mem: mem.clone(),
                cancel: Arc::clone(&cancel),
            })
            .is_ok();
        if sent {
            self.active_cancel = Some(cancel);
            self.active_key = Some(key);
            Some(key)
        } else {
            None
        }
    }

    pub fn cancel(&mut self) {
        if let Some(flag) = self.active_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_key = None;
    }

    /// Drains finished jobs, returning only a result matching the latest active key.
    /// Any obsolete result from earlier edits, undo/redo, or switched docs is discarded.
    pub fn poll_current(&mut self, doc_id: u64, revision: u64) -> Option<HashResult> {
        let mut latest = None;
        while let Ok(res) = self.rx.try_recv() {
            if self.active_key == Some(res.key) {
                self.active_key = None;
                self.active_cancel = None;
                if res.key.doc_id == doc_id && res.key.revision == revision {
                    latest = Some(res);
                }
            }
        }
        latest
    }
}

impl Drop for DeferredHashWorker {
    fn drop(&mut self) {
        self.cancel();
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(WorkerMsg::Shutdown);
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

#[cfg(test)]
mod tests {
    use super::*;
    use kivi_checksum::compute_crc32;
    use kivi_core::hash::compute_hashes;
    use std::time::{Duration, Instant};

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

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got = None;
        while Instant::now() < deadline {
            if let Some(res) = worker.poll_current(1, 2) {
                got = Some(res);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let res = got.expect("expected rev 2 hash result");
        assert_eq!(res.key.revision, 2);
        assert_eq!(res.crc32, expected_crc);
        assert_eq!(res.sha256, expected_sha);
        assert!(worker.poll_current(1, 1).is_none());
    }
}
