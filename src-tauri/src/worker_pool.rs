//! Clean-room bounded background worker pool, latest-value coalescing slot,
//! and deterministic Attempt/Seq state transitions (pure Rust std).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use tokio::sync::oneshot;

/// Coalescing single-slot inbox that retains only the newest unconsumed value.
///
/// Rapid producers (UI sliders, filter changes, re-scans) overwrite stale queued payloads
/// in O(1) instead of building an unbounded backlog.
pub struct LatestSlot<T> {
    inner: Mutex<LatestInner<T>>,
}

struct LatestInner<T> {
    seq: u64,
    value: Option<T>,
}

impl<T> Default for LatestSlot<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> LatestSlot<T> {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(LatestInner {
                seq: 0,
                value: None,
            }),
        }
    }

    /// Store `value`, overwriting any previously unconsumed item, and return its monotonic sequence.
    pub fn set(&self, value: T) -> u64 {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.seq = guard.seq.saturating_add(1);
        guard.value = Some(value);
        guard.seq
    }

    /// Take the stored value only if its sequence is newer than `last_seen_seq`.
    pub fn take_newer(&self, last_seen_seq: u64) -> Option<(u64, T)> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.seq > last_seen_seq {
            guard.value.take().map(|v| (guard.seq, v))
        } else {
            None
        }
    }

    pub fn current_seq(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).seq
    }
}

