//! Does a definition actually describe the ROM it was paired with?
//!
//! ## Why this exists
//!
//! Blind-scan recall is measured against a definition file. If the definition
//! describes a **different** ROM, the measurement is meaningless — and that is
//! not hypothetical.
//!
//! Measured on `CBR250RR-38770-K64-ND1_BIN.bin`: the ROM's identity string is
//! **`K64J108`**, while the paired XDF is titled `38770-K64-ND1`. That XDF also
//! declares 41 of its 52 tables as 35 rows, yet the ROM's axis at that address
//! has only **24** breakpoints and drops from 5534 to 645 where a 35-point axis
//! would have to continue. The definition and the binary do not match.
//!
//! A mismatch like that silently depresses every recall number computed from it.
//! This module makes the check explicit so callers can exclude or flag such
//! pairs instead of blaming the detector.

/// A part-number-like token found in a ROM or a definition name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IdentityToken {
    /// Byte offset in the ROM, or `0` when the token came from a filename.
    pub offset: usize,
    /// The normalised token, upper-case, separators removed.
    pub token: String,
    /// True when the source string ended with a wildcard (`*`), e.g. `32990-48L2*`.
    #[serde(default)]
    pub is_wildcard: bool,
}

/// Fine-grained identity comparison status distinguishing confirmed variant,
/// explicit variant conflict, same-family unverified, and unknown identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityStatus {
    Confirmed,
    Conflict,
    FamilyMatchUnverified,
    Unknown,
}

/// Structured identity verification report emitted by [`compare_identity_detailed`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IdentityVerification {
    pub status: IdentityStatus,
    pub matched_token: Option<String>,
    pub rom_tokens: Vec<String>,
    pub definition_tokens: Vec<String>,
    pub conflict_detail: Option<String>,
    pub reason: String,
}

/// Minimum length for an ASCII run to be considered a part-number candidate.
///
/// Real ECU part numbers are at least 6 characters (`K64J108`, `8D0907551M`).
const MIN_TOKEN_LEN: usize = 6;

/// Normalises a token for comparison: upper-case, keep only alphanumerics.
///
/// Separators differ between a filename (`38770-K64-ND1`) and the bytes inside a
/// ROM (`K64J108`), so they must not affect the comparison.
pub fn normalise(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn trim_separators(run: &str) -> &str {
    run.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '*')
}

fn strip_wildcard_tail(run: &str) -> (&str, bool) {
    if let Some((prefix, _)) = run.split_once('*') {
        (trim_separators(prefix), true)
    } else {
        (trim_separators(run), false)
    }
}

fn looks_like_part_number(run: &str) -> bool {
    let t = trim_separators(run);
    if t.len() < MIN_TOKEN_LEN {
        return false;
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.')
    {
        return false;
    }
    let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
    let letters = t.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let alnum = t.chars().filter(|c| c.is_ascii_alphanumeric()).count();
    if digits + letters != alnum {
        return false;
    }
    let ratio = digits as f64 / (digits + letters) as f64;
    (0.15..=0.92).contains(&ratio) && letters <= 12
}

/// Extracts part-number-like ASCII runs from a ROM, preserving Suzuki wildcard suffixes (`32990-48L2*`)
/// and isolating secondary `32920*` platform strings whenever primary `32990*` tokens exist.
pub fn extract_rom_tokens(rom: &[u8]) -> Vec<IdentityToken> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut cur = String::new();
    let mut push_run = |off: usize, raw: &str| {
        let (clean, wild) = strip_wildcard_tail(raw);
        if looks_like_part_number(clean) {
            let norm = normalise(clean);
            if norm.len() >= MIN_TOKEN_LEN {
                out.push(IdentityToken {
                    offset: off,
                    token: norm,
                    is_wildcard: wild,
                });
            }
        }
    };
    for (i, &b) in rom.iter().enumerate() {
        let printable = (0x20..=0x7E).contains(&b);
        if printable {
            if cur.is_empty() {
                start = i;
            }
            cur.push(b as char);
        } else {
            if !cur.is_empty() {
                push_run(start, &cur);
                cur.clear();
            }
        }
    }
    if !cur.is_empty() {
        push_run(start, &cur);
    }

    // Real Suzuki RH850 ROMs (32990-48Lxx) embed secondary 32920-* platform strings
    // (including mismatched 32920-48L2 inside 32990-48L30.bin). Isolate 32920* away when
    // authoritative 32990* tokens are present so they never cause cross-variant collisions.
    if out.iter().any(|t| t.token.starts_with("32990")) {
        out.retain(|t| !t.token.starts_with("32920"));
    }
    out
}

