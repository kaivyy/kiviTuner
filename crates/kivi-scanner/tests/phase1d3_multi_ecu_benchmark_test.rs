//! Phase 1D.3 — Slice 7 Multi-ECU Benchmark, DS-01..DS-35 Corpus Reconciliation & Non-Regression Gate
//!
//! Runs against all 35 cataloged datasets (`DS-01`..`DS-35`) across optional local
//! `$ECU_MASTER_DB` and `$ANALIST_PRO_DIR` directories (strictly read-only), pinning exact file sizes
//! and 16-char SHA-256 prefixes, evaluating:
//! - Non-circular MCU architecture verification (`assess_mcu_architecture_from_rom`)
//! - 6-grade Definition Compatibility Engine (`evaluate_{xdf,a2l,damos}_compatibility`)
//! - Isolated per-map confirmation (`evaluate_xdf_workspace_confirmations` & `BlindAutoV3Report`)
//! - 7 Honda negative controls with zero foreign OEM rule leaks
//! - Empirical before-vs-after false-positive deltas (never tweaking thresholds post-hoc)

use std::collections::HashSet;
use std::time::Instant;

use kivi_defs::ecu_xml::parse_ecu_xml_for_rom;
use kivi_defs::patch::SignatureMatchResult;
use kivi_defs::xdf::{parse_xdf_full_bytes, XdfError};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::confidence_provenance::{
    sha256_hex, ArtifactKind, DimensionConfidence, SourceAuthorityTier,
};
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::definition_compatibility::{
    evaluate_a2l_compatibility, evaluate_damos_compatibility, evaluate_definition_compatibility,
    evaluate_xdf_compatibility, AxisEvaluationState, CompatibilityEvaluationInput,
    DefinitionCompatibilityGrade, DefinitionCompatibilityReport,
};
use kivi_scanner::map_classifier::{is_accepted_classification, McuArchVerificationState};
use kivi_scanner::map_confirmation::{
    evaluate_xdf_workspace_confirmations, MapConfirmationCounts, MapConfirmationOutcome,
    WorkspaceMapConfirmationSummary,
};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};
use kivi_scanner::mcu_verification::assess_mcu_architecture_from_rom;
use kivi_scanner::rom_identity::{compare_identity_detailed, IdentityStatus};
use kivi_scanner::rom_memory_map::{analyze_code_xrefs_for_rom, analyze_rom_memory_map};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DefKind {
    None,
    Xdf,
    EncryptedXdf,
    A2l,
    Damos,
    RomRaiderXml,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DatasetClass {
    AvailableHeldOut,
    AvailableTested,
    AvailableUntested,
    NegativeControlMismatch,
    NegativeControlBinOnly,
    EncryptedLocked,
    StubInvalid,
}

struct DatasetEntry {
    id: &'static str,
    label: &'static str,
    status_class: DatasetClass,
    rom_path: &'static str,
    rom_bytes: usize,
    rom_sha16: &'static str,
    def_kind: DefKind,
    def_path: Option<&'static str>,
    def_bytes: Option<usize>,
    def_sha16: Option<&'static str>,
}

fn optional_corpus_env_dir(keys: &[&str]) -> Option<std::path::PathBuf> {
    keys.iter().find_map(|key| {
        std::env::var(key)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists())
    })
}

fn resolve_ds_path(uri: &str) -> Option<std::path::PathBuf> {
    if let Some(rel) = uri.strip_prefix("ecu_master://") {
        return optional_corpus_env_dir(&["ECU_MASTER_DB"]).map(|root| root.join(rel));
    }
    if let Some(rel) = uri.strip_prefix("analist_pro://") {
        return optional_corpus_env_dir(&["ANALIST_PRO_DIR", "KIVI_HONDA_CORPUS_DIR"])
            .map(|root| root.join(rel));
    }
    Some(std::path::PathBuf::from(uri))
}

fn external_corpora_ready() -> bool {
    optional_corpus_env_dir(&["ECU_MASTER_DB"]).is_some()
        && optional_corpus_env_dir(&["ANALIST_PRO_DIR", "KIVI_HONDA_CORPUS_DIR"]).is_some()
}

