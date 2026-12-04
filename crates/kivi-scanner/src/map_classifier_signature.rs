//! O(N) ROM ASCII/run indexing and 6-mode strict signature matching.

use crate::pattern_search::MaskedSignatureScanner;

use super::schema::{RomAsciiToken, RomPrintableRun, SignatureMatchMode, SignatureSpec};

const MAX_WILDCARD_STAR_SPAN: usize = 16;

fn normalize_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

/// Validates that an explicit wildcard token pattern cannot bridge ECU families or generations.
pub fn validate_wildcard_signature(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() {
        return Err("wildcard pattern cannot be empty".to_string());
    }
    if pattern.chars().any(|c| c.is_ascii_whitespace() || c.is_control()) {
        return Err(format!("wildcard pattern '{pattern}' cannot contain whitespace or control chars"));
    }
    if !pattern
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '*' | '?'))
    {
        return Err(format!("wildcard pattern '{pattern}' contains disallowed characters"));
    }
    if pattern.contains("**") {
        return Err(format!("wildcard pattern '{pattern}' cannot contain consecutive '**'"));
    }
    let literal_alnum = pattern.chars().filter(|c| c.is_ascii_alphanumeric()).count();
    if literal_alnum < 3 {
        return Err(format!(
            "wildcard pattern '{pattern}' must contain at least 3 literal alphanumeric characters"
        ));
    }
    if literal_alnum * 2 < pattern.len() {
        return Err(format!(
            "wildcard pattern '{pattern}' literal ratio is below 50%"
        ));
    }
    if let Some((gen_prefix, _rest)) = pattern.split_once('-') {
        if gen_prefix.contains('*') || gen_prefix.contains('?') || gen_prefix.len() < 3 {
            return Err(format!(
                "wildcard pattern '{pattern}' cannot place wildcards inside generation prefix '{gen_prefix}'"
            ));
        }
    }
    let prefix_before_wild: String = pattern
        .chars()
        .take_while(|&c| c != '*' && c != '?')
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if (pattern.contains('*') || pattern.contains('?')) && prefix_before_wild.len() < 3 {
        return Err(format!(
            "wildcard pattern '{pattern}' must start with at least 3 literal alphanumeric characters"
        ));
    }
    Ok(())
}

/// Validates all constraints inside a [`SignatureSpec`].
pub fn validate_signature_spec(spec: &SignatureSpec) -> Result<(), String> {
    if spec.min_occurrences == Some(0) {
        return Err("signature min_occurrences must be >= 1".to_string());
    }
    if let (Some(lo), Some(hi)) = (spec.min_len, spec.max_len) {
        if lo > hi {
            return Err(format!("signature min_len ({lo}) > max_len ({hi})"));
        }
    }
    if let (Some(lo), Some(hi)) = (spec.addr_min, spec.addr_max) {
        if lo > hi {
            return Err(format!("signature addr_min (0x{lo:X}) > addr_max (0x{hi:X})"));
        }
    }

    let effective_mode = if spec.mode == SignatureMatchMode::Contextual {
        if spec.context_patterns.is_empty() {
            return Err("contextual signature requires at least one context pattern".to_string());
        }
        let pm = spec.primary_mode.unwrap_or(SignatureMatchMode::ExactToken);
        if pm == SignatureMatchMode::Contextual {
            return Err("contextual signature primary_mode cannot be contextual".to_string());
        }
        for ctx in &spec.context_patterns {
            if ctx.mode == SignatureMatchMode::Contextual {
                return Err("nested contextual patterns are not permitted".to_string());
            }
            validate_signature_spec(ctx)?;
        }
        pm
    } else {
        spec.mode
    };

    match effective_mode {
        SignatureMatchMode::ExactToken => {
            let p = if spec.normalize_whitespace {
                normalize_ws(&spec.pattern)
            } else {
                spec.pattern.trim().to_string()
            };
            if p.len() < 2 || p.len() > 128 {
                return Err(format!(
                    "exact token pattern '{}' must be between 2 and 128 characters",
                    spec.pattern
                ));
            }
            Ok(())
        }
        SignatureMatchMode::AnchoredPrefix | SignatureMatchMode::AnchoredSuffix => {
            let p = spec.pattern.trim();
            if p.len() < 2 || p.len() > 128 {
                return Err(format!(
                    "anchored signature '{}' must be between 2 and 128 characters",
                    spec.pattern
                ));
            }
            Ok(())
        }
        SignatureMatchMode::ExplicitWildcard => validate_wildcard_signature(spec.pattern.trim()),
        SignatureMatchMode::BinaryPattern => {
            let parsed = MaskedSignatureScanner::parse_pattern(&spec.pattern)
                .map_err(|e| format!("invalid binary signature '{}': {e}", spec.pattern))?;
            if parsed.len() > 256 {
                return Err("binary signature exceeds 256 bytes".to_string());
            }
            let min_lit = spec.min_literal_bytes.unwrap_or(2).max(1);
            let lit_count = parsed.iter().filter(|b| b.is_some()).count();
            if lit_count < min_lit {
                return Err(format!(
                    "binary signature '{}' has {} literal byte(s), fewer than required {min_lit}",
                    spec.pattern, lit_count
                ));
            }
            Ok(())
        }
        SignatureMatchMode::Contextual => Err("invalid contextual signature state".to_string()),
    }
}

