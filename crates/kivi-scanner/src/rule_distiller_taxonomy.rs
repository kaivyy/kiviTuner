//! Clean-room semantic taxonomy and multi-format adapters (`A2L`, `DAMOS`, `KP`)
//! shared by [`crate::rule_distiller`].

use crate::a2l_parse::A2lDocument;
use crate::damos_parse::DamosDocument;
use crate::kp_parse::{parse_kp_any, KpParsedAny, MapPack};
use kivi_core::types::{DType, Endian};
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::model::{Definitions, MapDef, Scaling};

#[derive(Debug, Clone, Copy)]
pub(crate) struct RoleSpec {
    pub key: &'static str,
    pub role_name: &'static str,
    pub category: &'static str,
    pub default_unit: &'static str,
    pub default_decimals: u8,
    pub priority_boost: u32,
}

const ROLE_SPECS: &[RoleSpec] = &[
    RoleSpec { key: "fuel_iap", role_name: "Suspected Main Fuel (IAP)", category: "Fuel & Injection", default_unit: "raw", default_decimals: 0, priority_boost: 16 },
    RoleSpec { key: "fuel_tps", role_name: "Suspected Main Fuel (TPS)", category: "Fuel & Injection", default_unit: "raw", default_decimals: 0, priority_boost: 16 },
    RoleSpec { key: "lambda_target", role_name: "Suspected Lambda / AFR Target", category: "Fuel & Injection", default_unit: "AFR", default_decimals: 2, priority_boost: 14 },
    RoleSpec { key: "injector_comp", role_name: "Suspected Injector Compensation", category: "Fuel & Injection", default_unit: "ms", default_decimals: 2, priority_boost: 10 },
    RoleSpec { key: "fuel_trim", role_name: "Suspected Fuel Trim / Compensation", category: "Fuel & Injection", default_unit: "%", default_decimals: 1, priority_boost: 9 },
    RoleSpec { key: "fuel_main", role_name: "Suspected Main Fuel Map", category: "Fuel & Injection", default_unit: "raw", default_decimals: 1, priority_boost: 12 },
    RoleSpec { key: "spark_dwell", role_name: "Suspected Ignition Dwell Time", category: "Ignition & Timing", default_unit: "ms", default_decimals: 2, priority_boost: 10 },
    RoleSpec { key: "knock_retard", role_name: "Suspected Knock / Ignition Retard", category: "Ignition & Timing", default_unit: "deg", default_decimals: 1, priority_boost: 9 },
    RoleSpec { key: "spark_main", role_name: "Suspected Ignition / Spark Advance", category: "Ignition & Timing", default_unit: "deg", default_decimals: 1, priority_boost: 14 },
    RoleSpec { key: "ve_airflow", role_name: "Suspected VE / Airflow / Load Map", category: "Airflow & Load", default_unit: "%", default_decimals: 1, priority_boost: 11 },
    RoleSpec { key: "maf_cal", role_name: "Suspected MAF / Intake Sensor Curve", category: "Airflow & Load", default_unit: "kg/h", default_decimals: 1, priority_boost: 10 },
    RoleSpec { key: "boost_target", role_name: "Suspected Boost / Wastegate Control", category: "Boost & Turbo", default_unit: "mbar", default_decimals: 1, priority_boost: 13 },
    RoleSpec { key: "torque_driver", role_name: "Suspected Torque / Driver Wish Map", category: "Torque & Driveability", default_unit: "Nm", default_decimals: 1, priority_boost: 12 },
    RoleSpec { key: "throttle_dbw", role_name: "Suspected Throttle / DBW / ETV Map", category: "Torque & Driveability", default_unit: "%", default_decimals: 1, priority_boost: 12 },
    RoleSpec { key: "idle_control", role_name: "Suspected Idle / ISC Control", category: "Idle & Thermal", default_unit: "RPM", default_decimals: 0, priority_boost: 9 },
    RoleSpec { key: "temp_comp", role_name: "Suspected Temperature / Fan Compensation", category: "Idle & Thermal", default_unit: "deg C", default_decimals: 1, priority_boost: 8 },
    RoleSpec { key: "vvt_cam", role_name: "Suspected Cam / VVT / VVA Timing", category: "Valvetrain & Exhaust", default_unit: "deg", default_decimals: 1, priority_boost: 11 },
    RoleSpec { key: "exhaust_valve", role_name: "Suspected Exhaust Valve / Purge Map", category: "Valvetrain & Exhaust", default_unit: "%", default_decimals: 1, priority_boost: 8 },
    RoleSpec { key: "quickshifter", role_name: "Suspected Gear / Quickshifter Map", category: "Quickshifter & Gear", default_unit: "raw", default_decimals: 0, priority_boost: 8 },
    RoleSpec { key: "traction_control", role_name: "Suspected Traction / Wheelie Control", category: "Traction Control", default_unit: "%", default_decimals: 1, priority_boost: 9 },
    RoleSpec { key: "limiter_curve", role_name: "Suspected RPM / Speed Limiter Curve", category: "Limiters & Protection", default_unit: "RPM", default_decimals: 0, priority_boost: 10 },
];