/// Deterministic state machine tracking single-active latest async attempts by `seq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptState {
    Idle,
    Running { seq: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptEvent {
    Start { seq: u64 },
    Complete { seq: u64 },
    Cancel { seq: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptEffect {
    Dispatch { seq: u64 },
    Supersede { prev_seq: u64, next_seq: u64 },
    EmitCompleted { seq: u64 },
    EmitCancelled { seq: u64 },
    IgnoreStale { seq: u64, active_seq: Option<u64> },
}

/// Pure deterministic transition helper rejecting stale async completions and supersedes cleanly.
pub fn step_attempt(state: AttemptState, event: AttemptEvent) -> (AttemptState, Vec<AttemptEffect>) {
    match (state, event) {
        (AttemptState::Idle, AttemptEvent::Start { seq }) => {
            (AttemptState::Running { seq }, vec![AttemptEffect::Dispatch { seq }])
        }
        (AttemptState::Running { seq: active }, AttemptEvent::Start { seq }) => {
            if seq > active {
                (
                    AttemptState::Running { seq },
                    vec![
                        AttemptEffect::Supersede {
                            prev_seq: active,
                            next_seq: seq,
                        },
                        AttemptEffect::Dispatch { seq },
                    ],
                )
            } else {
                (
                    state,
                    vec![AttemptEffect::IgnoreStale {
                        seq,
                        active_seq: Some(active),
                    }],
                )
            }
        }
        (AttemptState::Running { seq: active }, AttemptEvent::Complete { seq }) => {
            if seq == active {
                (AttemptState::Idle, vec![AttemptEffect::EmitCompleted { seq }])
            } else {
                (
                    state,
                    vec![AttemptEffect::IgnoreStale {
                        seq,
                        active_seq: Some(active),
                    }],
                )
            }
        }
        (AttemptState::Idle, AttemptEvent::Complete { seq }) => (
            AttemptState::Idle,
            vec![AttemptEffect::IgnoreStale {
                seq,
                active_seq: None,
            }],
        ),
        (AttemptState::Running { seq: active }, AttemptEvent::Cancel { seq }) => {
            if seq >= active {
                (AttemptState::Idle, vec![AttemptEffect::EmitCancelled { seq: active }])
            } else {
                (
                    state,
                    vec![AttemptEffect::IgnoreStale {
                        seq,
                        active_seq: Some(active),
                    }],
                )
            }
        }
        (AttemptState::Idle, AttemptEvent::Cancel { seq }) => (
            AttemptState::Idle,
            vec![AttemptEffect::IgnoreStale {
                seq,
                active_seq: None,
            }],
        ),
    }
}

type QueuedJob = Box<dyn FnOnce(InFlightGuard) + Send + 'static>;

struct PoolQueue {
    tasks: VecDeque<QueuedJob>,
    shutting_down: bool,
}

/// Bounded CPU-intensive worker pool capping concurrent threads to avoid thread explosions.
pub struct BoundedWorkerPool {
    max_workers: usize,
    started: AtomicBool,
    in_flight: Arc<AtomicUsize>,
    shared: Arc<(Mutex<PoolQueue>, Condvar)>,
    handles: Mutex<Vec<JoinHandle<()>>>,
}

struct InFlightGuard(Arc<AtomicUsize>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Default for BoundedWorkerPool {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .clamp(1, 4);
        Self::new(cpus)
    }
}

impl BoundedWorkerPool {
    pub fn new(max_workers: usize) -> Self {
        let worker_count = max_workers.clamp(1, 8);
        let shared = Arc::new((
            Mutex::new(PoolQueue {
                tasks: VecDeque::new(),
                shutting_down: false,
            }),
            Condvar::new(),
        ));
        Self {
            max_workers: worker_count,
            started: AtomicBool::new(false),
            in_flight: Arc::new(AtomicUsize::new(0)),
            shared,
            handles: Mutex::new(Vec::new()),
        }
    }

    fn ensure_workers_started(&self) {
        if self.started.load(Ordering::Acquire) {
            return;
        }
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        if self.started.load(Ordering::Acquire) {
            return;
        }
        while handles.len() < self.max_workers {
            let idx = handles.len();
            let shared_clone = Arc::clone(&self.shared);
            let in_flight = Arc::clone(&self.in_flight);
            let builder = std::thread::Builder::new().name(format!("kivi-worker-{idx}"));
            let handle = builder
                .spawn(move || loop {
                    let task = {
                        let (lock, cv) = &*shared_clone;
                        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while queue.tasks.is_empty() && !queue.shutting_down {
                            queue = cv.wait(queue).unwrap_or_else(|e| e.into_inner());
                        }
                        if queue.shutting_down && queue.tasks.is_empty() {
                            return;
                        }
                        queue.tasks.pop_front()
                    };
                    if let Some(job) = task {
                        in_flight.fetch_add(1, Ordering::AcqRel);
                        let guard = InFlightGuard(Arc::clone(&in_flight));
                        job(guard);
                    }
                })
                .expect("failed to spawn kivi bounded worker thread");
            handles.push(handle);
        }
        self.started.store(true, Ordering::Release);
    }

    pub fn active_worker_count(&self) -> usize {
        self.handles.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn has_active_work(&self) -> bool {
        self.in_flight.load(Ordering::Acquire) > 0 || self.queued_count() > 0
    }

    pub fn max_workers(&self) -> usize {
        self.max_workers
    }

    pub fn queued_count(&self) -> usize {
        self.shared
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tasks
            .len()
    }

    /// Execute a heavy closure on the bounded worker pool, skipping stale queued jobs
    /// whose sequence token (`my_seq`) was superseded before execution began.
    pub async fn run_latest<F, R>(
        &self,
        latest_seq: &Arc<AtomicU64>,
        my_seq: u64,
        cancelled: Option<Arc<AtomicBool>>,
        work: F,
    ) -> Result<Option<R>, String>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.ensure_workers_started();
        let seq_ref = Arc::clone(latest_seq);
        let (tx, rx) = oneshot::channel::<Result<Option<R>, String>>();
        let job: QueuedJob = Box::new(move |in_flight_guard| {
            let is_cancelled = cancelled
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire));
            if is_cancelled || seq_ref.load(Ordering::Acquire) != my_seq {
                // Drop guard before waking caller so `has_active_work()` reflects completion immediately.
                drop(in_flight_guard);
                let _ = tx.send(Ok(None));
                return;
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            drop(in_flight_guard);
            match result {
                Ok(val) => {
                    let _ = tx.send(Ok(Some(val)));
                }
                Err(_) => {
                    let _ = tx.send(Err("Bounded worker task panicked".to_string()));
                }
            }
        });

        {
            let (lock, cv) = &*self.shared;
            let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
            if queue.shutting_down {
                return Err("Worker pool is shutting down".to_string());
            }
            queue.tasks.push_back(job);
            cv.notify_one();
        }

        rx.await
            .map_err(|_| "Worker task dropped without delivering a result".to_string())?
    }
}

impl Drop for BoundedWorkerPool {
    fn drop(&mut self) {
        {
            let (lock, cv) = &*self.shared;
            let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
            queue.shutting_down = true;
            cv.notify_all();
        }
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        for handle in handles.drain(..) {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_slot_overwrites_stale_inputs_and_preserves_monotonic_seq() {
        let slot = LatestSlot::new();
        assert_eq!(slot.current_seq(), 0);
        assert_eq!(slot.set("first"), 1);
        assert_eq!(slot.set("second"), 2);
        assert_eq!(slot.set("third"), 3);

        assert_eq!(slot.take_newer(0), Some((3, "third")));
        assert_eq!(slot.take_newer(3), None);
        assert_eq!(slot.set("fourth"), 4);
        assert_eq!(slot.take_newer(2), Some((4, "fourth")));
    }

    #[test]
    fn attempt_fsm_rejects_stale_completions_and_supersedes_cleanly() {
        let s0 = AttemptState::Idle;
        let (s1, eff1) = step_attempt(s0, AttemptEvent::Start { seq: 1 });
        assert_eq!(s1, AttemptState::Running { seq: 1 });
        assert_eq!(eff1, vec![AttemptEffect::Dispatch { seq: 1 }]);

        let (s2, eff2) = step_attempt(s1, AttemptEvent::Start { seq: 2 });
        assert_eq!(s2, AttemptState::Running { seq: 2 });
        assert_eq!(
            eff2,
            vec![
                AttemptEffect::Supersede {
                    prev_seq: 1,
                    next_seq: 2
                },
                AttemptEffect::Dispatch { seq: 2 },
            ]
        );

        let (s3, eff_stale) = step_attempt(s2, AttemptEvent::Complete { seq: 1 });
        assert_eq!(s3, AttemptState::Running { seq: 2 });
        assert_eq!(
            eff_stale,
            vec![AttemptEffect::IgnoreStale {
                seq: 1,
                active_seq: Some(2)
            }]
        );

        let (s4, eff_done) = step_attempt(s3, AttemptEvent::Complete { seq: 2 });
        assert_eq!(s4, AttemptState::Idle);
        assert_eq!(eff_done, vec![AttemptEffect::EmitCompleted { seq: 2 }]);
    }

    #[tokio::test]
    async fn bounded_worker_pool_caps_concurrency_and_skips_superseded_queued_tasks() {
        let pool = Arc::new(BoundedWorkerPool::new(1));
        let latest = Arc::new(AtomicU64::new(1));
        let blocker_entered = Arc::new(AtomicBool::new(false));
        let blocker_release = Arc::new(AtomicBool::new(false));

        let entered_clone = Arc::clone(&blocker_entered);
        let release_clone = Arc::clone(&blocker_release);
        let latest_c1 = Arc::clone(&latest);
        let pool1 = Arc::clone(&pool);
        let h1 = tokio::spawn(async move {
            pool1
                .run_latest(&latest_c1, 1, None, move || {
                    entered_clone.store(true, Ordering::Release);
                    while !release_clone.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                    10u32
                })
                .await
        });

        while !blocker_entered.load(Ordering::Acquire) {
            tokio::task::yield_now().await;
        }

        let latest_c2 = Arc::clone(&latest);
        let pool2 = Arc::clone(&pool);
        let h2 = tokio::spawn(async move { pool2.run_latest(&latest_c2, 2, None, move || 20u32).await });

        while pool.queued_count() == 0 {
            tokio::task::yield_now().await;
        }
        let latest_c3 = Arc::clone(&latest);
        latest.store(3, Ordering::Release);
        blocker_release.store(true, Ordering::Release);
        let res3 = pool.run_latest(&latest_c3, 3, None, move || 30u32).await;

        let res1 = h1.await.expect("join h1");
        let res2 = h2.await.expect("join h2");

        assert_eq!(res1.expect("job1 ok"), Some(10));
        assert_eq!(res2.expect("job2 skipped"), None);
        assert_eq!(res3.expect("job3 ok"), Some(30));
    }

    #[tokio::test]
    async fn lazy_pool_spawns_zero_threads_until_first_submission() {
        let pool = BoundedWorkerPool::new(2);
        assert_eq!(pool.active_worker_count(), 0);
        assert_eq!(pool.max_workers(), 2);

        let latest = Arc::new(AtomicU64::new(1));
        let res = pool.run_latest(&latest, 1, None, || 42u32).await;
        assert_eq!(res.expect("lazy job ok"), Some(42));
        assert_eq!(pool.active_worker_count(), 2);
    }
}