const DS_CATALOG: &[DatasetEntry] = &[
    DatasetEntry {
        id: "DS-01",
        label: "Suzuki_RH850_32990-48L20-EU",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
        rom_bytes: 2_097_152,
        rom_sha16: "6477865db35b18de",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf"),
        def_bytes: Some(3_830_586),
        def_sha16: Some("61ee74bce054cae5"),
    },
    DatasetEntry {
        id: "DS-02",
        label: "Suzuki_RH850_5JCZSNC0",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
        rom_bytes: 2_097_152,
        rom_sha16: "1d2fa485bc5a80d3",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf"),
        def_bytes: Some(3_723_868),
        def_sha16: Some("9e900eae75f9f01a"),
    },
    DatasetEntry {
        id: "DS-03",
        label: "Suzuki_SH705x_32920-41G00",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/SUZUKI_GSXR1000_K5_K6_DENSO_32920_41G00_ORI.bin",
        rom_bytes: 262_144,
        rom_sha16: "266a52a9896cf734",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/SUZUKI/GSX_R1000_DENSO_41G00/32920-41G00.xdf"),
        def_bytes: Some(237_225),
        def_sha16: Some("d9663b78a2ae4ff4"),
    },
    DatasetEntry {
        id: "DS-04",
        label: "Honda_K64_N04_Match",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/HONDA/SPORT_CBR250RR/STOCK_ORIGINAL_38770-K64-N04_Honda_CBR250RR_Gen1_(2016-2019)_Indo.bin",
        rom_bytes: 1_048_576,
        rom_sha16: "09f473cea0d3da74",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
        def_bytes: Some(91_162),
        def_sha16: Some("3cbff71a7e8a171d"),
    },
    DatasetEntry {
        id: "DS-05",
        label: "Honda_K64_N01_vs_N04_Mismatch",
        status_class: DatasetClass::NegativeControlMismatch,
        rom_path: "ecu_master://01_MOTORCYCLES/HONDA/SPORT_CBR250RR/STOCK_ORIGINAL_38770-K64-N01_Honda_CBR250RR_Gen1_(2016-2019)_Thai.bin",
        rom_bytes: 1_048_576,
        rom_sha16: "16a672a9501b56d7",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"),
        def_bytes: Some(91_162),
        def_sha16: Some("3cbff71a7e8a171d"),
    },
    DatasetEntry {
        id: "DS-06",
        label: "Honda_KYK_D12",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.bin",
        rom_bytes: 65_536,
        rom_sha16: "33a0ab747586c873",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/HONDA/TRAIL_CRF150L_CRF250L/38770-KYK-D12.xdf"),
        def_bytes: Some(18_666),
        def_sha16: Some("0849ebc1173d206d"),
    },
    DatasetEntry {
        id: "DS-07",
        label: "Honda_Keihin_K61-601_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.BEAT POP K61-601.bin",
        rom_bytes: 262_144,
        rom_sha16: "f4762ccf2423ec3c",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-08",
        label: "Honda_Shindengen_KIA-N01_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N01.bin",
        rom_bytes: 262_144,
        rom_sha16: "5ee9a7e786bca8c4",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-09",
        label: "Honda_Shindengen_KIA-N11_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N11.bin",
        rom_bytes: 262_144,
        rom_sha16: "8bc79882a7e8f45d",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-10",
        label: "Honda_Shindengen_KIA-N12_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.BEAT KIA-30400-N12.bin",
        rom_bytes: 262_144,
        rom_sha16: "e6a3dc2202d08bea",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-11",
        label: "Honda_Shindengen_K97G-N01_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.PCX 150 - K97G-N01.bin",
        rom_bytes: 393_216,
        rom_sha16: "0c2c0ca4767e2dc6",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-12",
        label: "Honda_Shindengen_K97G-N31_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.PCX 150 - K97G-N31.bin",
        rom_bytes: 393_216,
        rom_sha16: "717bfc2d4d695da5",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-13",
        label: "Honda_Shindengen_K60R-B71_BinOnly",
        status_class: DatasetClass::NegativeControlBinOnly,
        rom_path: "analist_pro://_3D_Chart_Graph.VARIO 125 K60R-B71.bin",
        rom_bytes: 393_216,
        rom_sha16: "8beede78b26ef2fb",
        def_kind: DefKind::None,
        def_path: None,
        def_bytes: None,
        def_sha16: None,
    },
    DatasetEntry {
        id: "DS-14",
        label: "BMW_MS43_430069",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/BMW/BMW_COMMUNITY_BIN_XDF/MS43_WBABW510X0PK46741_430069_512KB.bin",
        rom_bytes: 524_288,
        rom_sha16: "76010474fe2e3a48",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/BMW/BMW_COMMUNITY_BIN_XDF/Siemens_MS43_430069_512K.xdf"),
        def_bytes: Some(3_468_214),
        def_sha16: Some("b8a5a8b47152f38c"),
    },
    DatasetEntry {
        id: "DS-15",
        label: "BMW_ME9_770115XE_A2L",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/BMW/BOSCH_ME9_VALVETRONIC_N42_N46_N62/WinOLS (BMW E46 (Original) - 368248).bin",
        rom_bytes: 1_048_576,
        rom_sha16: "70aa4e7b317e8481",
        def_kind: DefKind::A2l,
        def_path: Some("ecu_master://02_CARS/BMW/BOSCH_ME9_VALVETRONIC_N42_N46_N62/770115XE.a2l"),
        def_bytes: Some(4_379_965),
        def_sha16: Some("6cf0e1263b58d29f"),
    },
    DatasetEntry {
        id: "DS-16",
        label: "BMW_MG1_R4C9L8P7B_XDF",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55508C05_b58o1_original.bin",
        rom_bytes: 8_388_608,
        rom_sha16: "8d296460f29f2ccf",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8P7B_5d55-080_072_007_v7.3.xdf"),
        def_bytes: Some(2_886_892),
        def_sha16: Some("5ba0fefa9b658ecd"),
    },
    DatasetEntry {
        id: "DS-17",
        label: "BMW_MG1_R4C9L8N5B_A2L",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55508C05_b58o1_original.bin",
        rom_bytes: 8_388_608,
        rom_sha16: "8d296460f29f2ccf",
        def_kind: DefKind::A2l,
        def_path: Some("ecu_master://02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8N5B_5d55-080_060_005_v7.2.3.a2l"),
        def_bytes: Some(494_824),
        def_sha16: Some("ac70308d013224a0"),
    },
    DatasetEntry {
        id: "DS-18",
        label: "VAG_Audi_ME7.1_8D0907551M_XDF",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_B5_ME7_2_7T/8D0907551M-0002 (stock MAP 5120).bin",
        rom_bytes: 1_048_576,
        rom_sha16: "c63fdf35416bd942",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_B5_ME7_2_7T/8D0907551M-20170411-16bit-kfzw.xdf"),
        def_bytes: Some(504_884),
        def_sha16: Some("6f5532d93632f6b9"),
    },
    DatasetEntry {
        id: "DS-19",
        label: "VAG_Audi_ME7.1_8D0907551M_DAMOS",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_B5_ME7_2_7T/8D0907551M-0002 (stock MAP 5120).bin",
        rom_bytes: 1_048_576,
        rom_sha16: "c63fdf35416bd942",
        def_kind: DefKind::Damos,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam"),
        def_bytes: Some(1_986_338),
        def_sha16: Some("24bf3d7dc3762bfd"),
    },
    DatasetEntry {
        id: "DS-20",
        label: "VAG_VW_ME7.1.1_022906032CE_A2L",
        status_class: DatasetClass::AvailableTested,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TDI_EDC15_EDC16_ORIGINAL_BINS/VW Golf 5 3.2 VR6 260HP 022906032CE 0261208468 377419.ori",
        rom_bytes: 1_048_576,
        rom_sha16: "e975329d24578dff",
        def_kind: DefKind::A2l,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_VR6_ABA_BINS/022906032CE-6733.A2L"),
        def_bytes: Some(6_307_732),
        def_sha16: Some("7ed6b5471d6f8f3f"),
    },
    DatasetEntry {
        id: "DS-21",
        label: "VAG_VW_M3.8.3_06A906018CG",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.bin",
        rom_bytes: 262_144,
        rom_sha16: "41f4ce4da0c6d382",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.xdf"),
        def_bytes: Some(13_991),
        def_sha16: Some("cfd09df0333cb60d"),
    },
    DatasetEntry {
        id: "DS-22",
        label: "VAG_VW_Digifant_G40",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.BIN",
        rom_bytes: 32_768,
        rom_sha16: "99cb4a6ba1373436",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.xdf"),
        def_bytes: Some(18_683),
        def_sha16: Some("88132fda39d9d422"),
    },
    DatasetEntry {
        id: "DS-23",
        label: "VAG_VW_MED9.1_Stub_A2L",
        status_class: DatasetClass::StubInvalid,
        rom_path: "ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_GTI_MK5_MED9_2_0TFSI/MED9_STOCK.bin",
        rom_bytes: 2_097_152,
        rom_sha16: "7f2480ddbb039838",
        def_kind: DefKind::A2l,
        def_path: Some("ecu_master://02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_GTI_MK5_MED9_2_0TFSI/Bosch_MED9_1_TFSI_Factory_Definitions.a2l"),
        def_bytes: Some(3_556),
        def_sha16: Some("374d22ace4b6ac36"),
    },
    DatasetEntry {
        id: "DS-24",
        label: "Volvo_ME7_50WRHJ-23WRA",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.bin",
        rom_bytes: 1_048_576,
        rom_sha16: "c66d1689f5612971",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.xdf"),
        def_bytes: Some(7_140),
        def_sha16: Some("32d5fba464a5899e"),
    },
    DatasetEntry {
        id: "DS-25",
        label: "GM_P01_OS12212156",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://02_CARS/MULTI_BRAND_COMMUNITY_TUNES/2002 Chevrolet Silverado Truck Manual LM7 5.3 Litre (12212156).bin",
        rom_bytes: 524_288,
        rom_sha16: "52b14bd4e7683571",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/MULTI_BRAND_COMMUNITY_TUNES/OS12212156 - 2002 512kB PCM - v6 - no password.xdf"),
        def_bytes: Some(1_687_463),
        def_sha16: Some("9e76a0cafd7cf076"),
    },
    DatasetEntry {
        id: "DS-26",
        label: "Toyota_2KD_0KR70_vs_0K180_Mismatch",
        status_class: DatasetClass::NegativeControlMismatch,
        rom_path: "ecu_master://02_CARS/TOYOTA_DAIHATSU/INNOVA_FORTUNER_HILUX_DIESEL_2KD/TOYOTA_INNOVA_HILUX_VNT_2014_2.5TD_2KDFTV_AUTO_89663-0KR70.bin",
        rom_bytes: 1_015_808,
        rom_sha16: "51e2d2192b78bb7e",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/TOYOTA_DAIHATSU/INNOVA_FORTUNER_HILUX_DIESEL_2KD/TOYOTA_89663-0K180_2KD.xdf"),
        def_bytes: Some(12_127),
        def_sha16: Some("dd975f5fb5db7962"),
    },
    DatasetEntry {
        id: "DS-27",
        label: "Yamaha_Aerox155_Encrypted_XDF",
        status_class: DatasetClass::EncryptedLocked,
        rom_path: "ecu_master://01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/New Aerox  --  BBP-H594A-11.bin",
        rom_bytes: 1_048_576,
        rom_sha16: "ea391447ed21cef8",
        def_kind: DefKind::EncryptedXdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/YAMAHA/MATIC_AEROX_CONNECTED/YAMAHA_ALL_NEW_AEROX_CONNECTED_155_VVA_2021-2024_BBP-H594A-11.xdf"),
        def_bytes: Some(75_632),
        def_sha16: Some("e3e9304c86300a18"),
    },
    DatasetEntry {
        id: "DS-28",
        label: "Yamaha_MT15_B8D0",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/MT_15_B8D0.bin",
        rom_bytes: 27_648,
        rom_sha16: "ab5eaee5e784389a",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/YAMAHA/NAKED_VIXION_MT15/YAMAHA_B8D-H594A-00_Yamaha_MT-15_(B8D0).xdf"),
        def_bytes: Some(11_857),
        def_sha16: Some("467a0dd0c004324d"),
    },
    DatasetEntry {
        id: "DS-29",
        label: "Ducati_M1.5_AM28F010",
        status_class: DatasetClass::AvailableHeldOut,
        rom_path: "ecu_master://01_MOTORCYCLES/DUCATI/SUPERBIKE_MONSTER/AM28F010_DUCATI_900_SS_EU.bin",
        rom_bytes: 131_072,
        rom_sha16: "ef05380f648f8ef9",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://01_MOTORCYCLES/DUCATI/SUPERBIKE_MONSTER/Ducati_M15_3.xdf"),
        def_bytes: Some(28_677),
        def_sha16: Some("0c9bbdfc71f8ad84"),
    },
    DatasetEntry {
        id: "DS-30",
        label: "Hyundai_Sim2K-250_606Y0B4",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/HYUNDAI_KIA/SIM2K_250_GENESIS/SIM2K-250_606Y0B4000000_Original.bin",
        rom_bytes: 2_621_440,
        rom_sha16: "35828fe7bb220ad1",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/HYUNDAI_KIA/SIM2K_250_GENESIS/HYUNDAI_SIM2K_250_TURBO_G70.xdf"),
        def_bytes: Some(7_632),
        def_sha16: Some("b148b4e0eb47c044"),
    },
    DatasetEntry {
        id: "DS-31",
        label: "Subaru_5EAT_91FE207100_XML",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/SUBARU/SUBARU_5EAT_TCU_DENSO_HITACHI/91FE207100_MB436L_AG802_5EAT_LGT05USDM.bin",
        rom_bytes: 393_216,
        rom_sha16: "e6dc2e07865c145e",
        def_kind: DefKind::RomRaiderXml,
        def_path: Some("ecu_master://02_CARS/SUBARU/SUBARU_5EAT_TCU_DENSO_HITACHI/5eat_tcu_denso_romraider_defs.xml"),
        def_bytes: Some(2_349_329),
        def_sha16: Some("3822b0a00730bd48"),
    },
    DatasetEntry {
        id: "DS-32",
        label: "Nissan_R33_RB26_23710-24U00",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/NISSAN_INFINITI/SKYLINE_GTR_RB26_VR38/STOCK_ORIGINAL_23710-24U00_Nissan_Skyline_GTR_R33_RB26DETT_280HP.bin",
        rom_bytes: 32_768,
        rom_sha16: "df9194703f0146be",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/NISSAN_INFINITI/SKYLINE_GTR_RB26_VR38/GENERATIONAL_23710-24U00_Nissan_Skyline_GTR_R33_RB26DETT.xdf"),
        def_bytes: Some(3_138),
        def_sha16: Some("e4e687966384f84c"),
    },
    DatasetEntry {
        id: "DS-33",
        label: "Ford_Falcon_NGIC9WG",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/FORD/FALCON_BARRA_INTECH_6CYL/12WD_NGIC9WG.256k.bin",
        rom_bytes: 262_144,
        rom_sha16: "92054092782aa28a",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/FORD/FALCON_BARRA_INTECH_6CYL/NGIC9 Extended v1.32-b.xdf"),
        def_bytes: Some(1_111_890),
        def_sha16: Some("f6b44e8d85b5d8ca"),
    },
    DatasetEntry {
        id: "DS-34",
        label: "Porsche_993_M5.2_sw357098",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/PORSCHE/PORSCHE_993_3_6L_TWIN_TURBO/993 3.6 Biturbo 1995 hw0261204377 sw357098.bin",
        rom_bytes: 131_072,
        rom_sha16: "bf89610172e4ca64",
        def_kind: DefKind::Xdf,
        def_path: Some("ecu_master://02_CARS/PORSCHE/PORSCHE_993_3_6L_TWIN_TURBO/TunerPro BRO Por 993 Turbo MAF only.xdf"),
        def_bytes: Some(30_839),
        def_sha16: Some("44b1e830f9b3479e"),
    },
    DatasetEntry {
        id: "DS-35",
        label: "Mazda_RX8_N3ZHEC_XML",
        status_class: DatasetClass::AvailableUntested,
        rom_path: "ecu_master://02_CARS/MAZDA/MAZDA_RX8_RENESIS_13B/N3ZHEC00013H6060_V2.bin",
        rom_bytes: 524_288,
        rom_sha16: "ea8bfa773f292a4d",
        def_kind: DefKind::RomRaiderXml,
        def_path: Some("ecu_master://02_CARS/MAZDA/MAZDA_RX8_RENESIS_13B/rx8_defs.xml"),
        def_bytes: Some(1_724_379),
        def_sha16: Some("2c1c4d92d7129cb4"),
    },
];