fn spec_by_key(key: &str) -> Option<RoleSpec> {
    ROLE_SPECS.iter().copied().find(|s| s.key == key)
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

pub(crate) fn classify_map_semantic(map: &MapDef) -> Option<RoleSpec> {
    let hay = format!(
        "{} {} {}",
        map.name.to_ascii_lowercase(),
        map.category.to_ascii_lowercase(),
        map.scaling.unit.to_ascii_lowercase()
    );
    if hay.contains("iap") && contains_any(&hay, &["fuel", "ve", "inj", "cyl"]) {
        return spec_by_key("fuel_iap");
    }
    if contains_any(&hay, &["alpha-n", "alpha n", "tps fuel"])
        || (hay.contains("tps") && contains_any(&hay, &["fuel", "inj"]))
    {
        return spec_by_key("fuel_tps");
    }
    if contains_any(&hay, &["lambda", "afr", "o2 target", "stoich", "lamfa"]) {
        return spec_by_key("lambda_target");
    }
    if contains_any(&hay, &["deadtime", "dead time", "injector", "krkte", "tvub"]) {
        return spec_by_key("injector_comp");
    }
    if contains_any(&hay, &["warmup", "warm-up", "enrichment", "trim", "comp", "accel pump"])
        && contains_any(&hay, &["fuel", "inj", "warm", "start", "crank", "accel"])
    {
        return spec_by_key("fuel_trim");
    }
    if contains_any(&hay, &["dwell", "coil charge", "ign time"]) {
        return spec_by_key("spark_dwell");
    }
    if contains_any(&hay, &["knock", "detonat"]) || (hay.contains("retard") && contains_any(&hay, &["ign", "spark", "tc"])) {
        return spec_by_key("knock_retard");
    }
    if contains_any(&hay, &["ign", "spark", "timing", "advance", "kfzw", "zwgru", "angle"]) && !hay.contains("cam") {
        return spec_by_key("spark_main");
    }
    if contains_any(&hay, &["boost", "turbo", "wastegate", "ldrxn", "kfmirl", "n75", "map limit"]) {
        return spec_by_key("boost_target");
    }
    if contains_any(&hay, &["torque", "driver wish", "kfmiop", "mdver", "load target"]) {
        return spec_by_key("torque_driver");
    }
    if contains_any(&hay, &["dbw", "etv", "etc", "throttle plate", "pedal", "kfped", "e-gas"]) {
        return spec_by_key("throttle_dbw");
    }
    if contains_any(&hay, &["vvt", "vva", "cam", "vanos", "intake phase", "exhaust phase"]) {
        return spec_by_key("vvt_cam");
    }
    if contains_any(&hay, &["quickshift", "qs ", "gear ", "shift cut"]) {
        return spec_by_key("quickshifter");
    }
    if contains_any(&hay, &["traction", "wheelie", "tc ", "slip target"]) {
        return spec_by_key("traction_control");
    }
    if contains_any(&hay, &["rev limit", "speed limit", "vmax", "nmax", "limiter", "cut rpm"]) {
        return spec_by_key("limiter_curve");
    }
    if contains_any(&hay, &["idle", "isc", "iac", "stepper"]) {
        return spec_by_key("idle_control");
    }
    if contains_any(&hay, &["maf", "hfm", "mlhfm"]) {
        return spec_by_key("maf_cal");
    }
    if contains_any(&hay, &["fan ", "ect", "coolant", "iat", "thermostat"]) {
        return spec_by_key("temp_comp");
    }
    if contains_any(&hay, &["checksum", "vin", "serial", "dtc", "fault code", "diagnostic", "diag_"]) {
        return None;
    }
    if contains_any(&hay, &["exv", "exhaust valve", "set valve", "egr", "pair", "o2 heater", "wgdc", "wastegate"]) {
        return spec_by_key("exhaust_valve");
    }
    if contains_any(&hay, &["ve ", "main ve", "b0101", "b0102", "volumetric", "airflow", "air mass", "filling", "alpha-n", "smoke limiter"]) {
        return spec_by_key("ve_airflow");
    }
    if contains_any(&hay, &["fuel", "inj", "pw ", "pulsewidth", "ti_", "cranking", "prime", "driver wish", "fahrerwunsch"]) {
        return spec_by_key("fuel_main");
    }
    if contains_any(&hay, &["iga_", "kfzw", "spark", "ign ", "ignition", "advance", "timing", "dwell"]) {
        return spec_by_key("spark_main");
    }
    None
}

pub(crate) fn sanitize_unit(raw: &str, default_unit: &'static str) -> &'static str {
    let u = raw.trim().to_ascii_lowercase();
    if u.is_empty() {
        return default_unit;
    }
    if u.contains("rpm") {
        "RPM"
    } else if u.contains("afr") {
        "AFR"
    } else if u.contains("lam") {
        "lambda"
    } else if u.contains("deg") || u.contains('°') || u == "ca" || u == "kw" {
        if u.contains('c') && (u.contains("deg") || u.contains('°')) {
            "deg C"
        } else {
            "deg"
        }
    } else if u.contains("mbar") || u.contains("hpa") {
        "mbar"
    } else if u.contains("kpa") {
        "kPa"
    } else if u.contains("bar") {
        "bar"
    } else if u.contains("nm") {
        "Nm"
    } else if u.contains("kg/h") {
        "kg/h"
    } else if u.contains("ms") {
        "ms"
    } else if u.contains("us") || u.contains("µs") {
        "us"
    } else if u.contains('%') || u.contains("pct") {
        "%"
    } else if u == "v" || u.contains("volt") {
        "V"
    } else {
        default_unit
    }
}

pub fn extract_linear_factor_offset(equation: &str) -> (f64, f64) {
    let eq = equation.trim();
    if eq.is_empty() || eq.eq_ignore_ascii_case("x") {
        return (1.0, 0.0);
    }
    let Ok(f0) = evaluate_scaling(eq, 0.0) else {
        return (1.0, 0.0);
    };
    let Ok(f500) = evaluate_scaling(eq, 500.0) else {
        return (1.0, 0.0);
    };
    let Ok(f1000) = evaluate_scaling(eq, 1000.0) else {
        return (1.0, 0.0);
    };
    if !f0.is_finite() || !f500.is_finite() || !f1000.is_finite() {
        return (1.0, 0.0);
    }
    let mid_expected = 0.5 * (f0 + f1000);
    if (f500 - mid_expected).abs() > 1e-3 * f1000.abs().max(1.0) {
        return (1.0, 0.0);
    }
    let factor = (f1000 - f0) / 1000.0;
    if !factor.is_finite() || factor.abs() < 1e-9 {
        return (1.0, 0.0);
    }
    let round_sig = |v: f64| -> f64 { (v * 1_000_000.0).round() / 1_000_000.0 };
    (round_sig(factor), round_sig(f0))
}

pub fn a2l_to_definitions(doc: &A2lDocument, rom_len: Option<usize>) -> Definitions {
    let tr = rom_len.and_then(|len| doc.build_translator_for_rom(len));
    doc.to_definitions(tr.as_ref())
}

pub fn damos_to_definitions(doc: &DamosDocument, base_offset: Option<u32>) -> Definitions {
    doc.to_definitions(base_offset)
}

pub fn kp_to_definitions(data: &[u8]) -> Result<Definitions, String> {
    match parse_kp_any(data)? {
        KpParsedAny::Binary(bin) => Ok(bin.to_definitions()),
        KpParsedAny::PlaintextAr(pack) => Ok(plaintext_kp_to_definitions(&pack)),
    }
}

fn plaintext_kp_to_definitions(pack: &MapPack) -> Definitions {
    let mut defs = Definitions::default();
    for (i, m) in pack.maps.iter().enumerate() {
        defs.maps.push(MapDef {
            id: format!("kp_{i}_{:x}", m.address),
            name: m.name.clone(),
            category: "Imported KP".to_string(),
            address: m.address as usize,
            rows: 1,
            cols: 1,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: m.unit.clone(),
                decimals: 1,
            },
            ..Default::default()
        });
    }
    defs
}
