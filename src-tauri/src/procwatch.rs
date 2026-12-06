//! Clean-room process health monitoring and guarded heap trimming helpers.
//!
//! Reads `/proc/self/status` and `/proc/self/fd` on Linux using pure standard
//! library file I/O (no extra crate dependencies), and provides rate-limited
//! `malloc_trim(0)` reclamation on glibc targets.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_HEAP_TRIM_MS: AtomicU64 = AtomicU64::new(0);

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
        }
    }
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

/// Release freed heap arenas back to the OS on glibc Linux targets, subject to a rate limit.
///
/// Returns `true` when `malloc_trim(0)` ran and reclaimed memory (or `true` when executed on glibc),
/// and `false` if skipped due to cooldown or unsupported platform/libc.
pub fn maybe_trim_allocator_heap(min_interval_ms: u64) -> bool {
    let now = now_epoch_ms();
    let prev = LAST_HEAP_TRIM_MS.load(Ordering::Relaxed);
    if prev != 0 && now.saturating_sub(prev) < min_interval_ms {
        return false;
    }
    if LAST_HEAP_TRIM_MS
        .compare_exchange(prev, now.max(1), Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: `malloc_trim(0)` is documented thread-safe in glibc and releases unused top/free chunks.
        let rc = unsafe { malloc_trim(0) };
        rc == 1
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
            let trimmed = K32EmptyWorkingSet(GetCurrentProcess()) != 0;
            compacted || trimmed
        }
    }
    #[cfg(not(any(all(target_os = "linux", target_env = "gnu"), target_os = "windows")))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
