//! Clean-room process health monitoring, guarded heap trimming, and safe idle-trim coordination.
//!
//! Reads `/proc/self/status` and `/proc/self/fd` on Linux using pure standard
//! library file I/O (no extra crate dependencies), and provides rate-limited
//! platform memory reclamation (`malloc_trim(0)` on Linux glibc, `HeapCompact`/
//! `K32EmptyWorkingSet` on Windows x86/x64, `malloc_zone_pressure_relief` on macOS)
//! gated by an idle focus coordinator and hardware/work safety interlock.

use crate::commands::AppState;
use crate::flash_commands::FlashEngineState;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Delay after the last focused app window loses focus before running idle memory trim.
pub const IDLE_TRIM_DELAY_MS: u64 = 30_000;
/// Minimum cooldown between consecutive idle memory trim passes.
pub const IDLE_TRIM_COOLDOWN_MS: u64 = 60_000;

static LAST_HEAP_TRIM_MS: AtomicU64 = AtomicU64::new(0);
static LAST_IDLE_TRIM_MS: AtomicU64 = AtomicU64::new(0);

/// Allocator reclamation aggressiveness mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeapTrimMode {
    /// Post-operation gentle trim: compacts free heap blocks without forcing OS working-set eviction.
    Gentle,
    /// Idle background trim: safe to reclaim free arenas and compact working-set pages while idle.
    IdleDeep,
}

/// Domain-level resident memory breakdown sampled non-blockingly via `try_lock`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainMemoryGauges {
    pub active_rom_bytes: usize,
    pub active_rom_cow_delta_bytes: usize,
    pub active_flat_cache_bytes: usize,
    pub parked_docs_count: usize,
    pub parked_docs_resident_bytes: usize,
    pub datalog_frames_len: usize,
    pub datalog_frames_capacity: usize,
}

/// Cross-platform snapshot of current process memory and resource counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessMemorySnapshot {
    pub rss_bytes: u64,
    pub anon_bytes: u64,
    pub vm_peak_bytes: u64,
    pub fd_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle_count: Option<usize>,
    pub thread_count: Option<usize>,
    pub platform: String,
    pub supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain_gauges: Option<DomainMemoryGauges>,
}

impl Default for ProcessMemorySnapshot {
    fn default() -> Self {
        Self {
            rss_bytes: 0,
            anon_bytes: 0,
            vm_peak_bytes: 0,
            fd_count: None,
            handle_count: None,
            thread_count: None,
            platform: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
            supported: false,
            domain_gauges: None,
        }
    }
}

/// Samples resident ROM, CoW page delta, parked documents, and datalog queue sizes
/// without blocking active operations (`try_lock` only).
pub fn collect_domain_memory_gauges(state: &AppState) -> DomainMemoryGauges {
    let mut gauges = DomainMemoryGauges::default();

    if let Ok(mem_guard) = state.memory.try_lock() {
        if let Some(mem) = mem_guard.as_ref() {
            gauges.active_rom_bytes = mem.len();
            gauges.active_flat_cache_bytes = gauges
                .active_flat_cache_bytes
                .saturating_add(mem.flat_cache_bytes());
            if let Ok(orig_guard) = state.original_memory.try_lock() {
                if let Some(orig) = orig_guard.as_ref() {
                    gauges.active_rom_cow_delta_bytes = mem.unique_resident_bytes_against(orig);
                    gauges.active_flat_cache_bytes = gauges
                        .active_flat_cache_bytes
                        .saturating_add(orig.flat_cache_bytes());
                } else {
                    gauges.active_rom_cow_delta_bytes = mem.len();
                }
            }
        }
    } else if let Ok(orig_guard) = state.original_memory.try_lock() {
        if let Some(orig) = orig_guard.as_ref() {
            gauges.active_flat_cache_bytes = gauges
                .active_flat_cache_bytes
                .saturating_add(orig.flat_cache_bytes());
        }
    }

    if let Ok(docs_guard) = state.documents.try_lock() {
        let active_id = docs_guard.active_id.as_deref();
        for doc in &docs_guard.docs {
            if Some(doc.id.as_str()) == active_id {
                continue;
            }
            gauges.parked_docs_count += 1;
            if let Some(mem) = doc.memory.as_ref() {
                let resident = match doc.original_memory.as_ref() {
                    Some(orig) => orig.len().saturating_add(mem.unique_resident_bytes_against(orig)),
                    None => mem.len(),
                };
                gauges.parked_docs_resident_bytes = gauges
                    .parked_docs_resident_bytes
                    .saturating_add(resident)
                    .saturating_add(mem.flat_cache_bytes());
                if let Some(orig) = doc.original_memory.as_ref() {
                    gauges.parked_docs_resident_bytes = gauges
                        .parked_docs_resident_bytes
                        .saturating_add(orig.flat_cache_bytes());
                }
            }
        }
    }

    let (dl_len, dl_cap) = state.datalog.memory_gauge_nonblocking();
    gauges.datalog_frames_len = dl_len;
    gauges.datalog_frames_capacity = dl_cap;
    gauges
}

