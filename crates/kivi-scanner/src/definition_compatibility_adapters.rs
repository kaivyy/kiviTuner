//! Format adapters converting XDF, A2L, and DAMOS definitions into compatibility inputs.

use std::collections::{HashMap, HashSet};

use kivi_core::address_translation::MemoryAddressTranslator;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::Definitions;
use kivi_defs::patch::{match_default_def_signatures_with_policy, SignatureMatchResult};

use crate::a2l_parse::{A2lCharacteristicType, A2lDocument};
use crate::confidence_provenance::{ArtifactKind, SourceAuthorityTier};
use crate::damos_parse::DamosDocument;
use crate::rom_identity::compare_identity_detailed;

use super::rom_eval::evaluate_definition_compatibility;
use super::schema::*;

fn items_from_map_defs(defs: &Definitions) -> Vec<CompatItemInput> {
    let mut out = Vec::with_capacity(defs.maps.len() + defs.constants.len());
    for m in &defs.maps {
        out.push(CompatItemInput {
            id: m.id.clone(),
            name: m.name.clone(),
            bucket: CompatibilityItemBucket::FlashMap,
            address: m.address,
            unprojectable: m.address == usize::MAX,
            rows: m.rows.max(1),
            cols: m.cols.max(1),
            elem_bytes: m.dtype.byte_size().max(1),
            is_signed: matches!(m.dtype, DType::I8 | DType::I16 | DType::I32),
            is_float: matches!(m.dtype, DType::F32),
            little_endian: m.endian == Endian::Little,
            column_major: m.column_major,
            major_stride_bits: m.major_stride_bits,
            minor_stride_bits: m.minor_stride_bits,
            scaling_equation: m.scaling.equation.clone(),
            scaling_unit: m.scaling.unit.clone(),
            explicit_scaling_invalid: false,
            x_axis: m
                .x_axis
                .as_ref()
                .and_then(|ax| CompatAxisInput::from_axis_def(ax, m.cols.max(1))),
            y_axis: m
                .y_axis
                .as_ref()
                .and_then(|ax| CompatAxisInput::from_axis_def(ax, m.rows.max(1))),
        });
    }
    for c in &defs.constants {
        out.push(CompatItemInput {
            id: c.id.clone(),
            name: c.name.clone(),
            bucket: CompatibilityItemBucket::FlashMap,
            address: c.address,
            unprojectable: c.address == usize::MAX,
            rows: 1,
            cols: 1,
            elem_bytes: c.dtype.byte_size().max(1),
            is_signed: matches!(c.dtype, DType::I8 | DType::I16 | DType::I32),
            is_float: matches!(c.dtype, DType::F32),
            little_endian: c.endian == Endian::Little,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            scaling_equation: c.scaling.equation.clone(),
            scaling_unit: c.scaling.unit.clone(),
            explicit_scaling_invalid: false,
            x_axis: None,
            y_axis: None,
        });
    }
    out
}

/// Evaluates compatibility for a parsed XDF [`Definitions`] object against raw ROM bytes.
pub fn evaluate_xdf_compatibility(
    rom: &[u8],
    defs: &Definitions,
    file_name: &str,
    advisory_signature_mode: bool,
    force_apply: bool,
) -> DefinitionCompatibilityReport {
    let identity = compare_identity_detailed(rom, file_name, &defs.header.title);
    let signature = match_default_def_signatures_with_policy(rom, defs, advisory_signature_mode);
    let items = items_from_map_defs(defs);
    let input = CompatibilityEvaluationInput {
        definition_label: if file_name.is_empty() {
            defs.header.title.clone()
        } else {
            file_name.to_string()
        },
        definition_kind: ArtifactKind::DefinitionXdf,
        definition_sha256: None,
        source_tier: SourceAuthorityTier::TierC,
        parse_failed: false,
        encrypted_without_key: false,
        expected_rom_size: defs.header.region_size,
        expected_rom_size_raw: defs.header.region_size_raw.clone(),
        metadata_only_count: 0,
        excluded_non_flash_count: 0,
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: false,
        competing_unresolved_variant_tokens: false,
        force_apply,
        identity,
        signature,
        items,
    };
    evaluate_definition_compatibility(rom, &input)
}

