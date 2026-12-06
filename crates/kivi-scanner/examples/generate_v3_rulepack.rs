//! Generates `crates/kivi-scanner/data/rulepack_v3_distilled.json` cleanly from a
//! strictly disjoint train partition in `$ECU_MASTER_DB`.
//!
//! Enforces SHA-256 non-overlap against all 14 held-out `BIN+XDF` pairs before
//! distilling any statistical rules.

use kivi_defs::model::Definitions;
use kivi_defs::xdf::parse_xdf_full;
use kivi_scanner::rule_distiller::{
    distill_rules_from_definitions, kp_to_definitions, DistillOptions,
};
use sha2::{Digest, Sha256};
use std::path::Path;

const HELDOUT_SHAS: &[&str] = &[
    // 14 held-out BIN SHA-256s
    "33a0ab747586c873d4e126bd3491410c4a236da589cdeb4b314e95680f565f58",
    "0cdf761a4cf26ef16050f4650cf668b59b5c826fccc8878ea3287e776310530b",
    "09f473cea0d3da748de995869d412b6cf6ff81a1406838483303b3b9b9089be7",
    "47ec619dc1fdb8aaf87c47c7c7d992be539d7d69a2ef735df131df50cad9c774",
    "b5629a26870fd7f29084fff7cd6140e1cb31016adeeed8339367fa83c157a284",
    "6477865db35b18de7574695a83f53bd17e66729b967d219d3fa2038edb19f5fe",
    "e14f8103670f06a8d577fb2009ac7fa1241bdab7618806f30a58df5fe3dd0982",
    "1d2fa485bc5a80d36922eac7be2e83bf80b906f1bb7339c8853fe231edca37d2",
    "266a52a9896cf7344a3c413cf157294d5b240e8ee6380967f090cf2fd1a2480a",
    "cac271d6b1c33c1f21ae28f4c420b814a0c3b0d99e1781fbe2e25dfbc949a57c",
    "ea391447ed21cef8c3de511477b4cf868647056360047bf9e320eb4d7258604d",
    "c4bf3242f808fceea09372fd2bb2432a37290e61a5ad428b95cca9f5ff333261",
    "99cb4a6ba1373436307aa9881062e1f0b9296318e16200886317ad5cd2fafe8a",
    "c66d1689f561297119cc15defc839f48967cd82ddffd02f3904932a0dd34d0c6",
    // 14 held-out XDF SHA-256s
    "0849ebc1173d206dc55ca1ed6ec614e7eb8477cdb9c6b899aa4316c059ac384d",
    "c9f20897170bfe1bd5638e9c3e77d3c0e4f50ff25f368d115c683b744fcce6a6",
    "3cbff71a7e8a171dfaca34c2abe9492f131e2e76ac76d9cef96edce35128558e",
    "f4c434ce7222bf4869ece1f73c5051cde2cc34e14f9a99d637787a4f258709c6",
    "5f68285414eec1b6ee2c29bc7219141035b51846511e80cbee73ed2d263a6da4",
    "61ee74bce054cae5cbf44ee57405e8f0aeabe12ef1fc6a6a44c4e87aa9ba9dd0",
    "6c5a599dbe8b79b6674c1cc917151f6bf0b19676b13467d299d83c1ed3903b97",
    "9e900eae75f9f01a9f178055aad66b2452414242f20d1f4528a8286fa93e43ba",
    "d9663b78a2ae4ff480e630603e8df267c2d20b98b0dad2117c6fcfbc2d2584ae",
    "c4f3bde85b3640882edc7935d7c60a545bf281bb8ba837c3d357c74db4bee48d",
    "e3e9304c86300a183627b34fc91ddc31632c8dd5cc814ea22c57578a079040a5",
    "5dc6dbdbb388295540f3da3cf3cde4685f270353b01e1f636404e2756ec8ea7e",
    "88132fda39d9d4227e1a276dfc26d722b2a9ca92dbd91c887a1005a5a002f149",
    "32d5fba464a5899eb8620a6d273df274deb421bfc28688826f40ae2443f027bd",
    // Swapped plaintext XML held-out pairs (Yamaha MT15, WR155, GM Silverado P01)
    "ab5eaee5e784389a9560e625b27b4c318d70664add1cbd51fd47f551f3c5385a",
    "467a0dd0c004324d45ac6a803373ccfef2b96e5f66e2b60cba77d7132fb5e66c",
    "e4ff426aa05932c9539168fe3ca91183642a9613e4ce7663afd0c7af0f576c81",
    "7801a096050852fb5a13d6bc4625b08e9c1b7f36ac20655a6bebce6909c7285e",
    "52b14bd4e7683571cdfef6419eb6d7d84f17baa0ec408dd20ce4d4e2f0b42cfc",
    "9e76a0cafd7cf0760f93aceb0a15ac15a2a832fa9f5de907eac66a8272c38a05",
];