/// Captures process memory metrics enriched with non-blocking domain gauges from `AppState`.
pub fn capture_process_memory_snapshot_with_state(state: &AppState) -> ProcessMemorySnapshot {
    let mut snap = capture_process_memory_snapshot();
    snap.domain_gauges = Some(collect_domain_memory_gauges(state));
    snap
}

/// Parse a `Key:\t<N> kB` field from Linux `/proc/self/status` content into bytes.
pub fn parse_proc_status_kb(contents: &str, key: &str) -> Option<u64> {
    for line in contents.lines() {
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some(after_colon) = rest.strip_prefix(':') else {
            continue;
        };
        let value_token = after_colon.split_whitespace().next()?;
        let kb = value_token.parse::<u64>().ok()?;
        return kb.checked_mul(1024);
    }
    None
}

/// Parse an integer scalar field (such as `Threads:\t12`) from `/proc/self/status`.
pub fn parse_proc_status_usize(contents: &str, key: &str) -> Option<usize> {
    for line in contents.lines() {
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some(after_colon) = rest.strip_prefix(':') else {
            continue;
        };
        let value_token = after_colon.split_whitespace().next()?;
        return value_token.parse::<usize>().ok();
    }
    None
}

/// Capture live OS memory and file descriptor usage for diagnostics and telemetry.
pub fn capture_process_memory_snapshot() -> ProcessMemorySnapshot {
    #[cfg(target_os = "linux")]
    {
        let mut snap = ProcessMemorySnapshot {
            supported: true,
            ..ProcessMemorySnapshot::default()
        };
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            snap.rss_bytes = parse_proc_status_kb(&status, "VmRSS").unwrap_or(0);
            snap.anon_bytes = parse_proc_status_kb(&status, "RssAnon").unwrap_or(0);
            snap.vm_peak_bytes = parse_proc_status_kb(&status, "VmHWM")
                .or_else(|| parse_proc_status_kb(&status, "VmPeak"))
                .unwrap_or(snap.rss_bytes);
            snap.thread_count = parse_proc_status_usize(&status, "Threads");
        }
        if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
            snap.fd_count = Some(entries.count());
        }
        snap
    }
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct ProcessMemoryCountersEx {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
            private_usage: usize,
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn GetProcessHandleCount(h_process: *mut core::ffi::c_void, pdw_handle_count: *mut u32) -> i32;
            fn K32GetProcessMemoryInfo(
                process: *mut core::ffi::c_void,
                ppsmem_counters: *mut ProcessMemoryCountersEx,
                cb: u32,
            ) -> i32;
        }

        let mut snap = ProcessMemorySnapshot {
            supported: false,
            ..ProcessMemorySnapshot::default()
        };
        let mut counters: ProcessMemoryCountersEx = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
        let proc_handle = unsafe { GetCurrentProcess() };
        let mem_ok = unsafe {
            K32GetProcessMemoryInfo(proc_handle, &mut counters, counters.cb)
        };
        if mem_ok != 0 {
            snap.rss_bytes = counters.working_set_size as u64;
            snap.anon_bytes = counters.private_usage as u64;
            snap.vm_peak_bytes = counters.peak_working_set_size as u64;
            snap.supported = true;
        }
        let mut handles: u32 = 0;
        let handle_ok = unsafe { GetProcessHandleCount(proc_handle, &mut handles) };
        if handle_ok != 0 {
            snap.handle_count = Some(handles as usize);
        }
        snap
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        ProcessMemorySnapshot::default()
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Release freed heap arenas back to the OS subject to a rate limit and safety tier.
///
/// Uses gentle heap compaction during active sessions and allows deeper working-set
/// trimming only in [`HeapTrimMode::IdleDeep`].
pub fn maybe_trim_allocator_heap_with_mode(min_interval_ms: u64, mode: HeapTrimMode) -> bool {
    let gate = match mode {
        HeapTrimMode::Gentle => &LAST_HEAP_TRIM_MS,
        HeapTrimMode::IdleDeep => &LAST_IDLE_TRIM_MS,
    };
    let now = now_epoch_ms();
    let prev = gate.load(Ordering::Relaxed);
    if prev != 0 && now.saturating_sub(prev) < min_interval_ms {
        return false;
    }
    if gate
        .compare_exchange(prev, now.max(1), Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let _ = mode;
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: `malloc_trim(0)` is documented thread-safe in glibc and releases unused top/free chunks.
        let rc = unsafe { malloc_trim(0) };
        rc == 1
    }
    #[cfg(target_os = "macos")]
    {
        let _ = mode;
        extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut core::ffi::c_void, goal: usize) -> usize;
        }
        // SAFETY: Passing `NULL` and `0` asks libmalloc to relieve pressure across all registered zones cleanly.
        let relieved = unsafe { malloc_zone_pressure_relief(core::ptr::null_mut(), 0) };
        relieved > 0
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetProcessHeap() -> *mut core::ffi::c_void;
            fn HeapCompact(h_heap: *mut core::ffi::c_void, dw_flags: u32) -> usize;
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn K32EmptyWorkingSet(h_process: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: `GetProcessHeap`, `HeapCompact`, `GetCurrentProcess`, and `K32EmptyWorkingSet`
        // operate on the current process handle/default heap via kernel32 without transferring ownership.
        unsafe {
            let heap = GetProcessHeap();
            let compacted = !heap.is_null() && HeapCompact(heap, 0) != 0;
            if matches!(mode, HeapTrimMode::IdleDeep) {
                let trimmed = K32EmptyWorkingSet(GetCurrentProcess()) != 0;
                compacted || trimmed
            } else {
                compacted
            }
        }
    }
    #[cfg(not(any(
        all(target_os = "linux", target_env = "gnu"),
        target_os = "macos",
        target_os = "windows"
    )))]
    {
        let _ = mode;
        false
    }
}