/// Evaluates compatibility for a parsed ASAP2 [`A2lDocument`] against raw ROM bytes,
/// separating `COMPU_METHOD`-only metadata and non-flash RAM segments cleanly.
pub fn evaluate_a2l_compatibility(
    rom: &[u8],
    doc: &A2lDocument,
    translator: Option<&MemoryAddressTranslator>,
    file_name: &str,
    force_apply: bool,
) -> DefinitionCompatibilityReport {
    let identity = compare_identity_detailed(rom, file_name, "");
    let eff_translator = translator
        .cloned()
        .or_else(|| doc.build_translator_for_rom(rom.len()));

    let mut excluded_ram = 0usize;
    let mut keep_names = HashSet::new();
    for ch in &doc.characteristics {
        let in_ram_segment = doc.memory_segments.iter().any(|seg| {
            let end = seg.address.saturating_add(seg.size);
            ch.address >= seg.address
                && ch.address < end
                && !matches!(
                    seg.prg_type.to_ascii_uppercase().as_str(),
                    "CODE" | "DATA" | "CAL" | "EPROM" | "FLASH" | ""
                )
        });
        if in_ram_segment && matches!(ch.kind, A2lCharacteristicType::Value) {
            excluded_ram += 1;
        } else {
            keep_names.insert(ch.name.clone());
        }
    }

    let defs = doc.to_definitions(eff_translator.as_ref());
    let mut items = items_from_map_defs(&defs);
    items.retain(|it| keep_names.is_empty() || keep_names.contains(&it.name));
    let metadata_only_count = if items.is_empty() {
        doc.conversions.len() + doc.record_layouts.len()
    } else {
        0
    };

    let input = CompatibilityEvaluationInput {
        definition_label: file_name.to_string(),
        definition_kind: ArtifactKind::DefinitionA2l,
        definition_sha256: None,
        source_tier: SourceAuthorityTier::TierB,
        parse_failed: false,
        encrypted_without_key: false,
        expected_rom_size: None,
        expected_rom_size_raw: None,
        metadata_only_count,
        excluded_non_flash_count: excluded_ram,
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: false,
        competing_unresolved_variant_tokens: false,
        force_apply,
        identity,
        signature: SignatureMatchResult::default(),
        items,
    };
    evaluate_definition_compatibility(rom, &input)
}

/// Evaluates compatibility for a parsed Bosch [`DamosDocument`] against raw ROM bytes,
/// excluding internal RAM variables (e.g. `$380000`+ when ROM is smaller or flash-rebased)
/// while emitting `total_coverage_disclosure`.
pub fn evaluate_damos_compatibility(
    rom: &[u8],
    doc: &DamosDocument,
    base_offset: Option<u32>,
    file_name: &str,
    force_apply: bool,
) -> DefinitionCompatibilityReport {
    let epk_or_ecu = doc
        .epk
        .clone()
        .or_else(|| doc.ecu.clone())
        .unwrap_or_default();
    let identity = compare_identity_detailed(rom, file_name, &epk_or_ecu);
    let defs = doc.to_definitions(base_offset);

    let inferred_base = base_offset.unwrap_or_else(|| {
        doc.base_address
            .filter(|&b| b >= 0x10_0000)
            .map(|b| b & !0x0F_FFFF)
            .unwrap_or(0)
    });
    let flash_item_names: HashSet<String> = defs.maps.iter().map(|m| m.name.clone()).collect();
    let spz_orig_by_id: HashMap<String, u32> = doc
        .spz_objects
        .iter()
        .map(|o| (o.name.clone(), o.address))
        .collect();
    let ump_orig_by_id: HashMap<String, u32> = doc
        .maps
        .iter()
        .map(|m| (m.name.clone(), m.address))
        .collect();

    let mut non_flash_excluded = doc
        .characteristics
        .iter()
        .filter(|c| !flash_item_names.contains(&c.name))
        .count();

    let raw_items = items_from_map_defs(&defs);
    let mut kept_items = Vec::with_capacity(raw_items.len());
    for mut it in raw_items {
        let orig_addr = if it.id.starts_with("damos_ump_") {
            ump_orig_by_id.get(&it.name).copied()
        } else {
            spz_orig_by_id.get(&it.name).copied()
        };
        let is_non_flash_ram = match orig_addr {
            Some(raw) if inferred_base >= 0x10_0000 => {
                raw < inferred_base
                    || (raw as usize) >= (inferred_base as usize).saturating_add(rom.len())
            }
            Some(raw) => (0x0038_0000..=0x003F_FFFF).contains(&raw),
            None => false,
        };
        if is_non_flash_ram {
            it.bucket = CompatibilityItemBucket::ExcludedNonFlash;
            non_flash_excluded += 1;
        }
        kept_items.push(it);
    }

    let input = CompatibilityEvaluationInput {
        definition_label: file_name.to_string(),
        definition_kind: ArtifactKind::DefinitionDamos,
        definition_sha256: None,
        source_tier: SourceAuthorityTier::TierB,
        parse_failed: false,
        encrypted_without_key: false,
        expected_rom_size: None,
        expected_rom_size_raw: None,
        metadata_only_count: doc.conversions.len(),
        excluded_non_flash_count: non_flash_excluded,
        known_revision_delta: false,
        competing_flash_bases_tie_within_10pct: false,
        competing_unresolved_variant_tokens: false,
        force_apply,
        identity,
        signature: SignatureMatchResult::default(),
        items: kept_items,
    };
    evaluate_definition_compatibility(rom, &input)
}