const TRAIN_XDF_PAIRS: &[(&str, &str)] = &[
    // Honda (strictly disjoint part numbers from 5 held-out Honda pairs)
    ("01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K0F-A01.bin", "01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K0F-A01.xdf"),
    ("01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-911.bin", "01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-911.xdf"),
    ("01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-B13.bin", "01_MOTORCYCLES/HONDA/MINI_MOTO_GROM_MONKEY/38770-K26-B13.xdf"),
    ("01_MOTORCYCLES/HONDA/MATIC_BEAT_SCOOPY_GENIO/HONDA_SCOOPY_I_K16_901_48KB_ORI.bin", "01_MOTORCYCLES/HONDA/MATIC_BEAT_SCOOPY_GENIO/Honda_38770-K16-901_Scoopy_64KB.xdf"),
    ("01_MOTORCYCLES/HONDA/UNDERBONE_SONIC_GTR_SUPRA_WAVE/HONDA_WAVE_REVO_110I_38770_K03_H01_64KB_ORI.bin", "01_MOTORCYCLES/HONDA/UNDERBONE_SONIC_GTR_SUPRA_WAVE/HONDA_38770-K03-H01_Wave_110i_(2019-2020).xdf"),
    ("01_MOTORCYCLES/HONDA/UNDERBONE_SONIC_GTR_SUPRA_WAVE/HONDA_SUPRA_X_125_38770_KYZ_T41_64KB_ORI.bin", "01_MOTORCYCLES/HONDA/UNDERBONE_SONIC_GTR_SUPRA_WAVE/HONDA_38770-KYZ-T41_Wave_125i_ปลาวาฬ_(2012-2017).xdf"),
    ("01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MKH-D22.bin", "01_MOTORCYCLES/HONDA/MATIC_VARIO_PCX_ADV/HONDA_38770-MKH-D22_X-ADV_750___Forza_750___NC750X_(2017-2024).xdf"),
    ("01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR-38770-K64-ND1_BIN.bin", "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-ND1_PUBLIC_v1.xdf"),
    // Suzuki RH850 (disjoint from 48L20-EU, 48L30, 5JCZSNC0, 41G00)
    ("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L00.bin", "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L00.xdf"),
    ("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L10-US.bin", "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L10-US.xdf"),
    ("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.bin", "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.xdf"),
    // Automotive Bosch M3.8.3 / ME7.1 / Volvo ME7 (non-50WRHJ) / BMW MS43 / GM Delco
    ("02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.bin", "02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.xdf"),
    ("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002_stock_MAP_5120.bin", "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_B5_S4_A4_18T_ME7/8D0907551M-20190711.xdf"),
    ("02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50GPHJ-51GPPVD0-MAN-FWD-EU.bin", "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50GPHJ.xdf"),
    ("02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/40LNHJ-EBLNCVD0-MAN-AWD-EU-BLDC.bin", "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/40LNHJ.xdf"),
    ("02_CARS/BMW/SIEMENS_MS43/Siemens_MS43_MS430069_E46_M54B22_EU4_LHD.bin", "02_CARS/BMW/SIEMENS_MS43/Siemens_MS43_MS430069_ENG_512K_v1.16.xdf"),
    ("02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/000021571DAA01_original.bin", "02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/000021571DAA01.xdf"),
    ("02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55508C05_b58o1_original.bin", "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55508C05.xdf"),
    ("02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/12587603_1GYEC63T64R228179.bin", "02_CARS/GM_CHEVROLET/GM_LS_V8_P01_P59_CORVETTE_CAMARO_SILVERADO/No Password - Operating System 12587603 - 1Mb PCM - 2004 model year.xdf"),
];