fn count_romraider_internal_id_hits(rom: &[u8], xml_text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = xml_text;
    while let Some(start) = rest.find("<internalidstring>") {
        let after = &rest[start + "<internalidstring>".len()..];
        let Some(end) = after.find("</internalidstring>") else {
            break;
        };
        let token = after[..end].trim();
        rest = &after[end + "</internalidstring>".len()..];
        if token.len() >= 4 && seen.insert(token.to_string()) {
            let needle = token.as_bytes();
            if rom.windows(needle.len()).any(|w| w == needle) {
                hits.push(token.to_string());
            }
        }
    }
    hits
}

fn evaluate_entry_compatibility_and_confirmations(
    entry: &DatasetEntry,
    rom: &[u8],
    rom_sha: &str,
    mcu_assess: &kivi_scanner::mcu_verification::McuArchitectureAssessment,
) -> Option<(
    DefinitionCompatibilityReport,
    WorkspaceMapConfirmationSummary,
)> {
    let def_path_str = entry.def_path?;
    let def_path = resolve_ds_path(def_path_str)?;
    let def_name = def_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(entry.label);
    let def_bytes = std::fs::read(&def_path).expect("read def bytes");
    if let Some(exp_len) = entry.def_bytes {
        assert_eq!(
            def_bytes.len(),
            exp_len,
            "{} def byte length mismatch",
            entry.id
        );
    }
    let def_sha = sha256_hex(&def_bytes);
    if let Some(exp_sha16) = entry.def_sha16 {
        assert_eq!(&def_sha[..16], exp_sha16, "{} def sha16 mismatch", entry.id);
    }

    let xref = analyze_code_xrefs_for_rom(rom);
    let mem_map = analyze_rom_memory_map(rom, &[]);

    match entry.def_kind {
        DefKind::None => None,
        DefKind::EncryptedXdf => {
            let err =
                parse_xdf_full_bytes(&def_bytes).expect_err("encrypted XDF must fail without key");
            assert!(
                matches!(err, XdfError::Encrypted(_)),
                "{} expected XdfError::Encrypted, got {err:?}",
                entry.id
            );
            let identity = compare_identity_detailed(rom, def_name, "");
            let compat = evaluate_definition_compatibility(
                rom,
                &CompatibilityEvaluationInput {
                    definition_label: def_name.to_string(),
                    definition_kind: ArtifactKind::DefinitionXdf,
                    definition_sha256: Some(def_sha),
                    source_tier: SourceAuthorityTier::TierC,
                    parse_failed: false,
                    encrypted_without_key: true,
                    expected_rom_size: None,
                    expected_rom_size_raw: None,
                    metadata_only_count: 0,
                    excluded_non_flash_count: 0,
                    known_revision_delta: false,
                    competing_flash_bases_tie_within_10pct: false,
                    competing_unresolved_variant_tokens: false,
                    force_apply: false,
                    identity,
                    signature: SignatureMatchResult::default(),
                    items: Vec::new(),
                },
            );
            let summary = WorkspaceMapConfirmationSummary {
                counts: MapConfirmationCounts::default(),
                reports: Vec::new(),
            };
            Some((compat, summary))
        }
        DefKind::Xdf => {
            let defs = parse_xdf_full_bytes(&def_bytes).expect("parse benchmark XDF");
            let compat = evaluate_xdf_compatibility(rom, &defs, def_name, false, false);
            let summary = evaluate_xdf_workspace_confirmations(
                &defs,
                &compat,
                def_name,
                &def_sha,
                rom_sha,
                rom.len(),
                SourceAuthorityTier::TierC,
                Some(mcu_assess),
                Some(&xref),
                Some(&mem_map),
            );
            Some((compat, summary))
        }
        DefKind::A2l => {
            let text = String::from_utf8_lossy(&def_bytes);
            let doc = parse_a2l(&text).expect("parse benchmark A2L");
            let eff = doc.build_translator_for_rom(rom.len());
            let defs = doc.to_definitions(eff.as_ref());
            let compat = evaluate_a2l_compatibility(rom, &doc, None, def_name, false);
            let summary = evaluate_xdf_workspace_confirmations(
                &defs,
                &compat,
                def_name,
                &def_sha,
                rom_sha,
                rom.len(),
                SourceAuthorityTier::TierB,
                Some(mcu_assess),
                Some(&xref),
                Some(&mem_map),
            );
            Some((compat, summary))
        }
        DefKind::Damos => {
            let text = String::from_utf8_lossy(&def_bytes);
            let doc = parse_damos(&text).expect("parse benchmark DAMOS");
            let defs = doc.to_definitions(None);
            let compat = evaluate_damos_compatibility(rom, &doc, None, def_name, false);
            let summary = evaluate_xdf_workspace_confirmations(
                &defs,
                &compat,
                def_name,
                &def_sha,
                rom_sha,
                rom.len(),
                SourceAuthorityTier::TierB,
                Some(mcu_assess),
                Some(&xref),
                Some(&mem_map),
            );
            Some((compat, summary))
        }
        DefKind::RomRaiderXml => {
            let text = String::from_utf8_lossy(&def_bytes);
            let xml_id_hits = count_romraider_internal_id_hits(rom, &text);
            let parsed = parse_ecu_xml_for_rom(&text, Some(rom)).expect("parse RomRaider XML");
            let compat =
                evaluate_xdf_compatibility(rom, &parsed.definitions, def_name, false, false);
            let summary = evaluate_xdf_workspace_confirmations(
                &parsed.definitions,
                &compat,
                def_name,
                &def_sha,
                rom_sha,
                rom.len(),
                SourceAuthorityTier::TierC,
                Some(mcu_assess),
                Some(&xref),
                Some(&mem_map),
            );
            eprintln!(
                "BENCH_XML {} rom_id_selected={} maps={} warnings={} internalidstring_rom_hits={:?}",
                entry.id,
                parsed.rom_id,
                parsed.definitions.maps.len(),
                parsed.warnings.len(),
                xml_id_hits
            );
            if entry.id == "DS-31" {
                assert!(
                    xml_id_hits.is_empty(),
                    "DS-31 expected 0 RomRaider <internalidstring> matches in ROM"
                );
                assert_eq!(
                    compat.grade,
                    DefinitionCompatibilityGrade::IncompatibleDefinition
                );
            } else if entry.id == "DS-35" {
                assert!(
                    !xml_id_hits.is_empty(),
                    "DS-35 expected >=1 RomRaider <internalidstring> match (e.g. N3ZHEC)"
                );
                assert_eq!(parsed.rom_id, "60E0G500");
                assert!(
                    parsed.definitions.maps.len() > 100,
                    "DS-35 should project inherited RX-8 maps (got {})",
                    parsed.definitions.maps.len()
                );
                assert_ne!(
                    compat.winning_rule_id, "P0.2",
                    "DS-35 should no longer collapse to P0.2 insufficient tables"
                );
            }
            Some((compat, summary))
        }
    }
}

