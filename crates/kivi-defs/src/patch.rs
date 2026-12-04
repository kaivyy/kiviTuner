//! Safe ROM binary patch inspection and application for `<XDFPATCH>` entries.

use serde::{Deserialize, Serialize};

use crate::model::{Definitions, PatchDef, PatchEntryOp};

/// State of a multi-entry binary patch relative to a ROM image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchStatus {
    Original,
    Applied,
    Conflict { entry_index: usize, address: usize },
    OutOfBounds { entry_index: usize, address: usize },
}

/// Policy requirement tier for declared definition byte signatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureRequirement {
    Required,
    OptionalAdvisory,
    #[default]
    Absent,
    UnsupportedOrUnrecognized,
}

/// Evaluation outcome for declared definition byte signatures against ROM bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureEvaluation {
    Matched,
    Failed,
    NotEvaluated,
    #[default]
    NotApplicable,
}

/// Summary of checking `<XDFPATCH>` Default Def Signatures against a binary ROM image.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureMatchResult {
    pub has_signatures: bool,
    pub matched: bool,
    pub matched_patch_names: Vec<String>,
    #[serde(default)]
    pub requirement: SignatureRequirement,
    #[serde(default)]
    pub evaluation: SignatureEvaluation,
    #[serde(default)]
    pub unsupported_reasons: Vec<String>,
}

fn entry_is_applied(slice: &[u8], patch_data: &[u8], base_data: &[u8], op: PatchEntryOp) -> bool {
    if patch_data.is_empty() || slice.len() != patch_data.len() {
        return false;
    }
    match op {
        PatchEntryOp::Overwrite => slice == patch_data,
        PatchEntryOp::Lor => {
            if base_data.len() == patch_data.len() && base_data != patch_data {
                slice
                    .iter()
                    .zip(base_data.iter().zip(patch_data.iter()))
                    .all(|(&cur, (&base, &pat))| cur == (base | pat))
            } else {
                slice
                    .iter()
                    .zip(patch_data.iter())
                    .all(|(&cur, &pat)| (cur & pat) == pat)
            }
        }
        PatchEntryOp::Land => {
            if base_data.len() == patch_data.len() && base_data != patch_data {
                slice
                    .iter()
                    .zip(base_data.iter().zip(patch_data.iter()))
                    .all(|(&cur, (&base, &pat))| cur == (base & pat))
            } else {
                slice
                    .iter()
                    .zip(patch_data.iter())
                    .all(|(&cur, &pat)| (cur & !pat) == 0)
            }
        }
        PatchEntryOp::Lxor => {
            if base_data.len() == patch_data.len() && base_data != patch_data {
                slice
                    .iter()
                    .zip(base_data.iter().zip(patch_data.iter()))
                    .all(|(&cur, (&base, &pat))| cur == (base ^ pat))
            } else {
                false
            }
        }
        PatchEntryOp::Lclr => {
            if base_data.len() == patch_data.len() && base_data != patch_data {
                slice
                    .iter()
                    .zip(base_data.iter().zip(patch_data.iter()))
                    .all(|(&cur, (&base, &pat))| cur == (base & !pat))
            } else {
                slice
                    .iter()
                    .zip(patch_data.iter())
                    .all(|(&cur, &pat)| (cur & pat) == 0)
            }
        }
    }
}

/// Inspects whether `patch` is pristine (`Original`), `Applied`, out-of-bounds, or in `Conflict`.
pub fn inspect_patch_status(rom: &[u8], patch: &PatchDef) -> PatchStatus {
    if patch.entries.is_empty() {
        return PatchStatus::Original;
    }

    for (idx, entry) in patch.entries.iter().enumerate() {
        let patch_end = entry.address.checked_add(entry.patch_data.len());
        let base_end = entry.address.checked_add(entry.base_data.len());
        if patch_end.is_none_or(|e| e > rom.len()) || base_end.is_none_or(|e| e > rom.len()) {
            return PatchStatus::OutOfBounds {
                entry_index: idx,
                address: entry.address,
            };
        }
    }

    let all_applied = patch.entries.iter().all(|e| {
        !e.patch_data.is_empty()
            && entry_is_applied(
                &rom[e.address..e.address + e.patch_data.len()],
                &e.patch_data,
                &e.base_data,
                e.op,
            )
    });
    if all_applied {
        return PatchStatus::Applied;
    }

    for (idx, entry) in patch.entries.iter().enumerate() {
        if !entry.base_data.is_empty()
            && rom[entry.address..entry.address + entry.base_data.len()] != entry.base_data[..]
        {
            return PatchStatus::Conflict {
                entry_index: idx,
                address: entry.address,
            };
        }
    }

    PatchStatus::Original
}

