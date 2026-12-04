//! Extended OEM ECU family signature extractors across Bosch, Siemens/Continental,
//! Magneti Marelli, Delphi/Delco, Denso, and Hitachi binaries.
//!
//! Signature heuristics studied from `openremap-core` (`openremap/core/manufacturers/*`),
//! licensed under the MIT License (Copyright (c) 2026 v-arapidis).
//! Implemented as pure read-only byte-slice pattern scanners with bounds safety.

use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};

#[derive(Debug, Clone, Copy)]
struct FamilyPatternRule {
    manufacturer: &'static str,
    family: &'static str,
    variant: &'static str,
    markers: &'static [&'static str],
    confidence: f32,
}

const EXTENDED_RULES: &[FamilyPatternRule] = &[
    // Bosch legacy & modern families
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "ME7.9.10 / ME7.9",
        variant: "ST10F275 CAN",
        markers: &["ME7.9.10", "ME7.9", "0261S04", "0261S05"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "EDC17 / MED17",
        variant: "Infineon TriCore TC17xx",
        markers: &["EDC17", "MED17", "MEVD17", "ME17", "0281016", "0281017", "0281018", "0261S06", "0261S07"],
        confidence: 0.92,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "EDC16 / MED9 / ME9",
        variant: "MPC55x / MPC56x",
        markers: &["EDC16", "MED9", "ME9", "0281011", "0281012", "0281013", "0281014", "0261S02"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "EDC15 / MSA15 / EDC3.x",
        variant: "C167 / Dual PLCC",
        markers: &["EDC15", "MSA15", "EDC1.3", "EDC3", "0281001", "0281010"],
        confidence: 0.87,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "M1.5.5 / M1.55 Hybrid",
        variant: "C167 Hybrid Flash",
        markers: &["M1.5.5", "M1.55", "0261204", "0261206"],
        confidence: 0.86,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "M5.x / M3.8x Motronic",
        variant: "C16x / 80C517",
        markers: &["M3.8.2", "M3.8.3", "M5.2", "M5.4", "M5.9", "M5.92", "0261203"],
        confidence: 0.85,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "M3.x / MP3.2 / MP7.2",
        variant: "80C517 / C16x",
        markers: &["MP3.2", "MP7.2", "MP7.0", "M3.1", "M3.2", "M3.3"],
        confidence: 0.84,
    },
    FamilyPatternRule {
        manufacturer: "Bosch",
        family: "M2.x / M1.x / Mono / LH-Jetronic",
        variant: "8051 / MCS-51 Legacy EPROM",
        markers: &["M2.10", "M2.7", "M1.7", "M1.3", "MP9.0", "MONO-MOTRONIC", "LH2.4", "LH2.2", "ML4.1"],
        confidence: 0.83,
    },
    // Siemens / Continental families
    FamilyPatternRule {
        manufacturer: "Siemens VDO",
        family: "EMS2000",
        variant: "C167 (Mini R50/R53)",
        markers: &["EMS2K", "EMS2000", "S118012", "S118098"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Siemens VDO",
        family: "PPD1.x",
        variant: "MPC56x Piezo TDI",
        markers: &["PPD1.", "5WP455", "5WP456"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Siemens",
        family: "SID803 / SID803A",
        variant: "MPC555 Common Rail",
        markers: &["SID803", "5WS402", "5WS403"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Siemens",
        family: "SID801 / SID801A / SID804",
        variant: "C167 Common Rail",
        markers: &["SID801", "SID804", "5WS400", "5WS401"],
        confidence: 0.88,
    },
    FamilyPatternRule {
        manufacturer: "Siemens",
        family: "Simtec56",
        variant: "29F010 / Opel Multi-point",
        markers: &["SIMTEC56", "SIMTEC 56", "5WK907", "5WK905"],
        confidence: 0.88,
    },
    FamilyPatternRule {
        manufacturer: "Siemens / Continental",
        family: "Simos (3/7/PCR2.1)",
        variant: "C167 / TriCore VAG",
        markers: &["SIMOS", "PCR2.1", "06A906033", "03L906023"],
        confidence: 0.86,
    },
    // Magneti Marelli
    FamilyPatternRule {
        manufacturer: "Magneti Marelli",
        family: "MJD 6JF / 6F3",
        variant: "MPC555 / MPC563 Multijet",
        markers: &["MJD6JF", "MJD 6JF", "MJD6F3", "551958", "551866"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Magneti Marelli",
        family: "IAW 1AP / 1AV / 8P",
        variant: "TMS374 / M68HC11",
        markers: &["IAW 1AP", "IAW1AP", "IAW 1AV", "IAW1AV", "IAW 8P", "IAW8P"],
        confidence: 0.88,
    },
    FamilyPatternRule {
        manufacturer: "Magneti Marelli",
        family: "IAW 4LV / 4MV / 4TV",
        variant: "M68K 68332",
        markers: &["IAW4LV", "IAW 4LV", "IAW4MV", "IAW 4MV", "036906034"],
        confidence: 0.90,
    },
    // Delphi / Delco
    FamilyPatternRule {
        manufacturer: "Delphi / Delco",
        family: "Multec S",
        variant: "HSFI / Opel Z14XE-Z16XE",
        markers: &["MULTEC S", "MULTEC-S", "MULTEC HSFI", "12214869", "09353489"],
        confidence: 0.89,
    },
    FamilyPatternRule {
        manufacturer: "Delphi / Delco",
        family: "Multec",
        variant: "68HC11 / Legacy GM",
        markers: &["MULTEC", "DELCO0100", "DELCO0"],
        confidence: 0.85,
    },
    // Denso & Hitachi
    FamilyPatternRule {
        manufacturer: "Denso",
        family: "68HC16Y5 (16-bit Legacy)",
        variant: "Motorola 68HC16",
        markers: &["279700-", "179700-", "HC16Y5"],
        confidence: 0.88,
    },
    FamilyPatternRule {
        manufacturer: "Denso",
        family: "SH7058 / SH7055",
        variant: "Renesas SuperH BE32",
        markers: &["SH7058", "SH7055", "275800-", "175822-", "275700-"],
        confidence: 0.90,
    },
    FamilyPatternRule {
        manufacturer: "Hitachi",
        family: "SH72546 / SH7058 (BED/DEA)",
        variant: "Renesas SuperH",
        markers: &["SH72546", "DEA030-", "DEA040-", "MEC10", "MEC35", "23710-"],
        confidence: 0.90,
    },
];

fn collect_ascii_part_numbers_from_runs(runs: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut hw = Vec::new();
    let mut sw = Vec::new();
    let mut pn = Vec::new();

    for r in runs {
        for tok in r.split(|c: char| !(0x21..=0x7E).contains(&(c as u32))) {
            classify_extracted_token(tok, &mut hw, &mut sw, &mut pn);
        }
    }
    (hw, sw, pn)
}

fn collect_u16_swapped_ascii_runs(rom: &[u8], min_len: usize, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for pair in rom.as_chunks::<2>().0 {
        for b in [pair[1], pair[0]] {
            if (0x20..=0x7E).contains(&b) {
                cur.push(b);
            } else {
                if cur.len() >= min_len {
                    out.push(String::from_utf8_lossy(&cur).into_owned());
                    if out.len() >= limit {
                        return out;
                    }
                }
                cur.clear();
            }
        }
    }
    if cur.len() >= min_len && out.len() < limit {
        out.push(String::from_utf8_lossy(&cur).into_owned());
    }
    out
}

fn classify_extracted_token(
    raw: &str,
    hw: &mut Vec<String>,
    sw: &mut Vec<String>,
    pn: &mut Vec<String>,
) {
    let tok = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '.');
    if tok.len() < 6 || tok.len() > 24 || !tok.chars().any(|c| c.is_ascii_digit()) {
        return;
    }
    let up = tok.to_ascii_uppercase();
    if up.starts_with("0261")
        || up.starts_with("0281")
        || up.starts_with("5WP")
        || up.starts_with("5WS")
        || up.starts_with("5WK")
        || up.starts_with("S118")
        || up.starts_with("DEA")
        || up.starts_with("2758")
        || up.starts_with("2797")
    {
        if !hw.contains(&up) && hw.len() < 4 {
            hw.push(up);
        }
    } else if up.starts_with("1037") || up.starts_with("1039") {
        if !sw.contains(&up) && sw.len() < 4 {
            sw.push(up);
        }
    } else if (up.starts_with("036")
        || up.starts_with("03G906")
        || up.starts_with("06A")
        || up.starts_with("03L")
        || up.starts_with("23710")
        || up.starts_with("5519")
        || up.starts_with("1221"))
        && !pn.contains(&up)
        && pn.len() < 4
    {
        pn.push(up);
    }
}

fn matches_extended_marker(run_upper: &str, marker_upper: &str) -> bool {
    if marker_upper.is_empty() || run_upper.len() < marker_upper.len() {
        return false;
    }
    let bytes = run_upper.as_bytes();
    let enforce_end = marker_upper.len() <= 5 || marker_upper.contains('.');
    let mut from = 0usize;
    while let Some(rel) = run_upper[from..].find(marker_upper) {
        let start = from + rel;
        let end = start + marker_upper.len();
        let start_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let end_ok = !enforce_end || end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if start_ok && end_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

/// Identifies extended ECU families reusing pre-extracted ASCII runs from [`crate::ecu_fingerprint`]
/// to avoid redundant full-ROM byte scans.
pub fn identify_extended_ecu_from_runs(rom: &[u8], runs: &[String]) -> Option<EcuFingerprint> {
    if rom.len() < 64 {
        return None;
    }

    let upper_runs: Vec<String> = runs.iter().map(|r| r.to_ascii_uppercase()).collect();
    for rule in EXTENDED_RULES {
        for &marker in rule.markers {
            let needle_up = marker.to_ascii_uppercase();
            if upper_runs.iter().any(|u| matches_extended_marker(u, &needle_up)) {
                let (hw, sw, pn) = collect_ascii_part_numbers_from_runs(runs);
                return Some(EcuFingerprint {
                    manufacturer: rule.manufacturer.to_string(),
                    family: rule.family.to_string(),
                    variant: Some(rule.variant.to_string()),
                    cal_ids: Vec::new(),
                    hw_numbers: hw,
                    sw_numbers: sw,
                    part_numbers: pn,
                    confidence: rule.confidence,
                    evidence: vec![format!("Matched extended ASCII signature '{marker}'")],
                    identity_status: EcuIdentityStatus::Confirmed,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                });
            }
        }
    }

    // Special single-pass check: M68K 16-bit byte-swapped Marelli IAW 4LV / 4MV binaries (<= 1 MiB).
    if rom.len() <= 1024 * 1024 {
        let swapped_runs = collect_u16_swapped_ascii_runs(rom, 6, 262_144);
        let swapped_upper: Vec<String> = swapped_runs
            .iter()
            .map(|r| r.to_ascii_uppercase())
            .collect();
        for swapped_marker in ["IAW4LV", "IAW 4LV", "IAW4MV", "036906034"] {
            if swapped_upper.iter().any(|u| matches_extended_marker(u, swapped_marker)) {
                let (hw, sw, pn) = collect_ascii_part_numbers_from_runs(&swapped_runs);
                return Some(EcuFingerprint {
                    manufacturer: "Magneti Marelli".to_string(),
                    family: "IAW 4LV / 4MV / 4TV".to_string(),
                    variant: Some("M68K 68332 (u16 byte-swapped)".to_string()),
                    cal_ids: Vec::new(),
                    hw_numbers: hw,
                    sw_numbers: sw,
                    part_numbers: pn,
                    confidence: 0.89,
                    evidence: vec![format!(
                        "Matched byte-swapped M68K signature '{swapped_marker}'"
                    )],
                    identity_status: EcuIdentityStatus::Confirmed,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                });
            }
        }
    }

    None
}

/// Identifies extended ECU families beyond the built-in fast table, including
/// 16-bit byte-swapped Magneti Marelli M68K flash dumps.
pub fn identify_extended_ecu_family(rom: &[u8]) -> Option<EcuFingerprint> {
    if rom.len() < 64 {
        return None;
    }
    let mut runs = Vec::new();
    let mut cur = Vec::new();
    for &b in rom {
        if (0x20..=0x7E).contains(&b) {
            cur.push(b);
        } else {
            if cur.len() >= 4 {
                runs.push(String::from_utf8_lossy(&cur).into_owned());
                if runs.len() >= 262_144 {
                    break;
                }
            }
            cur.clear();
        }
    }
    if cur.len() >= 4 && runs.len() < 262_144 {
        runs.push(String::from_utf8_lossy(&cur).into_owned());
    }
    identify_extended_ecu_from_runs(rom, &runs)
}
