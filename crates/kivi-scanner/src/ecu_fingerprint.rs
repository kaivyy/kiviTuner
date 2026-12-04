//! Multi-OEM ECU fingerprint & binary ROM identification engine.
//!
//! Combines BMW MS41/MS42/MS43/MS45/GS20/GS8604/SMG patterns (`scan_bin_cal_ids.py`),
//! Bosch EDC15P/VM, EDC16U1/U31/U34, EDC17/MED17, ME7/MED9 (`ZedSuite/ecu_identifier.rs`),
//! Subaru/Toyota/Honda/Yamaha Denso SH705x (`5AA5A55A`), Hitachi M32R/SH7058/SH72543R,
//! Mitsubishi MH8104, Keihin MPC55xx/SH7058, and GM Delco P01/P59/E38/E39/E67/E92.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EcuIdentityStatus {
    Confirmed,
    Tentative,
    Conflict,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EcuFingerprint {
    pub manufacturer: String,
    pub family: String,
    pub variant: Option<String>,
    pub cal_ids: Vec<String>,
    pub hw_numbers: Vec<String>,
    pub sw_numbers: Vec<String>,
    pub part_numbers: Vec<String>,
    pub confidence: f32,
    pub evidence: Vec<String>,
    #[serde(default)]
    pub identity_status: EcuIdentityStatus,
    #[serde(default)]
    pub secondary_part_numbers: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.len() >= needle.len() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

const MAX_SCAN_ASCII_RUNS: usize = 262_144;

fn extract_ascii_runs(data: &[u8], min_len: usize, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for &b in data {
        if (0x20..=0x7E).contains(&b) {
            cur.push(b);
        } else {
            if cur.len() >= min_len {
                out.push(String::from_utf8_lossy(&cur).trim().to_string());
                if out.len() >= limit {
                    return out;
                }
            }
            cur.clear();
        }
    }
    if cur.len() >= min_len && out.len() < limit {
        out.push(String::from_utf8_lossy(&cur).trim().to_string());
    }
    out
}

fn extract_prefixed_digits(runs: &[String], prefix: &str, total_len: usize) -> Vec<String> {
    let mut res = Vec::new();
    for s in runs {
        let mut idx = 0usize;
        while let Some(rel) = s[idx..].find(prefix) {
            let start = idx + rel;
            if start + total_len <= s.len()
                && (start == 0 || !s.as_bytes()[start - 1].is_ascii_alphanumeric())
                && s.as_bytes()[start..start + total_len]
                    .iter()
                    .all(|b| b.is_ascii_digit())
                && (start + total_len == s.len()
                    || !s.as_bytes()[start + total_len].is_ascii_alphanumeric())
            {
                let cand = s[start..start + total_len].to_string();
                if !res.contains(&cand) {
                    res.push(cand);
                }
            }
            idx = start + 1;
        }
    }
    res
}

fn extract_prefixed_bosch_alnum10(runs: &[String], prefix: &str) -> Vec<String> {
    let mut res = Vec::new();
    for s in runs {
        let up = s.to_ascii_uppercase();
        let bytes = up.as_bytes();
        let mut idx = 0usize;
        while let Some(rel) = up[idx..].find(prefix) {
            let start = idx + rel;
            if start + 10 <= up.len()
                && (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
                && bytes[start..start + 10]
                    .iter()
                    .all(|b| b.is_ascii_alphanumeric())
                && bytes[start..start + 10]
                    .iter()
                    .filter(|b| b.is_ascii_digit())
                    .count()
                    >= 8
                && (start + 10 == up.len() || !bytes[start + 10].is_ascii_alphanumeric())
            {
                let cand = up[start..start + 10].to_string();
                if !res.contains(&cand) {
                    res.push(cand);
                }
            }
            idx = start + 1;
        }
    }
    res
}

fn collect_token_matches<F: Fn(&str) -> bool>(runs: &[String], pred: F) -> Vec<String> {
    let mut out = Vec::new();
    for s in runs {
        for tok in s.split(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-' && c != '*') {
            let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '*');
            if pred(clean) && !out.contains(&clean.to_string()) {
                out.push(clean.to_string());
            }
        }
    }
    out
}

fn runs_contains(runs: &[String], needle: &str) -> bool {
    runs.iter().any(|r| r.contains(needle))
}

fn runs_contains_word(runs: &[String], needle: &str) -> bool {
    runs.iter().any(|r| {
        let up = r.to_ascii_uppercase();
        let n = needle.to_ascii_uppercase();
        let bytes = up.as_bytes();
        let mut from = 0usize;
        while let Some(rel) = up[from..].find(&n) {
            let s = from + rel;
            let e = s + n.len();
            let s_ok = s == 0 || !bytes[s - 1].is_ascii_alphanumeric();
            let e_ok = e == bytes.len() || !bytes[e].is_ascii_alphanumeric();
            if s_ok && e_ok {
                return true;
            }
            from = s + 1;
        }
        false
    })
}

fn collect_honda_keihin_cal_ids(rom: &[u8]) -> Vec<String> {
    const KEIHIN_PREFIXES: &[&[u8]] = &[
        b"MKH", b"MKF", b"MKN", b"MJE", b"MGZ", b"MJW", b"MGP", b"MJC", b"N1A",
        b"MEL", b"MEE", b"MFL", b"MFN", b"MGJ", b"MFJ", b"MGM", b"K64", b"K61",
        b"K26", b"KYJ", b"KYK", b"KPP", b"KWW", b"K16", b"KZL", b"KVB", b"KZV",
        b"KYZ", b"K03", b"KN6",
    ];
    let mut out = Vec::new();
    for &prefix in KEIHIN_PREFIXES {
        let mut from = 0usize;
        while from + 8 <= rom.len() {
            let Some(rel) = find_bytes(&rom[from..], prefix) else {
                break;
            };
            let pos = from + rel;
            if pos + 8 <= rom.len() {
                let pre_ok = pos == 0 || matches!(rom[pos - 1], 0x00 | b' ' | 0xFF);
                let tail_ok = rom[pos + 3..pos + 7]
                    .iter()
                    .all(|&c| c.is_ascii_digit() || c.is_ascii_uppercase())
                    && rom[pos + 3..pos + 7].iter().any(|c| c.is_ascii_digit())
                    && matches!(rom[pos + 7], 0x00 | b' ' | b'-' | 0xFF);
                if pre_ok && tail_ok {
                    if let Ok(s) = std::str::from_utf8(&rom[pos..pos + 7]) {
                        let tok = s.to_string();
                        if !out.contains(&tok) {
                            out.push(tok);
                        }
                    }
                }
            }
            from = pos + 1;
        }
    }
    out
}

fn is_honda_keihin_checksum_structure(rom: &[u8]) -> bool {
    const VALID_KEIHIN_SIZES: &[usize] = &[
        0xC000,   // 48 KiB
        0xE000,   // 56 KiB
        0x10000,  // 64 KiB
        0x18000,  // 96 KiB
        0x40000,  // 256 KiB
        0x80000,  // 512 KiB
        0xC0000,  // 768 KiB
        0x100000, // 1 MiB
    ];
    let n = rom.len();
    if n < 0xC000 || !VALID_KEIHIN_SIZES.contains(&n) {
        return false;
    }
    let sum8: u8 = rom.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    let has_aa_tail = (n >= 16
        && rom[n - 4..n] == [0xAA, 0xAA, 0xAA, 0xAA]
        && rom[n - 16..n - 8] == [0xFF; 8]
        && rom[n - 7..n - 4] == [0xFF; 3])
        || (n == 0x100000
            && rom[0x7FFFC..0x80000] == [0xAA, 0xAA, 0xAA, 0xAA]
            && rom[0x7FFF0..0x7FFF8] == [0xFF; 8]
            && rom[0x80000..n].iter().all(|&b| b == 0xFF));
    let has_ff_n8 = n >= 16
        && rom[n - 16..n - 8].iter().all(|&b| b == 0xFF)
        && rom[n - 7..n].iter().all(|&b| b == 0xFF);
    let has_005a_hdr = n >= 4 && rom[..4] == [0x00, 0x5A, 0x00, 0x5A];
    let has_00001000_hdr = n >= 8 && rom[..8] == [0x00, 0x00, 0x10, 0x00, 0xFF, 0xFF, 0x10, 0x00];
    sum8 == 0 || has_aa_tail || has_ff_n8 || has_005a_hdr || has_00001000_hdr
}

fn identify_honda_shindengen(rom: &[u8], runs: &[String]) -> Option<EcuFingerprint> {
    if rom.len() < 0x10000 || !rom.ends_with(&[0x5A, 0x5A, 0x5A, 0x5A]) {
        return None;
    }
    const W_KEYSIG: [u8; 7] = [0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17];
    const R_KEYSIG: [u8; 6] = [0x91, 0x91, 0x0D, 0x00, 0x9E, 0x8D];
    const START0: [u8; 5] = [0xA5, 0xA5, 0xA5, 0xA5, 0x00];

    let has_wk = contains_bytes(rom, &W_KEYSIG);
    let has_rk = contains_bytes(rom, &R_KEYSIG);
    let sv_pos = find_bytes(rom, b"SV850");
    let sh_pos = find_bytes(rom, b"SH850").or_else(|| find_bytes(rom, b"DH850"));
    if sv_pos.is_none() && sh_pos.is_none() && !has_wk && !has_rk {
        return None;
    }

    let sum32_le = rom
        .chunks_exact(4)
        .fold(0u32, |acc, c| acc.wrapping_add(u32::from_le_bytes([c[0], c[1], c[2], c[3]])));
    let csum_ok = sum32_le == 0;
    let is_v850 = match (sv_pos, sh_pos) {
        (Some(sv), Some(sh)) => sv < sh,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => has_wk || has_rk,
    };
    let is_rh850b = !is_v850 && rom.len() > 40965 && rom[40960..40965] == START0;
    let cal_ids = collect_token_matches(runs, |t| {
        t.starts_with("SH850") || t.starts_with("DH850") || t.starts_with("SV850")
    });
    let mut evidence = vec!["Shindengen 5A5A5A5A ROM trailer".to_string()];
    if is_v850 {
        evidence.push("SV850 V850 platform identifier".to_string());
    } else if is_rh850b {
        evidence.push("SH850/DH850 RH850B (@0xA000) platform identifier".to_string());
    } else {
        evidence.push("SH850/DH850 RH850 platform identifier".to_string());
    }
    if has_wk {
        evidence.push("Shindengen write-key parameter signature".to_string());
    }
    if has_rk {
        evidence.push("Shindengen recovery-key parameter signature".to_string());
    }
    if csum_ok {
        evidence.push("32-bit LE word sum == 0".to_string());
    }

    Some(EcuFingerprint {
        manufacturer: "Shindengen".to_string(),
        family: if is_v850 {
            "Honda PGM-FI / Shindengen V850"
        } else {
            "Honda PGM-FI / Shindengen RH850"
        }
        .to_string(),
        variant: Some(format!(
            "{} KiB ({})",
            rom.len() / 1024,
            if is_v850 {
                "V850"
            } else if is_rh850b {
                "RH850B"
            } else {
                "RH850"
            }
        )),
        cal_ids,
        hw_numbers: Vec::new(),
        sw_numbers: Vec::new(),
        part_numbers: collect_token_matches(runs, |t| t.starts_with("38770")),
        confidence: if csum_ok && (has_wk || has_rk) { 0.96 } else { 0.92 },
        evidence,
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    })
}

fn clean_suzuki_part_token(tok: &str) -> String {
    if let Some((prefix, _)) = tok.split_once('*') {
        format!("{prefix}*")
    } else {
        tok.to_string()
    }
}

fn contains_ms43_concat_digits(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = s[from..].find("MS43") {
        let pos = from + rel;
        let pre_ok = pos >= 2 && bytes[pos - 2..pos].iter().all(|b| b.is_ascii_digit());
        let post_ok =
            pos + 8 <= bytes.len() && bytes[pos + 4..pos + 8].iter().all(|b| b.is_ascii_digit());
        if pre_ok && post_ok {
            return true;
        }
        from = pos + 1;
    }
    false
}

fn contains_ms42_concat_digits(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = s[from..].find("MS42") {
        let pos = from + rel;
        let pre_ok = pos >= 2 && bytes[pos - 2..pos].iter().all(|b| b.is_ascii_digit());
        let post_ok =
            pos + 8 <= bytes.len() && bytes[pos + 4..pos + 8].iter().all(|b| b.is_ascii_digit());
        if pre_ok && post_ok {
            return true;
        }
        from = pos + 1;
    }
    false
}

fn extract_ms43_cal_ids(runs: &[String]) -> Vec<String> {
    let mut out = collect_token_matches(runs, |t| {
        t.starts_with("4300") && (6..=12).contains(&t.len())
    });
    for s in runs {
        let mut from = 0usize;
        while let Some(rel) = s[from..].find("4300") {
            let pos = from + rel;
            if pos + 6 <= s.len() && s.as_bytes()[pos..pos + 6].iter().all(|b| b.is_ascii_digit())
            {
                let id = s[pos..pos + 6].to_string();
                if !out.contains(&id) && out.len() < 8 {
                    out.push(id);
                }
            }
            from = pos + 1;
        }
    }
    out
}

fn detect_ms43_markers(rom: &[u8], runs: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let size = rom.len();
    if size != 0x80000 && size != 0x10000 {
        return None;
    }
    if runs_contains_word(runs, "MS43") {
        let cals = extract_ms43_cal_ids(runs);
        return Some((
            cals,
            vec!["MS43 signature + Siemens calibration strings".to_string()],
        ));
    }
    let has_siemens = runs_contains(runs, "5WK9") || runs_contains_word(runs, "SIEMENS");
    if !has_siemens {
        return None;
    }
    let concat_run = runs
        .iter()
        .find(|r| r.contains("5WK9") && contains_ms43_concat_digits(r))
        .or_else(|| runs.iter().find(|r| contains_ms43_concat_digits(r)))?;
    let cals = extract_ms43_cal_ids(runs);
    let has_cal_ver = !cals.is_empty() || runs_contains(runs, "ca4300");
    if !has_cal_ver {
        return None;
    }
    let off = find_bytes(rom, concat_run.as_bytes()).unwrap_or(0);
    let snippet: String = concat_run.chars().take(48).collect();
    Some((
        cals,
        vec![format!(
            "MS43 concatenated Siemens header '{snippet}' @0x{off:X}"
        )],
    ))
}

fn find_tripled_mss54_block(rom: &[u8]) -> Option<(usize, &'static str, String)> {
    for prefix in [b"211322", b"211323", b"211325"] {
        let mut from = 0usize;
        while from + 48 <= rom.len() {
            let Some(rel) = find_bytes(&rom[from..], prefix) else {
                break;
            };
            let pos = from + rel;
            if pos + 48 <= rom.len() {
                let b0 = &rom[pos..pos + 16];
                let b1 = &rom[pos + 16..pos + 32];
                let b2 = &rom[pos + 32..pos + 48];
                if b0 == b1
                    && b0 == b2
                    && b0.iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
                {
                    let id = String::from_utf8_lossy(b0).to_string();
                    let variant = match prefix {
                        b"211322" => "MSS54",
                        b"211323" => "MSS54HP",
                        _ => "MSS54 CSL",
                    };
                    return Some((pos, variant, id));
                }
            }
            from = pos + 1;
        }
    }
    None
}

fn has_valid_mss54_id_token(token: &str) -> bool {
    token.len() == 16
        && (token.starts_with("211322")
            || token.starts_with("211323")
            || token.starts_with("211325"))
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
}

fn detect_bmw_mss54(rom: &[u8], runs: &[String]) -> Option<(&'static str, Vec<String>, Vec<String>)> {
    if !matches!(rom.len(), 0x8000 | 0x10000 | 0x80000 | 0x10_0000) {
        return None;
    }
    if let Some((pos, variant, id)) = find_tripled_mss54_block(rom) {
        return Some((
            variant,
            vec![id.clone()],
            vec![format!(
                "BMW {variant} tripled Siemens ID block '{id}' @0x{pos:X}"
            )],
        ));
    }
    if runs_contains_word(runs, "MSS54") {
        let cals = collect_token_matches(runs, has_valid_mss54_id_token);
        if !cals.is_empty() {
            return Some((
                "MSS54",
                cals,
                vec!["BMW MSS54 explicit marker + 16-char 21132x Siemens ID".to_string()],
            ));
        }
    }
    None
}

fn has_explicit_ms43_conflict_signal(runs: &[String]) -> bool {
    runs_contains_word(runs, "MS43")
        || ((runs_contains(runs, "5WK9") || runs_contains_word(runs, "SIEMENS"))
            && runs.iter().any(|r| contains_ms43_concat_digits(r))
            && !extract_ms43_cal_ids(runs).is_empty())
}

fn has_explicit_ms42_conflict_signal(runs: &[String]) -> bool {
    if runs_contains_word(runs, "MS42") {
        return true;
    }
    let cal_cands = collect_token_matches(runs, |t| {
        t.starts_with("0110") && (6..=16).contains(&t.len())
    });
    (runs_contains_word(runs, "SIEMENS") || runs_contains(runs, "5WK9"))
        && (runs.iter().any(|r| contains_ms42_concat_digits(r))
            || cal_cands.iter().any(|t| {
                t.starts_with("0110C6")
                    || t.starts_with("0110C7")
                    || t.starts_with("01100AD")
                    || t.starts_with("0110AD")
            }))
}

fn is_suzuki_rh850_32920_layout(rom: &[u8], runs: &[String]) -> bool {
    if rom.len() < 0x10_0000 || !runs_contains(runs, "32920-") {
        return false;
    }
    if runs_contains(runs, "BSW_RH_CORE") || runs_contains(runs, "RV850") {
        return true;
    }
    rom.len() >= 0x10010
        && rom[..0x10000].iter().all(|&b| b == 0xFF)
        && rom[0x10000..0x10004] == [0xE0, 0x57, 0x40, 0x10]
}

fn detect_gm_delco_p01_p59(rom: &[u8]) -> Option<(&'static str, String, String)> {
    let n = rom.len();
    let family = match n {
        0x80000 => "GM P01 (512K)",
        0x10_0000 => "GM P59 (1M)",
        _ => return None,
    };
    const M68K_DELCO_VEC: [u8; 8] = [0x00, 0xFF, 0xCE, 0x00, 0x00, 0x00, 0x04, 0x40];
    if n < 0x20000
        || rom[0..8] != M68K_DELCO_VEC
        || rom[0x1FFFE..0x20000] != [0x4A, 0xFC]
        || rom[n - 2..n] != [0x4A, 0xFC]
    {
        return None;
    }
    // Delco P01/P59 Calibration OS ID block: 8 ASCII digits + 4..=12 null bytes + 0x04 0xA7 tag.
    let mut pos = 0x20usize;
    while pos + 14 <= n {
        if rom[pos..pos + 8].iter().all(|b| b.is_ascii_digit())
            && !rom[pos - 1].is_ascii_alphanumeric()
        {
            let mut z = pos + 8;
            while z < n && z < pos + 20 && rom[z] == 0x00 {
                z += 1;
            }
            let zeros = z - (pos + 8);
            if (4..=12).contains(&zeros) && z + 2 <= n && rom[z] == 0x04 && rom[z + 1] == 0xA7 {
                let os_id = String::from_utf8_lossy(&rom[pos..pos + 8]).to_string();
                let ev = format!(
                    "GM Delco M68k reset vector + dual 0x4AFC + OS struct '{os_id}' @0x{pos:X}"
                );
                return Some((family, os_id, ev));
            }
        }
        pos += 1;
    }
    None
}

fn has_bosch_sw_digits_prefix(runs: &[String]) -> bool {
    runs.iter().any(|s| {
        let bytes = s.as_bytes();
        ["1037", "1039"].iter().any(|prefix| {
            let mut idx = 0usize;
            while let Some(rel) = s[idx..].find(prefix) {
                let start = idx + rel;
                if start + 10 <= bytes.len()
                    && (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
                    && bytes[start..start + 10].iter().all(|b| b.is_ascii_digit())
                    && (start + 10 == bytes.len() || !bytes[start + 10].is_ascii_digit())
                {
                    return true;
                }
                idx = start + 1;
            }
            false
        })
    })
}

fn has_vag_edc16_pn_and_sw(runs: &[String], hw_numbers: &[String], sw_numbers: &[String]) -> bool {
    let has_pn = runs.iter().any(|r| {
        r.contains("03G906016")
            || r.contains("03G906021")
            || r.contains("038906016")
            || r.contains("4L0910560")
    });
    if !has_pn {
        return false;
    }
    !sw_numbers.is_empty()
        || has_bosch_sw_digits_prefix(runs)
        || hw_numbers.iter().any(|h| {
            h.starts_with("0281011")
                || h.starts_with("0281012")
                || h.starts_with("0281013")
                || h.starts_with("0281014")
        })
}

fn is_valid_ms42_markers(rom: &[u8], runs: &[String]) -> bool {
    let size = rom.len();
    if size != 0x80000 && size != 0x8000 {
        return false;
    }
    if runs_contains_word(runs, "MS42") {
        return true;
    }
    if (runs_contains_word(runs, "SIEMENS") || runs_contains(runs, "5WK9"))
        && runs.iter().any(|r| contains_ms42_concat_digits(r))
    {
        return true;
    }
    let cal_cands = collect_token_matches(runs, |t| {
        t.starts_with("0110") && (6..=16).contains(&t.len())
    });
    if cal_cands.iter().any(|t| {
        t.starts_with("01100AD")
            || t.starts_with("0110AD")
            || t.starts_with("0110C6")
            || t.starts_with("0110C7")
            || t.starts_with("0110C8")
            || t.starts_with("0110C9")
            || t.starts_with("0110CA")
            || t.starts_with("011025")
    }) {
        return true;
    }
    !cal_cands.is_empty()
        && (runs_contains_word(runs, "SIEMENS")
            || runs_contains(runs, "5WK9")
            || runs_contains(runs, "CA42"))
}

fn oem_generation_bucket(family: &str) -> Option<&'static str> {
    let f = family.to_ascii_lowercase();
    if f.contains("edc17") || f.contains("med17") || f.contains("mevd17") || f.contains("me17") {
        Some("bosch_17_tricore")
    } else if f.contains("edc15") || f.contains("msa15") || f.contains("edc3") {
        Some("bosch_edc15")
    } else if f.contains("edc16") {
        Some("bosch_edc16")
    } else if f.contains("me7") {
        Some("bosch_me7")
    } else if f.contains("med9") || f.contains("me9") {
        Some("bosch_med9")
    } else if f.contains("bmw ms41") {
        Some("bmw_ms41")
    } else if f.contains("bmw ms42") {
        Some("bmw_ms42")
    } else if f.contains("bmw ms43") {
        Some("bmw_ms43")
    } else if f.contains("bmw mss54") {
        Some("bmw_mss54")
    } else {
        None
    }
}

fn collect_intra_oem_generation_signals(
    rom: &[u8],
    runs: &[String],
    hw_numbers: &[String],
    sw_numbers: &[String],
) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut gens = Vec::new();
    let size = rom.len();

    // Bosch mutually incompatible generations (Boot/cal tokens EDC17/MED17/MEVD17 share bosch_17_tricore).
    if runs_contains(runs, "EDC17") || runs_contains(runs, "MED17") || runs_contains(runs, "MEVD17") {
        gens.push(("bosch", "bosch_17_tricore", "Bosch TriCore (EDC17/MED17/MEVD17)"));
    }
    let has_v41 = size <= 0x10_0000
        && contains_bytes(rom, &[0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'V', b'4', b'.', b'1']);
    if runs_contains(runs, "EDC15") || runs_contains(runs, "038906019") || has_v41 {
        gens.push(("bosch", "bosch_edc15", "Bosch EDC15"));
    }
    if runs_contains(runs, "EDC16") || has_vag_edc16_pn_and_sw(runs, hw_numbers, sw_numbers) {
        gens.push(("bosch", "bosch_edc16", "Bosch EDC16"));
    }
    if runs_contains(runs, "ME7.") {
        gens.push(("bosch", "bosch_me7", "Bosch ME7"));
    }
    if runs_contains(runs, "MED9") {
        gens.push(("bosch", "bosch_med9", "Bosch MED9"));
    }

    // BMW Siemens mutually incompatible generations.
    if ((size == 24 * 1024 || size == 256 * 1024) && contains_bytes(rom, &[0x4E, 0x00, 0xFF, 0xFF]))
        || runs_contains_word(runs, "MS41")
    {
        gens.push(("siemens_continental", "bmw_ms41", "BMW MS41"));
    }
    if is_valid_ms42_markers(rom, runs) || has_explicit_ms42_conflict_signal(runs) {
        gens.push(("siemens_continental", "bmw_ms42", "BMW MS42"));
    }
    if detect_ms43_markers(rom, runs).is_some() || has_explicit_ms43_conflict_signal(runs) {
        gens.push(("siemens_continental", "bmw_ms43", "BMW MS43"));
    }
    if detect_bmw_mss54(rom, runs).is_some() || find_tripled_mss54_block(rom).is_some() {
        gens.push(("siemens_continental", "bmw_mss54", "BMW MSS54"));
    }

    gens
}