#[test]
fn ds01_through_ds35_inventory_hashes_and_compatibility_benchmark() {
    assert_eq!(
        DS_CATALOG.len(),
        35,
        "Catalog must contain exactly DS-01..DS-35"
    );
    let unique_ids: HashSet<&str> = DS_CATALOG.iter().map(|e| e.id).collect();
    assert_eq!(unique_ids.len(), 35);

    let mut held_out = 0usize;
    let mut tested = 0usize;
    let mut untested = 0usize;
    let mut mismatch = 0usize;
    let mut bin_only = 0usize;
    let mut encrypted = 0usize;
    let mut stub = 0usize;
    for e in DS_CATALOG {
        match e.status_class {
            DatasetClass::AvailableHeldOut => held_out += 1,
            DatasetClass::AvailableTested => tested += 1,
            DatasetClass::AvailableUntested => untested += 1,
            DatasetClass::NegativeControlMismatch => mismatch += 1,
            DatasetClass::NegativeControlBinOnly => bin_only += 1,
            DatasetClass::EncryptedLocked => encrypted += 1,
            DatasetClass::StubInvalid => stub += 1,
        }
    }
    assert_eq!(held_out, 11);
    assert_eq!(tested, 6);
    assert_eq!(untested, 7);
    assert_eq!(mismatch, 2);
    assert_eq!(bin_only, 7);
    assert_eq!(encrypted, 1);
    assert_eq!(stub, 1);
    assert_eq!(
        held_out + tested + untested + mismatch + bin_only + encrypted + stub,
        35
    );

    if !external_corpora_ready() {
        return;
    }

    for entry in DS_CATALOG {
        let t0 = Instant::now();
        let rom_path = resolve_ds_path(entry.rom_path).expect("resolve ROM path");
        assert!(
            rom_path.exists(),
            "{} missing ROM {}",
            entry.id,
            entry.rom_path
        );
        let rom = std::fs::read(&rom_path).expect("read ROM bytes");
        assert_eq!(
            rom.len(),
            entry.rom_bytes,
            "{} ROM byte size mismatch",
            entry.id
        );
        let rom_sha = sha256_hex(&rom);
        assert_eq!(
            &rom_sha[..16],
            entry.rom_sha16,
            "{} ROM sha16 mismatch",
            entry.id
        );

        let mcu = assess_mcu_architecture_from_rom(&rom, entry.label);
        assert!(
            !mcu.physical_silicon.inspected,
            "{} physical silicon cannot self-mark inspected",
            entry.id
        );
        assert_eq!(
            mcu.physical_silicon.state,
            DimensionConfidence::Unknown,
            "{} physical silicon state must remain Unknown",
            entry.id
        );

        if let Some((compat, summary)) =
            evaluate_entry_compatibility_and_confirmations(entry, &rom, &rom_sha, &mcu)
        {
            assert!(
                !compat.action_matrix.auto_tune_apply_allowed,
                "{} Auto-Tune Apply must always be blocked in Phase 1D.3",
                entry.id
            );
            if compat.axis_summary.axes_rom_checked == 0 {
                assert_eq!(
                    compat.axis_summary.axis_valid_fraction, None,
                    "{} zero checked ROM axes must never coerce to 1.0",
                    entry.id
                );
            }
            assert_eq!(
                summary.counts.confirmed_count
                    + summary.counts.probable_count
                    + summary.counts.ambiguous_count
                    + summary.counts.unknown_count
                    + summary.counts.contradicted_count,
                summary.counts.total_maps,
                "{} map confirmation bucket invariant violated",
                entry.id
            );
            if entry.def_kind == DefKind::Xdf {
                assert_eq!(
                    summary.counts.confirmed_count, 0,
                    "{} community Tier-C XDF must stay capped below ConfirmedMatch",
                    entry.id
                );
            }

            // Key negative-control & edge-case dataset assertions
            match entry.id {
                "DS-05" => {
                    assert_eq!(
                        compat.grade,
                        DefinitionCompatibilityGrade::IncompatibleDefinition
                    );
                    assert_eq!(summary.counts.confirmed_count, 0);
                }
                "DS-16" | "DS-17" => {
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::ExactVerifiedMatch
                    );
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::StrongProbableMatch
                    );
                    assert_eq!(summary.counts.confirmed_count, 0);
                }
                "DS-19" => {
                    assert!(
                        compat.metrics.n_excluded_non_flash > 0,
                        "DS-19 DAMOS must exclude non-flash RAM symbols (got {})",
                        compat.metrics.n_excluded_non_flash
                    );
                }
                "DS-23" => {
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::ExactVerifiedMatch
                    );
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::StrongProbableMatch
                    );
                    assert_eq!(summary.counts.confirmed_count, 0);
                }
                "DS-26" => {
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::ExactVerifiedMatch
                    );
                    assert_ne!(
                        compat.grade,
                        DefinitionCompatibilityGrade::StrongProbableMatch
                    );
                    assert!(matches!(
                        compat.identity.status,
                        IdentityStatus::Conflict | IdentityStatus::Unknown
                    ));
                    assert_eq!(summary.counts.confirmed_count, 0);
                }
                "DS-27" => {
                    assert_eq!(
                        compat.grade,
                        DefinitionCompatibilityGrade::InsufficientEvidence
                    );
                    assert_eq!(compat.winning_rule_id, "P0.1");
                }
                _ => {}
            }

            eprintln!(
                "BENCH_DS id={} class={:?} id_st={:?} fam={:?} mcu_ver={:?} inferred={:?}({:?}) compat={:?} rule={} reason={:?} flash={}/{} excl={} smooth={:?} bad={} axis={:?}({:?}) maps(tot={},conf={},prob={},amb={},unk={},contr={}) ms={}",
                entry.id,
                entry.status_class,
                compat.identity.status,
                mcu.expected_family_arches,
                mcu.verification_state,
                mcu.actual_architecture.inferred_arch,
                mcu.actual_architecture.state,
                compat.grade,
                compat.winning_rule_id,
                compat.winning_reason,
                compat.metrics.tables_in_rom,
                compat.metrics.n_flash_expected,
                compat.metrics.n_excluded_non_flash,
                compat.metrics.smooth_fraction,
                compat.metrics.bad_maps,
                compat.axis_summary.state,
                compat.axis_summary.axis_valid_fraction,
                summary.counts.total_maps,
                summary.counts.confirmed_count,
                summary.counts.probable_count,
                summary.counts.ambiguous_count,
                summary.counts.unknown_count,
                summary.counts.contradicted_count,
                t0.elapsed().as_millis(),
            );
        } else {
            eprintln!(
                "BENCH_DS id={} class={:?} fam={:?} mcu_ver={:?} inferred={:?} compat=NONE_BIN_ONLY ms={}",
                entry.id,
                entry.status_class,
                mcu.expected_family_arches,
                mcu.verification_state,
                mcu.actual_architecture.inferred_arch,
                t0.elapsed().as_millis(),
            );
        }
    }
}