/// Applies (`revert = false`) or reverts (`revert = true`) `patch` onto a copy of `rom`
/// after verifying read-only guards and byte expectations cleanly.
pub fn apply_patch_safe(rom: &[u8], patch: &PatchDef, revert: bool) -> Result<Vec<u8>, String> {
    if patch.read_only {
        return Err(format!("Patch '{}' is marked Read Only", patch.name));
    }
    if patch.entries.is_empty() {
        return Err(format!("Patch '{}' has no patch entries", patch.name));
    }

    let status = inspect_patch_status(rom, patch);
    match status {
        PatchStatus::OutOfBounds {
            entry_index,
            address,
        } => {
            return Err(format!(
                "Patch '{}' entry #{entry_index} at 0x{address:X} exceeds ROM length 0x{:X}",
                patch.name,
                rom.len()
            ));
        }
        PatchStatus::Conflict {
            entry_index,
            address,
        } => {
            return Err(format!(
                "Patch '{}' entry #{entry_index} at 0x{address:X} does not match expected stock or patched bytes",
                patch.name
            ));
        }
        PatchStatus::Applied if !revert => return Ok(rom.to_vec()),
        PatchStatus::Original if revert => {
            if patch.entries.iter().any(|e| e.base_data.is_empty()) {
                return Err(format!(
                    "Patch '{}' cannot be reverted because stock base_data is missing",
                    patch.name
                ));
            }
            return Ok(rom.to_vec());
        }
        _ => {}
    }

    let mut out = rom.to_vec();
    if revert {
        for (idx, entry) in patch.entries.iter().enumerate() {
            if entry.base_data.is_empty() {
                return Err(format!(
                    "Patch '{}' entry #{idx} has no stock base_data to revert",
                    patch.name
                ));
            }
            out[entry.address..entry.address + entry.base_data.len()]
                .copy_from_slice(&entry.base_data);
        }
    } else {
        for entry in &patch.entries {
            let dst = &mut out[entry.address..entry.address + entry.patch_data.len()];
            match entry.op {
                PatchEntryOp::Overwrite => dst.copy_from_slice(&entry.patch_data),
                PatchEntryOp::Lor => {
                    for (d, &p) in dst.iter_mut().zip(entry.patch_data.iter()) {
                        *d |= p;
                    }
                }
                PatchEntryOp::Land => {
                    for (d, &p) in dst.iter_mut().zip(entry.patch_data.iter()) {
                        *d &= p;
                    }
                }
                PatchEntryOp::Lxor => {
                    for (d, &p) in dst.iter_mut().zip(entry.patch_data.iter()) {
                        *d ^= p;
                    }
                }
                PatchEntryOp::Lclr => {
                    for (d, &p) in dst.iter_mut().zip(entry.patch_data.iter()) {
                        *d &= !p;
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Checks whether a ROM matches any `Default Def Signature` patch in `defs` using explicit
/// `advisory_mode` vs default Phase 1D.1 `Required` enforcement, isolating malformed or bitwise
/// signature patches into `(UnsupportedOrUnrecognized, NotEvaluated)`.
pub fn match_default_def_signatures_with_policy(
    rom: &[u8],
    defs: &Definitions,
    advisory_mode: bool,
) -> SignatureMatchResult {
    let all_default_sigs: Vec<&PatchDef> = defs
        .patches
        .iter()
        .filter(|p| p.is_default_signature)
        .collect();
    if all_default_sigs.is_empty() {
        return SignatureMatchResult::default();
    }

    let mut unsupported_reasons = Vec::new();
    let mut evaluable: Vec<&PatchDef> = Vec::new();
    for patch in &all_default_sigs {
        if patch.entries.is_empty() {
            unsupported_reasons.push(format!(
                "Default Def Signature patch '{}' has 0 entries",
                patch.name
            ));
            continue;
        }
        let has_empty_or_bitwise = patch
            .entries
            .iter()
            .any(|e| e.patch_data.is_empty() || e.op != PatchEntryOp::Overwrite);
        if has_empty_or_bitwise {
            unsupported_reasons.push(format!(
                "Default Def Signature patch '{}' uses empty data or non-Overwrite bitwise op",
                patch.name
            ));
            continue;
        }
        evaluable.push(patch);
    }

    if evaluable.is_empty() {
        return SignatureMatchResult {
            has_signatures: false,
            matched: false,
            matched_patch_names: Vec::new(),
            requirement: SignatureRequirement::UnsupportedOrUnrecognized,
            evaluation: SignatureEvaluation::NotEvaluated,
            unsupported_reasons,
        };
    }

    let mut matched_names = Vec::new();
    for patch in &evaluable {
        let matches = patch.entries.iter().all(|e| {
            let Some(end) = e.address.checked_add(e.patch_data.len()) else {
                return false;
            };
            end <= rom.len() && rom[e.address..end] == e.patch_data[..]
        });
        if matches {
            matched_names.push(patch.name.clone());
        }
    }

    let matched = !matched_names.is_empty();
    SignatureMatchResult {
        has_signatures: true,
        matched,
        matched_patch_names: matched_names,
        requirement: if advisory_mode {
            SignatureRequirement::OptionalAdvisory
        } else {
            SignatureRequirement::Required
        },
        evaluation: if matched {
            SignatureEvaluation::Matched
        } else {
            SignatureEvaluation::Failed
        },
        unsupported_reasons,
    }
}

/// Checks whether a ROM matches any `Default Def Signature` patch in `defs` (default `Required` policy).
pub fn match_default_def_signatures(rom: &[u8], defs: &Definitions) -> SignatureMatchResult {
    match_default_def_signatures_with_policy(rom, defs, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PatchDef, PatchEntryDef, PatchEntryOp};

    #[test]
    fn patch_bitwise_ops_read_only_and_default_signature() {
        let mut rom = vec![0x00u8; 32];
        rom[4] = 0x10; // base 0b0001_0000
        rom[5] = 0xF0; // base 0b1111_0000
        rom[6] = 0x55; // base 0b0101_0101
        rom[7] = 0xFF; // base 0b1111_1111

        let patch = PatchDef {
            id: "p_bitwise".to_string(),
            name: "Bitwise Flags".to_string(),
            category: "Patches".to_string(),
            description: "Op 2..5 test".to_string(),
            entries: vec![
                PatchEntryDef {
                    name: "OR".to_string(),
                    address: 4,
                    patch_data: vec![0x03],
                    base_data: vec![0x10],
                    op: PatchEntryOp::Lor,
                },
                PatchEntryDef {
                    name: "AND".to_string(),
                    address: 5,
                    patch_data: vec![0x0F],
                    base_data: vec![0xF0],
                    op: PatchEntryOp::Land,
                },
                PatchEntryDef {
                    name: "XOR".to_string(),
                    address: 6,
                    patch_data: vec![0x0F],
                    base_data: vec![0x55],
                    op: PatchEntryOp::Lxor,
                },
                PatchEntryDef {
                    name: "CLR".to_string(),
                    address: 7,
                    patch_data: vec![0x0C],
                    base_data: vec![0xFF],
                    op: PatchEntryOp::Lclr,
                },
            ],
            ..Default::default()
        };

        assert_eq!(inspect_patch_status(&rom, &patch), PatchStatus::Original);
        let applied = apply_patch_safe(&rom, &patch, false).expect("apply bitwise patch");
        assert_eq!(applied[4], 0x13);
        assert_eq!(applied[5], 0x00);
        assert_eq!(applied[6], 0x5A);
        assert_eq!(applied[7], 0xF3);
        assert_eq!(inspect_patch_status(&applied, &patch), PatchStatus::Applied);

        let ro_patch = PatchDef {
            read_only: true,
            ..patch.clone()
        };
        assert!(apply_patch_safe(&rom, &ro_patch, false).is_err());

        let sig_defs = Definitions {
            patches: vec![PatchDef {
                id: "sig".to_string(),
                name: "Stock ECU Sig".to_string(),
                is_default_signature: true,
                entries: vec![PatchEntryDef {
                    name: "Sig".to_string(),
                    address: 4,
                    patch_data: vec![0x10, 0xF0, 0x55, 0xFF],
                    base_data: vec![],
                    op: PatchEntryOp::Overwrite,
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let sig_res = match_default_def_signatures(&rom, &sig_defs);
        assert!(sig_res.has_signatures);
        assert!(sig_res.matched);
        assert_eq!(sig_res.matched_patch_names, vec!["Stock ECU Sig".to_string()]);
    }
}