fn manufacturer_bucket(manufacturer: &str, family: &str) -> &'static str {
    let m = manufacturer.to_ascii_lowercase();
    let f = family.to_ascii_lowercase();
    if f.contains("suzuki denso rh850") {
        "suzuki_rh850"
    } else if m.contains("shindengen") {
        "honda_shindengen"
    } else if m.contains("keihin") || f.contains("keihin") {
        "honda_keihin"
    } else if m.contains("bosch") {
        "bosch"
    } else if f.contains("bmw") || f.contains("ems2000") || m.contains("siemens") || m.contains("continental") {
        "siemens_continental"
    } else if m.contains("denso") {
        "denso_sh"
    } else if m.contains("hitachi") {
        "hitachi"
    } else if m.contains("marelli") {
        "marelli"
    } else if m.contains("delco") || m.contains("delphi") {
        "gm_delco"
    } else {
        "unknown"
    }
}

fn finalize_with_conflict_check(
    rom: &[u8],
    runs: &[String],
    mut fp: EcuFingerprint,
) -> EcuFingerprint {
    let primary_bucket = manufacturer_bucket(&fp.manufacturer, &fp.family);
    if primary_bucket == "unknown" {
        return fp;
    }

    let mut signals: Vec<(&'static str, &'static str)> = Vec::new();
    if identify_honda_shindengen(rom, runs).is_some() {
        signals.push(("honda_shindengen", "Honda Shindengen (5A5A5A5A + SH850/SV850)"));
    }
    let keihin_cals = collect_honda_keihin_cal_ids(rom);
    if (!keihin_cals.is_empty() && is_honda_keihin_checksum_structure(rom))
        || runs_contains_word(runs, "KEIHIN")
    {
        signals.push(("honda_keihin", "Honda PGM-FI / Keihin"));
    }
    if runs_contains(runs, "32990-")
        || runs_contains(runs, "ECM-010L0")
        || is_suzuki_rh850_32920_layout(rom, runs)
    {
        signals.push(("suzuki_rh850", "Suzuki Denso RH850 (32990-/RH850)"));
    }
    if runs_contains(runs, "EDC17")
        || runs_contains(runs, "MED17")
        || runs_contains(runs, "MEVD17")
        || runs_contains(runs, "EDC16")
        || runs_contains(runs, "EDC15")
        || has_vag_edc16_pn_and_sw(runs, &fp.hw_numbers, &fp.sw_numbers)
        || !extract_prefixed_digits(runs, "0281", 10).is_empty()
    {
        signals.push(("bosch", "Bosch EDC/MED"));
    }
    if detect_ms43_markers(rom, runs).is_some()
        || has_explicit_ms43_conflict_signal(runs)
        || is_valid_ms42_markers(rom, runs)
        || has_explicit_ms42_conflict_signal(runs)
        || detect_bmw_mss54(rom, runs).is_some()
        || find_tripled_mss54_block(rom).is_some()
    {
        signals.push(("siemens_continental", "BMW Siemens MS4x/MSS54"));
    }
    if (matches!(rom.len(), 0x80000 | 0x10_0000 | 0x20_0000 | 0x30_0000 | 0x40_0000)
        && runs_contains(runs, "Delco"))
        || detect_gm_delco_p01_p59(rom).is_some()
    {
        signals.push(("gm_delco", "GM Delco PCM"));
    }

    for (bucket, label) in signals {
        // Suzuki 32990- ROMs legitimately contain 32920- strings; never flag denso_sh against suzuki_rh850.
        if bucket != primary_bucket
            && !(primary_bucket == "suzuki_rh850" && bucket == "denso_sh")
        {
            fp.conflicts.push(format!("Conflicting OEM signature detected: {label}"));
        }
    }

    if let Some(primary_gen) = oem_generation_bucket(&fp.family) {
        let gen_signals = collect_intra_oem_generation_signals(rom, runs, &fp.hw_numbers, &fp.sw_numbers);
        for (oem_bkt, gen_bkt, gen_label) in gen_signals {
            if oem_bkt == primary_bucket && gen_bkt != primary_gen {
                let msg = format!(
                    "Conflicting intra-OEM ECU generation detected: {gen_label} vs {}",
                    fp.family
                );
                if !fp.conflicts.contains(&msg) {
                    fp.conflicts.push(msg);
                }
            }
        }
    }

    if !fp.conflicts.is_empty() {
        fp.identity_status = EcuIdentityStatus::Conflict;
        fp.confidence = fp.confidence.min(0.49);
        fp.evidence.push(fp.conflicts.join("; "));
    } else if fp.identity_status == EcuIdentityStatus::Unknown {
        fp.identity_status = EcuIdentityStatus::Confirmed;
    }
    fp
}