/// Rate-limited post-operation heap compaction helper using [`HeapTrimMode::Gentle`].
pub fn maybe_trim_allocator_heap(min_interval_ms: u64) -> bool {
    maybe_trim_allocator_heap_with_mode(min_interval_ms, HeapTrimMode::Gentle)
}

/// Non-blocking snapshot of all hardware, transport, datalog, analysis, and disk operations
/// that must remain undisturbed (zero working-set page fault spikes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IdleSafetySnapshot {
    pub flash_in_progress: bool,
    pub transport_attached: bool,
    pub telemetry_active: bool,
    pub datalog_or_playback_active: bool,
    pub analysis_busy: bool,
    pub session_disk_busy: bool,
}

impl IdleSafetySnapshot {
    /// Captures all 6 hardware and worker safety signals without blocking.
    pub fn capture(app_state: &AppState, flash_state: &FlashEngineState) -> Self {
        Self {
            flash_in_progress: flash_state.is_flash_in_progress(),
            transport_attached: flash_state.is_transport_attached_nonblocking(),
            telemetry_active: app_state.telemetry.is_session_active_nonblocking(),
            datalog_or_playback_active: app_state.datalog.is_busy_nonblocking(),
            analysis_busy: app_state.analysis_pool.has_active_work(),
            session_disk_busy: app_state.session_disk_lock.try_lock().is_err(),
        }
    }

    /// Returns `true` only when every hardware, streaming, worker, and disk lock signal is idle.
    pub fn is_safe_to_trim(&self) -> bool {
        !(self.flash_in_progress
            || self.transport_attached
            || self.telemetry_active
            || self.datalog_or_playback_active
            || self.analysis_busy
            || self.session_disk_busy)
    }
}