/// Extracts all ASCII identifier tokens (`[A-Za-z0-9._-]`) and printable runs (`0x20..=0x7E`)
/// with exact byte offsets for O(N) cached strict signature matching.
pub fn extract_rom_ascii_index(rom: &[u8]) -> (Vec<RomAsciiToken>, Vec<RomPrintableRun>) {
    let mut tokens = Vec::new();
    let mut runs = Vec::new();

    let mut tok_start: Option<usize> = None;
    let mut run_start: Option<usize> = None;

    for (idx, &b) in rom.iter().enumerate() {
        let is_tok = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        let is_print = (0x20..=0x7E).contains(&b);

        match (tok_start, is_tok) {
            (None, true) => tok_start = Some(idx),
            (Some(s), false) => {
                if idx - s >= 2 {
                    let raw = String::from_utf8_lossy(&rom[s..idx]).into_owned();
                    let trimmed = raw.trim_matches(|c: char| matches!(c, '.' | '-'));
                    if trimmed.len() >= 2 {
                        let lead = raw.len() - raw.trim_start_matches(|c: char| matches!(c, '.' | '-')).len();
                        let upper = trimmed.to_ascii_uppercase();
                        tokens.push(RomAsciiToken {
                            offset: s + lead,
                            raw: trimmed.to_string(),
                            upper,
                        });
                    }
                }
                tok_start = None;
            }
            _ => {}
        }

        match (run_start, is_print) {
            (None, true) => run_start = Some(idx),
            (Some(s), false) => {
                if idx - s >= 3 {
                    let raw_slice = &rom[s..idx];
                    let raw = String::from_utf8_lossy(raw_slice).into_owned();
                    let trimmed = raw.trim();
                    if trimmed.len() >= 2 {
                        let lead = raw.len() - raw.trim_start().len();
                        runs.push(RomPrintableRun {
                            offset: s + lead,
                            raw: trimmed.to_string(),
                            upper: trimmed.to_ascii_uppercase(),
                        });
                    }
                }
                run_start = None;
            }
            _ => {}
        }
    }

    if let Some(s) = tok_start {
        if rom.len() - s >= 2 {
            let raw = String::from_utf8_lossy(&rom[s..]).into_owned();
            let trimmed = raw.trim_matches(|c: char| matches!(c, '.' | '-'));
            if trimmed.len() >= 2 {
                let lead = raw.len() - raw.trim_start_matches(|c: char| matches!(c, '.' | '-')).len();
                tokens.push(RomAsciiToken {
                    offset: s + lead,
                    raw: trimmed.to_string(),
                    upper: trimmed.to_ascii_uppercase(),
                });
            }
        }
    }
    if let Some(s) = run_start {
        if rom.len() - s >= 3 {
            let raw = String::from_utf8_lossy(&rom[s..]).into_owned();
            let trimmed = raw.trim();
            if trimmed.len() >= 2 {
                let lead = raw.len() - raw.trim_start().len();
                runs.push(RomPrintableRun {
                    offset: s + lead,
                    raw: trimmed.to_string(),
                    upper: trimmed.to_ascii_uppercase(),
                });
            }
        }
    }

    (tokens, runs)
}

pub(super) fn bounded_glob_match(pat: &[u8], txt: &[u8], depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    if pat.is_empty() {
        return txt.is_empty();
    }
    match pat[0] {
        b'?' => !txt.is_empty() && bounded_glob_match(&pat[1..], &txt[1..], depth + 1),
        b'*' => {
            let max_take = txt.len().min(MAX_WILDCARD_STAR_SPAN);
            for take in 0..=max_take {
                if bounded_glob_match(&pat[1..], &txt[take..], depth + 1) {
                    return true;
                }
            }
            false
        }
        ch => !txt.is_empty() && txt[0] == ch && bounded_glob_match(&pat[1..], &txt[1..], depth + 1),
    }
}

fn len_in_bounds(len: usize, min_len: Option<usize>, max_len: Option<usize>) -> bool {
    min_len.is_none_or(|lo| len >= lo) && max_len.is_none_or(|hi| len <= hi)
}