/// Identifies ECU manufacturer, family, and calibration/HW/SW IDs from raw flash bytes.
pub fn identify_ecu_rom(rom: &[u8]) -> EcuFingerprint {
    let size = rom.len();
    let runs = extract_ascii_runs(rom, 4, MAX_SCAN_ASCII_RUNS);
    let mut hw_numbers = extract_prefixed_digits(&runs, "0281", 10);
    for h in extract_prefixed_digits(&runs, "0261", 10)
        .into_iter()
        .chain(extract_prefixed_bosch_alnum10(&runs, "0261"))
    {
        if !hw_numbers.contains(&h) {
            hw_numbers.push(h);
        }
    }
    for h in extract_prefixed_digits(&runs, "0265", 10) {
        if !hw_numbers.contains(&h) {
            hw_numbers.push(h);
        }
    }
    let mut sw_numbers = extract_prefixed_digits(&runs, "1037", 10);
    for s in extract_prefixed_digits(&runs, "1039", 10) {
        if !sw_numbers.contains(&s) {
            sw_numbers.push(s);
        }
    }

    // 0. Honda Shindengen RH850 / V850 (trailing 5A5A5A5A + SH850/SV850 + key/checksum structure)
    if let Some(sh) = identify_honda_shindengen(rom, &runs) {
        return finalize_with_conflict_check(rom, &runs, sh);
    }

    // 1. BMW Siemens MS41 / MS42 / MS43 / GS20
    if (size == 24 * 1024 || size == 256 * 1024) && contains_bytes(rom, &[0x4E, 0x00, 0xFF, 0xFF]) {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens".to_string(),
                family: "BMW MS41".to_string(),
                variant: Some(
                    if size == 24 * 1024 { "24 KiB partial" } else { "256 KiB full" }.to_string(),
                ),
                cal_ids: collect_token_matches(&runs, |t| t.starts_with("MS41") || t.starts_with("1429")),
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.94,
                evidence: vec!["MS41 cal magic [4E 00 FF FF] + size match".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if let Some((cals, ev)) = detect_ms43_markers(rom, &runs) {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens".to_string(),
                family: "BMW MS43".to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: cals,
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.93,
                evidence: ev,
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if is_valid_ms42_markers(rom, &runs) {
        let cals = collect_token_matches(&runs, |t| t.starts_with("0110") && (6..=16).contains(&t.len()));
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens".to_string(),
                family: "BMW MS42".to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: cals,
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.88,
                evidence: vec!["MS42 Siemens calibration ID / marker match".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if let Some((var_label, cals, ev)) = detect_bmw_mss54(rom, &runs) {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens".to_string(),
                family: "BMW MSS54".to_string(),
                variant: Some(format!("{var_label} ({} KiB)", size / 1024)),
                cal_ids: cals,
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.92,
                evidence: ev,
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if (size == 0x10000 && runs_contains_word(&runs, "GS20")) || runs_contains(&runs, "GS860") {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens / Bosch".to_string(),
                family: "BMW EGS/GS20 TCU".to_string(),
                variant: None,
                cal_ids: collect_token_matches(&runs, |t| t.starts_with("GS20") || t.starts_with("GS86")),
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.88,
                evidence: vec!["BMW transmission controller identifier".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 2. Bosch TriCore / EDC17 / MED17 / MEVD17
    if runs_contains(&runs, "EDC17") || runs_contains(&runs, "MED17") || runs_contains(&runs, "MEVD17") {
        let fam = if runs_contains(&runs, "MED17") || runs_contains(&runs, "MEVD17") {
            "Bosch MED17"
        } else {
            "Bosch EDC17"
        };
        let cals = collect_token_matches(&runs, |t| t.starts_with("MEVD17"));
        let vag = collect_token_matches(&runs, |t| {
            t.len() >= 9
                && t.len() <= 12
                && t.chars().take(3).all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
                && (t.starts_with("03L") || t.starts_with("04L") || t.starts_with("8K") || t.starts_with("4G") || t.starts_with("06"))
        });
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Bosch".to_string(),
                family: fam.to_string(),
                variant: Some(format!("{} KiB TriCore", size / 1024)),
                cal_ids: cals,
                hw_numbers,
                sw_numbers,
                part_numbers: vag,
                confidence: 0.92,
                evidence: vec![format!("TriCore signature '{fam}'")],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 3. Bosch EDC15P / VM & EDC16 (require full 10-digit 0281 HW number, EDC15/EDC16 signature, or VAG EDC16 PN+Bosch SW)
    let has_0281_hw = hw_numbers.iter().any(|h| h.starts_with("0281"));
    let has_vag_edc16 = has_vag_edc16_pn_and_sw(&runs, &hw_numbers, &sw_numbers);
    if has_0281_hw || runs_contains(&runs, "EDC16") || runs_contains(&runs, "EDC15") || has_vag_edc16 {
        let has_v41 = size <= 0x10_0000
            && contains_bytes(rom, &[0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'V', b'4', b'.', b'1']);
        let fam = if has_v41 || runs_contains(&runs, "EDC15") || runs_contains(&runs, "038906019") {
            if size == 0x10_0000 { "Bosch EDC15VM+" } else { "Bosch EDC15P" }
        } else if runs_contains(&runs, "EDC16")
            || has_vag_edc16
            || contains_bytes(rom, &[0xFA, 0xDE, 0xCA, 0xFE, 0xCA, 0xFE, 0xAF, 0xFE])
        {
            match size {
                0x20_0000 => "Bosch EDC16U34",
                0x10_0000 => "Bosch EDC16U31",
                _ => "Bosch EDC16U1",
            }
        } else {
            if let Some(ext) = crate::ecu_families_ext::identify_extended_ecu_from_runs(rom, &runs) {
                return finalize_with_conflict_check(rom, &runs, ext);
            }
            "Bosch Diesel"
        };
        let vag = collect_token_matches(&runs, |t| {
            t.starts_with("038906") || t.starts_with("03G906") || t.starts_with("074906") || t.starts_with("8E0907")
        });
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Bosch".to_string(),
                family: fam.to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: Vec::new(),
                hw_numbers,
                sw_numbers,
                part_numbers: vag,
                confidence: 0.90,
                evidence: vec![format!("Bosch diesel HW/SW prefix & layout ({fam})")],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 4. Bosch ME7 / MED9 / Continental Simos / DQ250 / DQ381 (require full 10-char 0261 HW or explicit ME7./MED9)
    let has_0261_hw = hw_numbers.iter().any(|h| h.starts_with("0261"));
    if runs_contains(&runs, "ME7.") || runs_contains(&runs, "MED9") || has_0261_hw {
        if runs_contains(&runs, "ME7.9") || (!runs_contains(&runs, "ME7.") && !runs_contains(&runs, "MED9")) {
            if let Some(ext) = crate::ecu_families_ext::identify_extended_ecu_from_runs(rom, &runs) {
                return finalize_with_conflict_check(rom, &runs, ext);
            }
        }
        let fam = if runs_contains(&runs, "MED9") {
            "Bosch MED9"
        } else if runs_contains(&runs, "ME7.") {
            "Bosch ME7"
        } else {
            "Bosch Motronic Petrol"
        };
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Bosch".to_string(),
                family: fam.to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: Vec::new(),
                hw_numbers,
                sw_numbers,
                part_numbers: collect_token_matches(&runs, |t| t.contains("907551") || t.contains("906018") || t.contains("906032")),
                confidence: 0.87,
                evidence: vec![format!("Motronic string/HW signature ({fam})")],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if runs_contains(&runs, "SIMOS") || runs_contains(&runs, "DQ250") || runs_contains(&runs, "DQ381") {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Siemens / Continental".to_string(),
                family: if runs_contains(&runs, "DQ381") {
                    "VAG DQ381 TCU"
                } else if runs_contains(&runs, "DQ250") {
                    "VAG DQ250 DSG"
                } else {
                    "VAG Simos"
                }
                .to_string(),
                variant: None,
                cal_ids: Vec::new(),
                hw_numbers,
                sw_numbers,
                part_numbers: Vec::new(),
                confidence: 0.89,
                evidence: vec!["Simos/DSG ASCII signature".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 5. Suzuki Denso RH850 (isolate primary 32990-* from secondary 32920-* platform strings;
    // also detect Gen 3 RH850 32920-10L* dumps carrying RH850 BSW/vector layout without 32990- string)
    let suz_rh850_32920 = is_suzuki_rh850_32920_layout(rom, &runs);
    if runs_contains(&runs, "32990-") || runs_contains(&runs, "ECM-010L0") || suz_rh850_32920 {
        let mut parts = Vec::new();
        for raw in collect_token_matches(&runs, |t| t.starts_with("32990")) {
            let cleaned = clean_suzuki_part_token(&raw);
            if !parts.contains(&cleaned) {
                parts.push(cleaned);
            }
        }
        let mut secondary_parts = Vec::new();
        for raw in collect_token_matches(&runs, |t| t.starts_with("32920")) {
            let cleaned = clean_suzuki_part_token(&raw);
            if parts.is_empty() && suz_rh850_32920 {
                if !parts.contains(&cleaned) {
                    parts.push(cleaned);
                }
            } else if !secondary_parts.contains(&cleaned) {
                secondary_parts.push(cleaned);
            }
        }
        let cals = collect_token_matches(&runs, |t| t.starts_with("ECM-") || t == "5JCZSNC0" || t == "5JCZSJB0");
        let ev = if suz_rh850_32920 && !runs_contains(&runs, "32990-") {
            vec!["Suzuki Denso RH850 BSW_RH_CORE/RV850 + 0x10000 vector + 32920-10L*".to_string()]
        } else {
            vec!["Suzuki Denso RH850 primary 32990-xxx / ECM-010L0 identifier (32920-* isolated as secondary)".to_string()]
        };
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Denso".to_string(),
                family: "Suzuki Denso RH850".to_string(),
                variant: Some(format!("{} KiB (RH850)", size / 1024)),
                cal_ids: cals,
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: parts,
                confidence: 0.94,
                evidence: ev,
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: secondary_parts,
                conflicts: Vec::new(),
            },
        );
    }

    // 6. Denso SH705x / SH725xx (Subaru/Toyota/Honda/Yamaha/Mazda/Suzuki)
    if runs_contains(&runs, "32920-") || contains_bytes(rom, &[0x5A, 0xA5, 0xA5, 0x5A]) {
        let is_suzuki_sh = runs_contains(&runs, "32920-");
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Denso".to_string(),
                family: if is_suzuki_sh {
                    "Suzuki Denso SuperH"
                } else {
                    "Denso SuperH SH705x/SH725xx"
                }
                .to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: collect_token_matches(&runs, |t| (t.len() == 8 && t.starts_with("AZ")) || t.starts_with("A2Z")),
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: collect_token_matches(&runs, |t| {
                    t.starts_with("38770") || t.starts_with("22611") || t.starts_with("32920")
                }),
                confidence: 0.91,
                evidence: vec![if is_suzuki_sh {
                    "Suzuki Denso SH part identifier (32920-xxx)".to_string()
                } else {
                    "Denso checksum magic 0x5AA5A55A".to_string()
                }],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 7. Honda PGM-FI / Keihin (structural cal IDs like K61A601 / K64A208 / K64J108 + checksum/trailer OR 38770/KEIHIN)
    let keihin_cals = collect_honda_keihin_cal_ids(rom);
    let keihin_struct = !keihin_cals.is_empty() && is_honda_keihin_checksum_structure(rom);
    if keihin_struct || runs_contains(&runs, "38770") || runs_contains_word(&runs, "KEIHIN") {
        let mut evidence = Vec::new();
        if keihin_struct {
            evidence.push(format!(
                "Honda Keihin calibration ID {:?} + structural checksum/trailer match",
                keihin_cals
            ));
        }
        if runs_contains(&runs, "38770") || runs_contains_word(&runs, "KEIHIN") {
            evidence.push("Honda 38770-xxx / Keihin string".to_string());
        }
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "Keihin".to_string(),
                family: "Honda PGM-FI / Keihin".to_string(),
                variant: Some(format!("{} KiB", size / 1024)),
                cal_ids: keihin_cals,
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: collect_token_matches(&runs, |t| t.starts_with("38770")),
                confidence: if keihin_struct { 0.93 } else { 0.89 },
                evidence,
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    // 8. GM Delco P01/P59/E38/E92 (explicit "Delco" OR corroborated M68k reset vector + dual 0x4AFC + OS struct)
    if let Some((fam, os_id, ev)) = detect_gm_delco_p01_p59(rom) {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "GM / Delco".to_string(),
                family: fam.to_string(),
                variant: Some(format!("OS {os_id}")),
                cal_ids: vec![os_id],
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.92,
                evidence: vec![ev],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }
    if matches!(size, 0x80000 | 0x10_0000 | 0x20_0000 | 0x30_0000 | 0x40_0000)
        && runs_contains(&runs, "Delco")
    {
        return finalize_with_conflict_check(
            rom,
            &runs,
            EcuFingerprint {
                manufacturer: "GM / Delco".to_string(),
                family: match size {
                    0x80000 => "GM P01 (512K)",
                    0x10_0000 => "GM P59 (1M)",
                    0x20_0000 => "GM E38 (2M)",
                    0x30_0000 => "GM E39 (3M)",
                    _ => "GM E92 (4M)",
                }
                .to_string(),
                variant: None,
                cal_ids: Vec::new(),
                hw_numbers: Vec::new(),
                sw_numbers: Vec::new(),
                part_numbers: Vec::new(),
                confidence: 0.84,
                evidence: vec!["GM Delco marker + PCM flash size".to_string()],
                identity_status: EcuIdentityStatus::Confirmed,
                secondary_part_numbers: Vec::new(),
                conflicts: Vec::new(),
            },
        );
    }

    if let Some(ext) = crate::ecu_families_ext::identify_extended_ecu_from_runs(rom, &runs) {
        return finalize_with_conflict_check(rom, &runs, ext);
    }

    let arch_report = crate::mcu_arch::detect_mcu_arch(rom);
    let mut evidence = Vec::new();
    let variant = if arch_report.arch != crate::mcu_arch::McuArch::Unknown
        && arch_report.confidence >= 0.45
        && arch_report.reference_count >= 8
    {
        evidence.push(format!(
            "MCU ISA opcode/xref hint: {:?} ({} refs, {} insns)",
            arch_report.arch, arch_report.reference_count, arch_report.instruction_count
        ));
        Some(format!("{} KiB ({:?})", size / 1024, arch_report.arch))
    } else {
        Some(format!("{} KiB", size / 1024))
    };

    EcuFingerprint {
        manufacturer: "Unknown".to_string(),
        family: "Unclassified Binary".to_string(),
        variant,
        cal_ids: Vec::new(),
        hw_numbers,
        sw_numbers,
        part_numbers: Vec::new(),
        confidence: 0.10,
        evidence,
        identity_status: EcuIdentityStatus::Unknown,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    }
}