const TRAIN_KP_PAIRS: &[(&str, &str)] = &[
    ("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002_stock_MAP_5120.bin", "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M.kp"),
];

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn assert_not_heldout(label: &str, bytes: &[u8]) {
    let digest = sha256_hex(bytes);
    assert!(
        !HELDOUT_SHAS.contains(&digest.as_str()),
        "DATA LEAKAGE BLOCKED: {label} matches held-out SHA-256 {digest}"
    );
}

fn main() {
    let db_env = std::env::var("ECU_MASTER_DB").expect("Set ECU_MASTER_DB to the local ECU corpus root");
    let db_root = Path::new(&db_env);
    assert!(db_root.exists(), "Missing {db_env}");

    let mut loaded: Vec<(Definitions, Vec<u8>)> = Vec::new();

    for &(bin_rel, xdf_rel) in TRAIN_XDF_PAIRS {
        let bin_path = db_root.join(bin_rel);
        let xdf_path = db_root.join(xdf_rel);
        if !bin_path.exists() || !xdf_path.exists() {
            eprintln!("SKIP missing train pair: {bin_rel}");
            continue;
        }
        let bin_bytes = std::fs::read(&bin_path).expect("read train bin");
        let xdf_bytes = std::fs::read(&xdf_path).expect("read train xdf");
        assert_not_heldout(bin_rel, &bin_bytes);
        assert_not_heldout(xdf_rel, &xdf_bytes);
        let xdf_str = String::from_utf8_lossy(&xdf_bytes);
        match parse_xdf_full(&xdf_str) {
            Ok(defs) => {
                println!("TRAIN XDF: {:4} maps | {xdf_rel}", defs.maps.len());
                loaded.push((defs, bin_bytes));
            }
            Err(e) => eprintln!("SKIP parse error {xdf_rel}: {e}"),
        }
    }

    for &(bin_rel, kp_rel) in TRAIN_KP_PAIRS {
        let bin_path = db_root.join(bin_rel);
        let kp_path = db_root.join(kp_rel);
        if !bin_path.exists() || !kp_path.exists() {
            continue;
        }
        let bin_bytes = std::fs::read(&bin_path).expect("read train kp bin");
        let kp_bytes = std::fs::read(&kp_path).expect("read train kp");
        assert_not_heldout(bin_rel, &bin_bytes);
        assert_not_heldout(kp_rel, &kp_bytes);
        if let Ok(defs) = kp_to_definitions(&kp_bytes) {
            println!("TRAIN KP:  {:4} maps | {kp_rel}", defs.maps.len());
            loaded.push((defs, bin_bytes));
        }
    }

    assert!(!loaded.is_empty(), "No train pairs loaded!");
    let borrowed: Vec<(&Definitions, Option<&[u8]>)> =
        loaded.iter().map(|(d, b)| (d, Some(b.as_slice()))).collect();

    let opts = DistillOptions {
        group_name: "Distilled ECU Rulepack V3".to_string(),
        min_support: 2,
        base_priority: 150,
        include_curves: true,
        include_generic_cross_family: true,
        max_rules_per_group: Some(24),
    };
    let (db, report) = distill_rules_from_definitions(&borrowed, &opts);
    let json = serde_json::to_string(&db).expect("serialize distilled V3 json");
    let out_path = Path::new("crates/kivi-scanner/data/rulepack_v3_distilled.json");
    std::fs::write(out_path, &json).expect("write rulepack_v3_distilled.json");
    println!(
        "WROTE {} ({} bytes) | groups={} rules={} inspected={} accepted={} skipped_flat={} unmapped={}",
        out_path.display(),
        json.len(),
        db.groups.len(),
        report.rules_generated,
        report.maps_inspected,
        report.maps_accepted,
        report.skipped_flat,
        report.skipped_unmapped_role
    );
}