fn offset_in_bounds(off: usize, addr_min: Option<usize>, addr_max: Option<usize>) -> bool {
    addr_min.is_none_or(|lo| off >= lo) && addr_max.is_none_or(|hi| off <= hi)
}

fn collect_primary_match_offsets(
    rom: &[u8],
    tokens: &[RomAsciiToken],
    runs: &[RomPrintableRun],
    spec: &SignatureSpec,
    mode: SignatureMatchMode,
) -> Vec<usize> {
    let mut offsets = Vec::new();
    match mode {
        SignatureMatchMode::ExactToken => {
            let pat = if spec.normalize_whitespace {
                normalize_ws(&spec.pattern)
            } else {
                spec.pattern.trim().to_string()
            };
            let pat_cmp = if spec.case_sensitive { pat.clone() } else { pat.to_ascii_uppercase() };
            if pat.contains(char::is_whitespace) {
                for r in runs {
                    let hay = if spec.normalize_whitespace {
                        if spec.case_sensitive {
                            normalize_ws(&r.raw)
                        } else {
                            normalize_ws(&r.upper)
                        }
                    } else if spec.case_sensitive {
                        r.raw.clone()
                    } else {
                        r.upper.clone()
                    };
                    let hb = hay.as_bytes();
                    let pb = pat_cmp.as_bytes();
                    let mut from = 0usize;
                    while let Some(rel) = hay[from..].find(&pat_cmp) {
                        let s = from + rel;
                        let e = s + pb.len();
                        let s_ok = s == 0 || !hb[s - 1].is_ascii_alphanumeric();
                        let e_ok = e == hb.len() || !hb[e].is_ascii_alphanumeric();
                        let abs_off = r.offset + s;
                        if s_ok
                            && e_ok
                            && len_in_bounds(pat.len(), spec.min_len, spec.max_len)
                            && offset_in_bounds(abs_off, spec.addr_min, spec.addr_max)
                        {
                            offsets.push(abs_off);
                        }
                        from = e.max(from + 1);
                    }
                }
            } else {
                for t in tokens {
                    if !len_in_bounds(t.raw.len(), spec.min_len, spec.max_len)
                        || !offset_in_bounds(t.offset, spec.addr_min, spec.addr_max)
                    {
                        continue;
                    }
                    let cand = if spec.case_sensitive { &t.raw } else { &t.upper };
                    if cand == &pat_cmp {
                        offsets.push(t.offset);
                    }
                }
            }
        }
        SignatureMatchMode::AnchoredPrefix => {
            let pat = spec.pattern.trim();
            let pat_cmp = if spec.case_sensitive {
                pat.to_string()
            } else {
                pat.to_ascii_uppercase()
            };
            for t in tokens {
                if !len_in_bounds(t.raw.len(), spec.min_len, spec.max_len)
                    || !offset_in_bounds(t.offset, spec.addr_min, spec.addr_max)
                {
                    continue;
                }
                let cand = if spec.case_sensitive { &t.raw } else { &t.upper };
                if cand.starts_with(&pat_cmp) {
                    offsets.push(t.offset);
                }
            }
        }
        SignatureMatchMode::AnchoredSuffix => {
            let pat = spec.pattern.trim();
            let pat_cmp = if spec.case_sensitive {
                pat.to_string()
            } else {
                pat.to_ascii_uppercase()
            };
            for t in tokens {
                if !len_in_bounds(t.raw.len(), spec.min_len, spec.max_len)
                    || !offset_in_bounds(t.offset, spec.addr_min, spec.addr_max)
                {
                    continue;
                }
                let cand = if spec.case_sensitive { &t.raw } else { &t.upper };
                if cand.ends_with(&pat_cmp) {
                    offsets.push(t.offset);
                }
            }
        }
        SignatureMatchMode::ExplicitWildcard => {
            let pat = spec.pattern.trim();
            let pat_cmp = if spec.case_sensitive {
                pat.to_string()
            } else {
                pat.to_ascii_uppercase()
            };
            for t in tokens {
                if !len_in_bounds(t.raw.len(), spec.min_len, spec.max_len)
                    || !offset_in_bounds(t.offset, spec.addr_min, spec.addr_max)
                {
                    continue;
                }
                let cand = if spec.case_sensitive { &t.raw } else { &t.upper };
                if bounded_glob_match(pat_cmp.as_bytes(), cand.as_bytes(), 0) {
                    offsets.push(t.offset);
                }
            }
        }
        SignatureMatchMode::BinaryPattern => {
            if let Ok(parsed) = MaskedSignatureScanner::parse_pattern(&spec.pattern) {
                let start = spec.addr_min.unwrap_or(0).min(rom.len());
                let end = spec
                    .addr_max
                    .map(|hi| hi.saturating_add(parsed.len()).min(rom.len()))
                    .unwrap_or(rom.len());
                if start + parsed.len() <= end {
                    let sub = &rom[start..end];
                    let mut pos = 0usize;
                    let limit = sub.len() - parsed.len();
                    while pos <= limit {
                        let matched = parsed
                            .iter()
                            .enumerate()
                            .all(|(i, exp)| exp.is_none_or(|b| sub[pos + i] == b));
                        if matched {
                            let abs = start + pos;
                            if offset_in_bounds(abs, spec.addr_min, spec.addr_max) {
                                offsets.push(abs);
                            }
                            pos += parsed.len().max(1);
                        } else {
                            pos += 1;
                        }
                    }
                }
            }
        }
        SignatureMatchMode::Contextual => {}
    }
    offsets
}