/// Explicit outcome of an event-driven idle trim attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleTrimOutcome {
    CancelledByFocus,
    BlockedByActiveWork(IdleSafetySnapshot),
    Trimmed { allocator_reclaimed: bool },
}

/// Event-driven coordinator tracking app window focus transitions and scheduling one-shot
/// idle memory reclamation only after all app windows leave focus cleanly.
#[derive(Default)]
pub struct IdleTrimCoordinator {
    focused_windows: Mutex<HashSet<String>>,
    idle_epoch: AtomicU64,
}

impl IdleTrimCoordinator {
    /// Marks `label` as focused and cancels any pending idle trim epoch.
    pub fn on_window_focused(&self, label: &str) {
        {
            let mut focused = self
                .focused_windows
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            focused.insert(label.to_string());
        }
        self.idle_epoch.fetch_add(1, Ordering::AcqRel);
    }

    /// Marks `label` as unfocused or destroyed; returns `Some(new_idle_epoch)` only when the last
    /// focused window leaves focus so only a single quiet-period timer needs to be armed.
    pub fn on_window_unfocused_or_closed(&self, label: &str) -> Option<u64> {
        let all_unfocused = {
            let mut focused = self
                .focused_windows
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !focused.remove(label) {
                return None;
            }
            focused.is_empty()
        };
        if all_unfocused {
            Some(self.idle_epoch.fetch_add(1, Ordering::AcqRel) + 1)
        } else {
            None
        }
    }

    /// Returns `true` iff no app window has gained or left focus since `expected_epoch` was armed.
    pub fn is_epoch_still_idle(&self, expected_epoch: u64) -> bool {
        let focused_empty = self
            .focused_windows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty();
        focused_empty && self.idle_epoch.load(Ordering::Acquire) == expected_epoch
    }