fn push_unique_def_token(out: &mut Vec<IdentityToken>, token: String) {
    if token.len() >= MIN_TOKEN_LEN && !out.iter().any(|t| t.token == token) {
        out.push(IdentityToken {
            offset: 0,
            token,
            is_wildcard: false,
        });
    }
}

/// Extracts comparison tokens from a definition's filename and title.
pub fn extract_definition_tokens(filename: &str, title: &str) -> Vec<IdentityToken> {
    let mut out = Vec::new();
    let stem = filename.rsplit_once('.').map(|(a, _)| a).unwrap_or(filename);
    for source in [stem, title] {
        let whole = normalise(source);
        let has_letter = whole.chars().any(|c| c.is_ascii_alphabetic());
        let has_digit = whole.chars().any(|c| c.is_ascii_digit());
        if whole.len() >= MIN_TOKEN_LEN && has_letter && has_digit {
            push_unique_def_token(&mut out, whole);
        }

        // Preserve hyphenated OEM part numbers cleanly (e.g., `32990-48L10-US`, `38770-K64-N04`).
        for compound in source.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_') {
            let trimmed = trim_separators(compound);
            if looks_like_part_number(trimmed) {
                push_unique_def_token(&mut out, normalise(trimmed));
            }
            // Extract Honda 38770-XXX-YYY sub-part even when surrounded by prefix/author labels
            // like `CBR250RR-38770-K64-N04-KELVIN_VALENCIO`.
            let up = trimmed.to_ascii_uppercase();
            if let Some(idx) = up.find("38770-") {
                let tail = &up[idx..];
                let segs: Vec<&str> = tail.split(|c| c == '-' || c == '_').take(3).collect();
                if segs.len() == 3 && !segs[1].is_empty() && !segs[2].is_empty() {
                    let honda_pn = normalise(&format!("{}{}{}", segs[0], segs[1], segs[2]));
                    if honda_pn.len() >= 10 {
                        push_unique_def_token(&mut out, honda_pn);
                    }
                }
            }
        }

        for piece in source.split(|c: char| !c.is_ascii_alphanumeric()) {
            let digits = piece.chars().filter(|c| c.is_ascii_digit()).count();
            if digits >= 2 && looks_like_part_number(piece) {
                push_unique_def_token(&mut out, normalise(piece));
            }
        }
    }
    out
}

/// Result of comparing a ROM against a definition.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IdentityMatch {
    /// Exact or full-suffix/wildcard match with no variant conflict.
    Shared { token: String },
    /// Both sides produced tokens, none match.
    Mismatched { rom: Vec<String>, definition: Vec<String> },
    /// One side produced no tokens, so nothing can be concluded.
    Inconclusive,
}

impl IdentityMatch {
    /// True only when a confirmed shared token was found.
    pub fn is_confirmed(&self) -> bool {
        matches!(self, IdentityMatch::Shared { .. })
    }
}

fn strip_optional_region_suffix(def_norm: &str) -> &str {
    for suf in ["US", "EU", "JP", "UK", "AU", "CA"] {
        if def_norm.len() > 8 && def_norm.ends_with(suf) {
            return &def_norm[..def_norm.len() - suf.len()];
        }
    }
    def_norm
}