/// Evaluates a validated [`SignatureSpec`] against ROM bytes and pre-indexed tokens.
pub fn eval_signature_spec(
    rom: &[u8],
    tokens: &[RomAsciiToken],
    runs: &[RomPrintableRun],
    spec: &SignatureSpec,
) -> bool {
    if validate_signature_spec(spec).is_err() {
        return false;
    }
    let min_occ = spec.min_occurrences.unwrap_or(1).max(1);
    if spec.mode == SignatureMatchMode::Contextual {
        let pm = spec.primary_mode.unwrap_or(SignatureMatchMode::ExactToken);
        let primary_offsets = collect_primary_match_offsets(rom, tokens, runs, spec, pm);
        if primary_offsets.len() < min_occ {
            return false;
        }
        let mut ctx_offsets_list = Vec::with_capacity(spec.context_patterns.len());
        for ctx in &spec.context_patterns {
            let offs = collect_primary_match_offsets(rom, tokens, runs, ctx, ctx.mode);
            if offs.len() < ctx.min_occurrences.unwrap_or(1).max(1) {
                return false;
            }
            ctx_offsets_list.push(offs);
        }
        let valid_primary = primary_offsets
            .into_iter()
            .filter(|&po| {
                ctx_offsets_list.iter().all(|c_offs| match spec.context_window_bytes {
                    Some(w) => c_offs.iter().any(|&co| co.abs_diff(po) <= w),
                    None => !c_offs.is_empty(),
                })
            })
            .count();
        return valid_primary >= min_occ;
    }
    collect_primary_match_offsets(rom, tokens, runs, spec, spec.mode).len() >= min_occ
}

/// Hardened evaluation of legacy [`MapCondition::RomAsciiContains`]:
/// rejects empty/short (`< 3`) needles, requires left delimiter boundary, enforces 10-char Bosch
/// HW length on bare `"0261"` / `"0281"`, and requires prefix delimiter (`'-'` / `'.'`) or right boundary.
pub fn eval_legacy_ascii_strict(rom: &[u8], tokens: &[RomAsciiToken], text: &str) -> bool {
    let q = text.trim();
    if q.len() < 3 {
        return false;
    }
    let up = q.to_ascii_uppercase();
    if up == "0261" || up == "0281" {
        return tokens.iter().any(|t| {
            t.raw.len() == 10
                && t.upper.starts_with(&up)
                && t.upper.chars().filter(|c| c.is_ascii_digit()).count() >= 8
        });
    }
    if up.ends_with('-') || up.ends_with('.') {
        let q_bytes = up.as_bytes();
        return rom.windows(q_bytes.len()).enumerate().any(|(i, w)| {
            w.eq_ignore_ascii_case(q_bytes)
                && (i == 0 || !rom[i - 1].is_ascii_alphanumeric())
        });
    }
    let q_bytes = up.as_bytes();
    rom.windows(q_bytes.len()).enumerate().any(|(i, w)| {
        if !w.eq_ignore_ascii_case(q_bytes) {
            return false;
        }
        let left_ok = i == 0 || !rom[i - 1].is_ascii_alphanumeric();
        let right_idx = i + q_bytes.len();
        let right_ok = right_idx == rom.len() || !rom[right_idx].is_ascii_alphanumeric();
        left_ok && right_ok
    })
}

/// Hardened evaluation of legacy [`MapCondition::RomPatternPresent`]:
/// rejects all-wildcard patterns or patterns with fewer than 2 literal non-wildcard bytes.
pub fn eval_legacy_pattern_strict(rom: &[u8], pattern: &str) -> bool {
    let Ok(parsed) = MaskedSignatureScanner::parse_pattern(pattern) else {
        return false;
    };
    if parsed.len() > 256 || parsed.iter().filter(|b| b.is_some()).count() < 2 {
        return false;
    }
    MaskedSignatureScanner::find_first(rom, &parsed).is_some()
}