#[test]
fn honda_seven_negative_controls_and_blind_v3_multi_ecu_benchmark() {
    if !external_corpora_ready() {
        return;
    }

    let foreign_tokens = [
        "bmw", "ms43", "me7", "med9", "suzuki", "32990", "32920", "porsche", "volvo", "delphi",
        "ls_v8", "gm_p01", "subaru", "ford", "falcon", "ducati", "sim2k",
    ];

    for entry in DS_CATALOG
        .iter()
        .filter(|e| e.status_class == DatasetClass::NegativeControlBinOnly)
    {
        let rom_path = resolve_ds_path(entry.rom_path).expect("resolve Honda ROM");
        let rom = std::fs::read(&rom_path).expect("read Honda negative control ROM");
        let opts = BlindV3ScanOptions::default();
        let rep = discover_blind_v3(&rom, &opts);
        let mcu = rep
            .mcu_assessment
            .as_ref()
            .expect("Blind V3 must emit MCU assessment");
        let summary = rep
            .confirmation_summary
            .as_ref()
            .expect("Blind V3 must emit confirmation summary");
        assert_eq!(summary.total_maps, rep.tables.len());

        let mut foreign_leaks = 0usize;
        let mut confirmed_maps = 0usize;
        for tbl in &rep.tables {
            if let Some(cls) = &tbl.classification {
                if is_accepted_classification(cls) {
                    let role_l = cls.role_name.to_ascii_lowercase();
                    let rule_l = cls.rule_id.to_ascii_lowercase();
                    let grp_l = cls.group_name.to_ascii_lowercase();
                    if foreign_tokens.iter().any(|tok| {
                        role_l.contains(tok) || rule_l.contains(tok) || grp_l.contains(tok)
                    }) {
                        foreign_leaks += 1;
                    }
                }
            }
            if let Some(conf) = &tbl.confirmation {
                if conf.outcome == MapConfirmationOutcome::ConfirmedMatch {
                    confirmed_maps += 1;
                }
            }
        }
        assert_eq!(
            foreign_leaks, 0,
            "{} must have zero foreign OEM rule leaks",
            entry.id
        );

        if entry.id == "DS-07" {
            let raw = detect_mcu_arch(&rom);
            assert_eq!(raw.arch, McuArch::TriCore, "Baseline raw K61-601 quirk");
            assert_eq!(
                mcu.verification_state,
                McuArchVerificationState::ContradictsFamily
            );
            assert_eq!(mcu.actual_architecture.inferred_arch, None);
            assert!(!mcu.physical_silicon.inspected);
        }

        eprintln!(
            "BENCH_BLIND_NEG id={} raw_arch={:?} mcu_ver={:?} inferred={:?} tables={} cls={} leaks={} summary(conf={},prob={},amb={},unk={},contr={})",
            entry.id,
            detect_mcu_arch(&rom).arch,
            mcu.verification_state,
            mcu.actual_architecture.inferred_arch,
            rep.tables.len(),
            rep.classified_count,
            foreign_leaks,
            confirmed_maps,
            summary.probable_count,
            summary.ambiguous_count,
            summary.unknown_count,
            summary.contradicted_count,
        );
    }

    // Representative multi-architecture Held-Out + Tested + Untested Blind V3 sweep
    let blind_cohort_ids = [
        "DS-01", "DS-03", "DS-04", "DS-14", "DS-18", "DS-21", "DS-22", "DS-24", "DS-25", "DS-28",
        "DS-29", "DS-32", "DS-33", "DS-34", "DS-35",
    ];
    for target_id in blind_cohort_ids {
        let entry = DS_CATALOG
            .iter()
            .find(|e| e.id == target_id)
            .expect("target id present");
        let rom_path = resolve_ds_path(entry.rom_path).expect("resolve cohort ROM");
        let rom = std::fs::read(&rom_path).expect("read cohort ROM");
        let t0 = Instant::now();
        let rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        let summary = rep
            .confirmation_summary
            .as_ref()
            .expect("confirmation summary present");
        assert_eq!(
            summary.confirmed_count
                + summary.probable_count
                + summary.ambiguous_count
                + summary.unknown_count
                + summary.contradicted_count,
            rep.tables.len()
        );
        eprintln!(
            "BENCH_BLIND_COHORT id={} tables={} cls={} conf={} prob={} amb={} unk={} contr={} ms={}",
            entry.id,
            rep.tables.len(),
            rep.classified_count,
            summary.confirmed_count,
            summary.probable_count,
            summary.ambiguous_count,
            summary.unknown_count,
            summary.contradicted_count,
            t0.elapsed().as_millis(),
        );
    }
}