fn tokens_confirm_match(r: &IdentityToken, d: &IdentityToken) -> Option<String> {
    let rt = r.token.as_str();
    let dt = d.token.as_str();
    if rt.len() < MIN_TOKEN_LEN || dt.len() < MIN_TOKEN_LEN {
        return None;
    }
    // 1. Exact equality.
    if rt == dt {
        return Some(rt.to_string());
    }
    // 2. Wildcard prefix from ROM (e.g. `3299048L2*` -> matches `3299048L20EU` / `3299048L20`,
    //    NEVER `3299048L10US` or `3299048L00` or `3299048L30`).
    if r.is_wildcard && rt.len() >= 8 && dt.starts_with(rt) {
        return Some(rt.to_string());
    }
    // 3. Full suffix match (ROM stores suffix `K64J108` while XDF names `38770K64J108` or with region suffix).
    let dt_base = strip_optional_region_suffix(dt);
    if !r.is_wildcard && dt.ends_with(rt) {
        return Some(rt.to_string());
    }
    if !r.is_wildcard && dt_base.ends_with(rt) {
        return Some(rt.to_string());
    }
    // 4. Concatenated ROM identity slot contains full definition token intact (`5JCZSNC0`),
    //    or BMW MS4x prefixed token (`MS430069` -> `430069`) contained intact inside long slot.
    if rt.contains(dt) && !r.is_wildcard {
        return Some(dt.to_string());
    }
    if dt.starts_with("MS4") && dt.len() >= 8 {
        let core = &dt[2..];
        if core.len() >= MIN_TOKEN_LEN && core.chars().all(|c| c.is_ascii_digit()) && rt.contains(core) {
            return Some(core.to_string());
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OemIdKind {
    Suzuki32990 { variant: String },
    Suzuki5Jcz { code: String },
    Honda38770 { model: String, rev: String },
    HondaInternal { model: String, code: String },
    HondaShindengen { code: String },
    BoschHwSw { code: String },
    VagPart { code: String },
    BmwProgram { code: String },
    SubaruDenso { code: String },
}

fn classify_structured_oem_id(tok: &str) -> Option<OemIdKind> {
    if tok.starts_with("32990") && tok.len() >= 9 {
        return Some(OemIdKind::Suzuki32990 {
            variant: strip_optional_region_suffix(tok).to_string(),
        });
    }
    if tok.starts_with("5JCZ") && tok.len() >= 8 {
        return Some(OemIdKind::Suzuki5Jcz {
            code: tok[..8].to_string(),
        });
    }
    if let Some(rest) = tok.strip_prefix("38770") {
        if rest.len() >= 6
            && rest.as_bytes()[0].is_ascii_alphabetic()
            && rest[1..3].chars().all(|c| c.is_ascii_digit() || c.is_ascii_alphabetic())
        {
            return Some(OemIdKind::Honda38770 {
                model: rest[..3].to_string(),
                rev: rest[3..].chars().take(3).collect(),
            });
        }
    }
    const KEIHIN_MODELS: &[&str] = &[
        "MKH", "MKF", "MKN", "MJE", "MGZ", "MJW", "MGP", "MJC", "N1A", "MEL", "MEE", "MFL",
        "MFN", "MGJ", "MFJ", "MGM", "K64", "K61", "K26", "KYJ", "KYK", "KPP", "KWW", "K16",
        "KZL", "KVB", "KZV", "KYZ", "K03", "KN6",
    ];
    if tok.len() == 7
        && KEIHIN_MODELS.iter().any(|m| tok.starts_with(m))
        && tok[3..].chars().any(|c| c.is_ascii_digit())
    {
        return Some(OemIdKind::HondaInternal {
            model: tok[..3].to_string(),
            code: tok.to_string(),
        });
    }
    if (tok.starts_with("SH850") || tok.starts_with("DH850") || tok.starts_with("SV850"))
        && tok.len() >= 8
    {
        return Some(OemIdKind::HondaShindengen {
            code: tok.to_string(),
        });
    }
    if tok.len() == 10
        && (tok.starts_with("0261")
            || tok.starts_with("0281")
            || tok.starts_with("1037")
            || tok.starts_with("1039")
            || tok.starts_with("10SW"))
        && tok.chars().filter(|c| c.is_ascii_digit()).count() >= 8
    {
        return Some(OemIdKind::BoschHwSw {
            code: tok.to_string(),
        });
    }
    if (9..=12).contains(&tok.len())
        && ["03L", "04L", "06A", "036", "038", "03G", "074", "8E0", "8K0", "8S0", "4G0"]
            .iter()
            .any(|p| tok.starts_with(p))
        && tok[3..9].chars().all(|c| c.is_ascii_digit())
    {
        return Some(OemIdKind::VagPart {
            code: tok.to_string(),
        });
    }
    if (tok.len() == 14 && tok.starts_with("0000") && tok.chars().all(|c| c.is_ascii_hexdigit()))
        || (tok.len() >= 6 && tok.len() <= 8 && (tok.starts_with("MS4") || tok.starts_with("4300")) && tok.chars().filter(|c| c.is_ascii_digit()).count() >= 4)
    {
        return Some(OemIdKind::BmwProgram {
            code: tok.to_string(),
        });
    }
    if tok.len() == 8
        && (tok.starts_with("A2Z") || tok.starts_with("A2W"))
        && tok.chars().any(|c| c.is_ascii_digit())
    {
        return Some(OemIdKind::SubaruDenso {
            code: tok.to_string(),
        });
    }
    None
}

fn collect_structured_ids(tokens: &[IdentityToken]) -> Vec<OemIdKind> {
    let mut kinds = Vec::new();
    for t in tokens {
        if let Some(k) = classify_structured_oem_id(&t.token) {
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
    }
    kinds
}

/// Compares ROM identity against definition filename & title, cleanly distinguishing
/// `Confirmed`, `Conflict`, `FamilyMatchUnverified`, and `Unknown`.
pub fn compare_identity_detailed(rom: &[u8], filename: &str, title: &str) -> IdentityVerification {
    let rom_tokens = extract_rom_tokens(rom);
    let def_tokens = extract_definition_tokens(filename, title);
    let rom_list: Vec<String> = rom_tokens.iter().map(|t| t.token.clone()).collect();
    let def_list: Vec<String> = def_tokens.iter().map(|t| t.token.clone()).collect();

    if rom_tokens.is_empty() || def_tokens.is_empty() {
        return IdentityVerification {
            status: IdentityStatus::Unknown,
            matched_token: None,
            rom_tokens: rom_list,
            definition_tokens: def_list,
            conflict_detail: None,
            reason: "ROM or definition did not expose comparable ECU part tokens".to_string(),
        };
    }

    for r in &rom_tokens {
        for d in &def_tokens {
            if let Some(tok) = tokens_confirm_match(r, d) {
                return IdentityVerification {
                    status: IdentityStatus::Confirmed,
                    matched_token: Some(tok.clone()),
                    rom_tokens: rom_list,
                    definition_tokens: def_list,
                    conflict_detail: None,
                    reason: format!("Confirmed ECU/variant token match ({tok})"),
                };
            }
        }
    }

    let rom_struct = collect_structured_ids(&rom_tokens);
    let def_struct = collect_structured_ids(&def_tokens);
    if rom_struct.is_empty() || def_struct.is_empty() {
        return IdentityVerification {
            status: IdentityStatus::Unknown,
            matched_token: None,
            rom_tokens: rom_list,
            definition_tokens: def_list,
            conflict_detail: None,
            reason: "Definition or ROM uses non-OEM descriptive labels; identity unverified"
                .to_string(),
        };
    }

    // Honda Keihin ROMs frequently embed an internal 7-char calibration ID (e.g. `K64A209`)
    // while XDF definitions carry the external Honda sticker P/N (`38770-K64-N04`). When the
    // 3-char Honda model code (`K64`) matches and no contradicting `38770` or internal code is
    // present, report `FamilyMatchUnverified` so structural table/axis verification resolves
    // exact sub-variants (`N01` vs `N04`) without false-rejecting `N04` on `N04`.
    let honda_same_model_cross_scheme = rom_struct.iter().any(|r| {
        matches!(r, OemIdKind::HondaInternal { model: rm, .. }
            if def_struct.iter().any(|d| matches!(d, OemIdKind::Honda38770 { model: dm, .. } if dm == rm)))
    }) && !rom_struct.iter().any(|r| matches!(r, OemIdKind::Honda38770 { .. }))
        && !def_struct.iter().any(|d| matches!(d, OemIdKind::HondaInternal { .. }));

    if honda_same_model_cross_scheme {
        return IdentityVerification {
            status: IdentityStatus::FamilyMatchUnverified,
            matched_token: None,
            rom_tokens: rom_list,
            definition_tokens: def_list,
            conflict_detail: None,
            reason: "Honda model family matches internal ROM code, awaiting content/axis verification for exact variant".to_string(),
        };
    }

    let detail = format!("ROM {:?} conflicts with definition {:?}", rom_struct, def_struct);
    IdentityVerification {
        status: IdentityStatus::Conflict,
        matched_token: None,
        rom_tokens: rom_list,
        definition_tokens: def_list,
        conflict_detail: Some(detail.clone()),
        reason: detail,
    }
}

/// Compares ROM identity tokens against definition tokens.
///
/// Matches exact tokens, full suffix tokens (`K64J108` within `38770-K64-J108`),
/// and Suzuki wildcard prefixes (`32990-48L2*`), rejecting prefix collisions
/// such as matching `32990-48L2*` against `32990-48L10-US`.
pub fn compare_identity(rom: &[u8], filename: &str, title: &str) -> IdentityMatch {
    let rom_tokens = extract_rom_tokens(rom);
    let def_tokens = extract_definition_tokens(filename, title);

    if rom_tokens.is_empty() || def_tokens.is_empty() {
        return IdentityMatch::Inconclusive;
    }

    for r in &rom_tokens {
        for d in &def_tokens {
            if let Some(tok) = tokens_confirm_match(r, d) {
                return IdentityMatch::Shared { token: tok };
            }
        }
    }

    IdentityMatch::Mismatched {
        rom: rom_tokens.into_iter().map(|t| t.token).collect(),
        definition: def_tokens.into_iter().map(|t| t.token).collect(),
    }
}
