//! Low-level ROM structural quirk, code-overlap, region dominance, and scaling validity helpers.

use kivi_defs::expr::evaluate_scaling;

use crate::rom_identity::{normalise, IdentityStatus, IdentityVerification};
use crate::rom_memory_map::{RomMemoryRegion, RomRegionKind};

pub(super) fn check_size_mismatch_with_quirks(
    rom_len: usize,
    expected_rom_size: Option<usize>,
    expected_raw: Option<&str>,
) -> (bool, Option<String>) {
    let Some(exp) = expected_rom_size.filter(|&e| e > 0) else {
        return (false, None);
    };
    if exp == rom_len || exp.saturating_add(1) == rom_len {
        return (false, None);
    }
    // Check known XDF author quirk where decimal ROM size (e.g. "0x65536" for 65536 B) was
    // prefixed with "0x" in <XDFHEADER><REGION>.
    if let Some(raw) = expected_raw {
        let stripped = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
        if let Ok(dec_as_str) = stripped.parse::<usize>() {
            if dec_as_str == rom_len {
                return (
                    false,
                    Some(format!(
                        "Header REGION size '{raw}' matches ROM byte length {rom_len} when read as decimal-with-0x-prefix quirk"
                    )),
                );
            }
        }
    }
    // Allow <= 5% decimal-KiB rounding/trailer quirks (e.g. 0xFA000 = 1000 KiB for 1024 KiB ROM),
    // while catching real size class discrepancies (64K/256K/512K/1M/2M).
    let ratio = rom_len as f64 / exp as f64;
    if (0.95..=1.05).contains(&ratio) {
        return (
            false,
            Some(format!(
                "Header expected ROM size {exp} B is within 5% of actual ROM length {rom_len} B (minor header tolerance)"
            )),
        );
    }
    (
        true,
        Some(format!(
            "Header expected ROM size {exp} bytes differs from actual ROM length {rom_len} bytes"
        )),
    )
}

/// Checks if ROM & definition contain matching 6+ char program prefix with conflicting trailing revision token
/// (excluding substring/wildcard extensions of the same ID such as `3299048L20` inside `3299048L20EU`).
pub fn detect_revision_delta_from_identity(identity: &IdentityVerification) -> bool {
    if identity.status != IdentityStatus::Confirmed {
        return false;
    }
    let rom_norms: Vec<String> = identity.rom_tokens.iter().map(|t| normalise(t)).collect();
    let def_norms: Vec<String> = identity
        .definition_tokens
        .iter()
        .map(|t| normalise(t))
        .collect();
    let matched_norm = identity.matched_token.as_deref().map(normalise);

    for rt in &rom_norms {
        if rt.len() < 8 || rt.len() > 16 || rt.contains('*') {
            continue;
        }
        for dt in &def_norms {
            if dt.len() < 8 || dt.len() > 16 || dt.contains('*') || rt == dt {
                continue;
            }
            if rt.starts_with(dt) || dt.starts_with(rt) {
                continue;
            }
            if let Some(ref m) = matched_norm {
                if !m.is_empty() && rt.contains(m.as_str()) && dt.starts_with(m.as_str()) {
                    let suffix = &dt[m.len()..];
                    if suffix.is_empty() || rom_norms.iter().any(|r| r.contains(suffix)) {
                        continue;
                    }
                }
            }
            if rt.as_bytes()[..6] == dt.as_bytes()[..6] {
                return true;
            }
        }
    }
    false
}

pub(super) fn span_overlaps_true_code_or_vectors(
    min_off: usize,
    max_end: usize,
    rom_len: usize,
    reg: Option<RomRegionKind>,
    block_stats: Option<&[crate::blind_v2::prefilter::RomBlockStats]>,
    is_smooth_cal: bool,
) -> bool {
    let touches_mc = block_stats.is_some_and(|stats| {
        stats.iter().any(|st| {
            let st_end = st.offset + st.size;
            st.is_machine_code && st.offset < max_end && st_end > min_off
        })
    });
    if touches_mc {
        return true;
    }
    matches!(reg, Some(RomRegionKind::BootVectors))
        && ((rom_len >= 131_072 && !is_smooth_cal) || max_end <= 0x10)
}

/// Inspects raw 512 B `RomMemoryMap.regions` overlapping `[start, end)`.
/// Uses raw regions rather than downsampled `blocks` so 512 B boundaries are never blurred.
pub(crate) fn dominant_region_overlap(
    start: usize,
    end: usize,
    regions: &[RomMemoryRegion],
) -> Option<RomRegionKind> {
    if end <= start || regions.is_empty() {
        return None;
    }
    let mut best_code_or_vec: Option<(usize, RomRegionKind)> = None;
    let mut best_other: Option<(usize, RomRegionKind)> = None;
    let fast_sorted = regions.len() > 8
        && regions[0].start < regions[1].start
        && regions[regions.len() - 2].end <= regions[regions.len() - 1].start;
    let iter_slice = if fast_sorted {
        let first_idx = regions.partition_point(|r| r.end <= start);
        &regions[first_idx..]
    } else {
        regions
    };
    for r in iter_slice {
        if fast_sorted && r.start >= end {
            break;
        }
        let ov_start = start.max(r.start);
        let ov_end = end.min(r.end);
        if ov_end <= ov_start {
            continue;
        }
        let ov = ov_end - ov_start;
        if matches!(r.kind, RomRegionKind::Code | RomRegionKind::BootVectors) {
            if best_code_or_vec.is_none_or(|(b, _)| ov > b) {
                best_code_or_vec = Some((ov, r.kind));
            }
        } else if best_other.is_none_or(|(b, _)| ov > b) {
            best_other = Some((ov, r.kind));
        }
    }
    best_code_or_vec.or(best_other).map(|(_, k)| k)
}

pub(crate) fn check_scaling_validity(eq: &str, sample_raw: Option<f64>) -> bool {
    let trimmed = eq.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("X") {
        return true;
    }
    let test_x = sample_raw
        .filter(|x| x.is_finite() && *x != 0.0)
        .unwrap_or(1.0);
    match evaluate_scaling(trimmed, test_x) {
        Ok(v) => v.is_finite(),
        Err(_) => {
            // Try one more positive probe (10.0) in case X-1 caused zero denominator.
            matches!(evaluate_scaling(trimmed, 10.0), Ok(v) if v.is_finite())
        }
    }
}