#[test]
fn cross_check_false_positive_reduction_metrics() {
    if !external_corpora_ready() {
        return;
    }

    // 1. MCU raw detector false positives contradicted (DS-07 K61-601 & DS-18 ME7.1)
    let k61 = std::fs::read(resolve_ds_path(DS_CATALOG[6].rom_path).expect("DS-07 path")).expect("DS-07");
    let me7 = std::fs::read(resolve_ds_path(DS_CATALOG[17].rom_path).expect("DS-18 path")).expect("DS-18");
    let k61_raw = detect_mcu_arch(&k61);
    let me7_raw = detect_mcu_arch(&me7);
    let k61_assess = assess_mcu_architecture_from_rom(&k61, "DS-07");
    let me7_assess = assess_mcu_architecture_from_rom(&me7, "DS-18");

    assert_eq!(k61_raw.arch, McuArch::TriCore);
    assert_eq!(k61_assess.actual_architecture.inferred_arch, None);
    assert_eq!(me7_raw.arch, McuArch::TriCore);
    assert_eq!(
        me7_assess.actual_architecture.inferred_arch,
        Some(McuArch::C166)
    );

    // 2. Empty/virtual axis self-delusion elimination across real XDF pairs lacking ROM-backed axes
    let virtual_only_ids = ["DS-22", "DS-28", "DS-29", "DS-32", "DS-33"];
    let mut non_rom_axis_count = 0usize;
    for id in virtual_only_ids {
        let entry = DS_CATALOG.iter().find(|e| e.id == id).unwrap();
        let rom = std::fs::read(resolve_ds_path(entry.rom_path).unwrap()).unwrap();
        let defs = parse_xdf_full_bytes(&std::fs::read(resolve_ds_path(entry.def_path.unwrap()).unwrap()).unwrap()).unwrap();
        let compat = evaluate_xdf_compatibility(&rom, &defs, entry.label, false, false);
        if compat.axis_summary.axes_rom_checked == 0 {
            non_rom_axis_count += 1;
            assert_eq!(compat.axis_summary.axis_valid_fraction, None);
            assert!(
                matches!(
                    compat.axis_summary.state,
                    AxisEvaluationState::NotRequired
                        | AxisEvaluationState::NotPresent
                        | AxisEvaluationState::PresentNotChecked
                ),
                "{id} unexpected axis state {:?}",
                compat.axis_summary.state
            );
        }
    }
    assert!(
        non_rom_axis_count >= 1,
        "expected >=1 dataset with 0 ROM-backed axes to verify None vs 1.0 fix"
    );
    eprintln!(
        "BENCH_FP_DELTA k61_raw={:?}->inferred={:?} me7_raw={:?}->inferred={:?} zero_rom_axis_none_count={}/{}",
        k61_raw.arch,
        k61_assess.actual_architecture.inferred_arch,
        me7_raw.arch,
        me7_assess.actual_architecture.inferred_arch,
        non_rom_axis_count,
        virtual_only_ids.len(),
    );
}