    /// Executes cache drop + OS heap reclaim iff focus remains idle and all 6 safety signals clear.
    /// Never mutates or drops authoritative `memory`, `original_memory`, `maps`, `undo`, `documents`,
    /// or `savepoints`.
    pub fn execute_if_idle_and_safe(
        &self,
        expected_epoch: u64,
        app_state: &AppState,
        flash_state: &FlashEngineState,
        cooldown_ms: u64,
    ) -> IdleTrimOutcome {
        if !self.is_epoch_still_idle(expected_epoch) {
            return IdleTrimOutcome::CancelledByFocus;
        }
        let snapshot = IdleSafetySnapshot::capture(app_state, flash_state);
        if !snapshot.is_safe_to_trim() {
            return IdleTrimOutcome::BlockedByActiveWork(snapshot);
        }
        app_state.invalidate_rom_snapshot_cache();
        // Drop lazy flat_cache buffers on active and parked MemoryMaps so idle periods release
        // contiguous copies while preserving paged 4 KiB CoW data intact.
        if let Ok(mut guard) = app_state.memory.try_lock() {
            if let Some(ref mut mem) = *guard {
                mem.drop_flat_cache();
            }
        }
        if let Ok(mut guard) = app_state.original_memory.try_lock() {
            if let Some(ref mut orig) = *guard {
                orig.drop_flat_cache();
            }
        }
        if let Ok(mut guard) = app_state.documents.try_lock() {
            for doc in &mut guard.docs {
                if let Some(ref mut mem) = doc.memory {
                    mem.drop_flat_cache();
                }
                if let Some(ref mut orig) = doc.original_memory {
                    orig.drop_flat_cache();
                }
            }
        }
        let allocator_reclaimed =
            maybe_trim_allocator_heap_with_mode(cooldown_ms, HeapTrimMode::IdleDeep);
        IdleTrimOutcome::Trimmed {
            allocator_reclaimed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash_commands::TransportChoice;
    use kivi_core::memory_map::MemoryMap;
    use std::sync::atomic::AtomicU64;
    use std::sync::{Arc, Condvar};

    #[test]
    fn parse_proc_status_extracts_linux_memory_and_threads() {
        let sample = "\
Name:\tkivituner
VmPeak:\t  512000 kB
VmRSS:\t  128000 kB
VmHWM:\t  256000 kB
RssAnon:\t   64000 kB
Threads:\t14
";
        assert_eq!(parse_proc_status_kb(sample, "VmRSS"), Some(128_000 * 1024));
        assert_eq!(parse_proc_status_kb(sample, "RssAnon"), Some(64_000 * 1024));
        assert_eq!(parse_proc_status_kb(sample, "VmHWM"), Some(256_000 * 1024));
        assert_eq!(parse_proc_status_usize(sample, "Threads"), Some(14));
        assert_eq!(parse_proc_status_kb(sample, "Missing"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_proc_snapshot_reports_positive_rss_and_threads() {
        let snap = capture_process_memory_snapshot();
        assert!(snap.supported);
        assert!(snap.rss_bytes > 0);
        assert!(snap.thread_count.is_some_and(|n| n >= 1));
        assert!(snap.fd_count.is_some_and(|n| n >= 3));
    }

    #[test]
    fn heap_trim_rate_limit_prevents_back_to_back_storms() {
        // First invocation updates timestamp (may return true on glibc, false when no free pages).
        let _first = maybe_trim_allocator_heap(0);
        // Immediate second call with large cooldown must be rate-limited cleanly.
        assert!(!maybe_trim_allocator_heap(60_000));
    }

    #[test]
    fn idle_deep_trim_rate_limit_prevents_back_to_back_storms() {
        let _first = maybe_trim_allocator_heap_with_mode(0, HeapTrimMode::IdleDeep);
        assert!(!maybe_trim_allocator_heap_with_mode(
            60_000,
            HeapTrimMode::IdleDeep
        ));
    }

    #[test]
    fn idle_coordinator_arms_only_when_all_windows_unfocused_and_cancels_on_refocus() {
        let coord = IdleTrimCoordinator::default();
        coord.on_window_focused("main");
        coord.on_window_focused("kivi-diff");

        assert_eq!(coord.on_window_unfocused_or_closed("kivi-diff"), None);
        assert_eq!(coord.on_window_unfocused_or_closed("kivi-unknown"), None);

        let armed = coord
            .on_window_unfocused_or_closed("main")
            .expect("closing/unfocusing last focused window must arm timer");
        assert!(coord.is_epoch_still_idle(armed));

        coord.on_window_focused("main");
        assert!(!coord.is_epoch_still_idle(armed));
    }

    #[test]
    fn idle_safety_snapshot_blocks_trim_on_any_active_operation() {
        let app_state = AppState::default();
        let flash_state = FlashEngineState::default();

        assert!(IdleSafetySnapshot::capture(&app_state, &flash_state).is_safe_to_trim());

        {
            let _flash_guard = flash_state.acquire_flash_guard().expect("flash guard");
            let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
            assert!(snap.flash_in_progress);
            assert!(!snap.is_safe_to_trim());
        }

        flash_state.set_transport_choice_for_test(Some(TransportChoice::OpenPort2));
        let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
        assert!(snap.transport_attached);
        assert!(!snap.is_safe_to_trim());
        flash_state.set_transport_choice_for_test(None);

        app_state.telemetry.set_connecting_for_test(true);
        let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
        assert!(snap.telemetry_active);
        assert!(!snap.is_safe_to_trim());
        app_state.telemetry.set_connecting_for_test(false);

        {
            let _dl_guard = app_state.datalog.lock_recording_task_for_test();
            let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
            assert!(snap.datalog_or_playback_active);
            assert!(!snap.is_safe_to_trim());
        }

        {
            let _disk_guard = app_state.session_disk_lock.lock().expect("disk lock");
            let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
            assert!(snap.session_disk_busy);
            assert!(!snap.is_safe_to_trim());
        }

        // Verify worker_pool `analysis_busy` blocks while a background job is executing
        let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
        let gate_worker = Arc::clone(&gate);
        let pool = Arc::clone(&app_state.analysis_pool);
        let seq = Arc::new(AtomicU64::new(1));
        let handle = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .expect("rt");
            rt.block_on(pool.run_latest(&seq, 1, None, move || {
                let (lock, cv) = &*gate_worker;
                let mut state = lock.lock().unwrap();
                state.0 = true;
                cv.notify_all();
                while !state.1 {
                    state = cv.wait(state).unwrap();
                }
            }))
        });

        {
            let (lock, cv) = &*gate;
            let mut state = lock.lock().unwrap();
            while !state.0 {
                state = cv.wait(state).unwrap();
            }
            let snap = IdleSafetySnapshot::capture(&app_state, &flash_state);
            assert!(snap.analysis_busy);
            assert!(!snap.is_safe_to_trim());
            state.1 = true;
            cv.notify_all();
        }
        handle.join().expect("worker join").expect("worker ok");

        assert!(IdleSafetySnapshot::capture(&app_state, &flash_state).is_safe_to_trim());
    }

    #[test]
    fn execute_if_idle_and_safe_respects_focus_safety_and_preserves_rom_memory() {
        let app_state = AppState::default();
        let flash_state = FlashEngineState::default();
        let bytes = vec![0x12u8, 0x34, 0x56, 0x78];

        *app_state.memory.lock().unwrap() = Some(MemoryMap::new(bytes.clone()));
        *app_state.original_memory.lock().unwrap() = Some(MemoryMap::new(bytes.clone()));
        let (_, _) = app_state.shared_rom_snapshot().expect("snapshot cached");
        assert!(app_state.rom_snapshot_cache.lock().unwrap().is_some());

        let coord = IdleTrimCoordinator::default();
        coord.on_window_focused("main");
        let epoch = coord.on_window_unfocused_or_closed("main").expect("armed");

        // Active flash blocks trim and preserves snapshot cache
        {
            let _flash_guard = flash_state.acquire_flash_guard().expect("flash guard");
            let blocked = coord.execute_if_idle_and_safe(epoch, &app_state, &flash_state, 0);
            assert!(matches!(blocked, IdleTrimOutcome::BlockedByActiveWork(_)));
            assert!(app_state.rom_snapshot_cache.lock().unwrap().is_some());
        }

        // Refocus cancels the armed epoch cleanly
        coord.on_window_focused("main");
        assert_eq!(
            coord.execute_if_idle_and_safe(epoch, &app_state, &flash_state, 0),
            IdleTrimOutcome::CancelledByFocus
        );

        // Populate flat_cache before idle trim to verify it is released without harming bytes.
        let _ = app_state.memory.lock().unwrap().as_ref().unwrap().as_slice().len();
        // Idle and safe path drops only regenerable snapshot cache while leaving ROM intact
        let epoch2 = coord.on_window_unfocused_or_closed("main").expect("armed");
        let trimmed = coord.execute_if_idle_and_safe(epoch2, &app_state, &flash_state, 0);
        assert!(matches!(trimmed, IdleTrimOutcome::Trimmed { .. }));
        assert!(app_state.rom_snapshot_cache.lock().unwrap().is_none());
        assert_eq!(
            app_state
                .memory
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .flat_cache_bytes(),
            0
        );
        let gauges = collect_domain_memory_gauges(&app_state);
        assert_eq!(gauges.active_rom_bytes, bytes.len());
        assert_eq!(gauges.active_flat_cache_bytes, 0);
        assert_eq!(
            app_state.memory.lock().unwrap().as_ref().unwrap().as_slice(),
            bytes.as_slice()
        );
        assert_eq!(
            app_state
                .original_memory
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .as_slice(),
            bytes.as_slice()
        );
    }

    #[test]
    fn process_snapshot_handle_count_serde_roundtrip_is_optional() {
        let mut snap = ProcessMemorySnapshot {
            rss_bytes: 4096,
            anon_bytes: 2048,
            vm_peak_bytes: 8192,
            fd_count: None,
            handle_count: Some(128),
            thread_count: Some(6),
            platform: "windows/x86_64".to_string(),
            supported: true,
            ..Default::default()
        };
        let encoded = serde_json::to_string(&snap).expect("serialize");
        assert!(encoded.contains("\"handle_count\":128"));
        snap.handle_count = None;
        let legacy_json = r#"{"rss_bytes":1024,"anon_bytes":512,"vm_peak_bytes":2048,"fd_count":5,"thread_count":2,"platform":"linux/x86_64","supported":true}"#;
        let decoded: ProcessMemorySnapshot = serde_json::from_str(legacy_json).expect("legacy json deserialize");
        assert_eq!(decoded.handle_count, None);
        assert_eq!(decoded.fd_count, Some(5));
    }
}
