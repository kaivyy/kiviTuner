//! Ported from `ecu_engine_rust::flashing::vid_block`.
//!
//! Pure byte-level protocol logic: builders, parsers, encoders, state machines.
//! No I/O, no device access, no `unsafe`. Transport is the caller's concern.
//!
//! Verified by unit tests with hand-derived expectations. **Not** validated
//! against a physical ECU; no such claim is made.

/// Vehicle Identity Data container.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleIdentityData {
    pub vin: String,
    pub axle_ratio: f64,
    pub tire_revs_per_mile: u16,
    pub immobilizer_keys: [u8; 8],
    pub options_mask: u32,
    pub raw_payload: Vec<u8>,
}

/// Vehicle Identity Data (VID) Block Scanner and Grafting Engine.
pub struct VehicleIdentityBlockManager;

impl VehicleIdentityBlockManager {
    /// 3-byte signature preceding standard VID blocks: `0x56 0x49 0x44` ("VID").
    pub const VID_MAGIC: [u8; 3] = [0x56, 0x49, 0x44];

    /// Check whether a 17-byte slice complies with ISO 3779 VIN specifications
    /// (Alphanumeric excluding I, O, Q).
    pub fn is_valid_iso3779_vin(slice: &[u8]) -> bool {
        if slice.len() != 17 {
            return false;
        }
        for &b in slice {
            let is_digit = b.is_ascii_digit();
            let is_valid_alpha = b.is_ascii_uppercase() && b != b'I' && b != b'O' && b != b'Q';
            if !is_digit && !is_valid_alpha {
                return false;
            }
        }
        true
    }

    /// Search raw ROM buffer for a valid 17-character ISO 3779 VIN string.
    pub fn locate_vin(rom: &[u8]) -> Option<(usize, String)> {
        if rom.len() < 17 {
            return None;
        }
        for i in 0..=rom.len() - 17 {
            let candidate = &rom[i..i + 17];
            if Self::is_valid_iso3779_vin(candidate) {
                if let Ok(vin_str) = std::str::from_utf8(candidate) {
                    return Some((i, vin_str.to_string()));
                }
            }
        }
        None
    }

    /// Locate VID block by scanning for the "VID" magic signature.
    pub fn locate_vid_block(rom: &[u8]) -> Option<usize> {
        if rom.len() < 64 {
            return None;
        }
        for i in 0..=rom.len() - 64 {
            if rom[i..i + 3] == Self::VID_MAGIC {
                return Some(i);
            }
        }
        None
    }

    /// Extract structured VID parameters from the identified offset.
    pub fn extract_vid_data(rom: &[u8], offset: usize) -> Result<VehicleIdentityData, &'static str> {
        let Some(end) = offset.checked_add(64) else {
            return Err("VID block offset overflows");
        };
        if end > rom.len() {
            return Err("VID block offset out of bounds");
        }

        let slice = &rom[offset..end];
        let vin_bytes = &slice[4..21];
        let vin = std::str::from_utf8(vin_bytes)
            .map_err(|_| "Invalid UTF-8 in VIN field")?
            .to_string();

        let axle_ratio_raw = u16::from_be_bytes([slice[22], slice[23]]) as f64;
        let axle_ratio = axle_ratio_raw / 100.0;

        let tire_revs_per_mile = u16::from_be_bytes([slice[24], slice[25]]);

        let mut immo_keys = [0u8; 8];
        immo_keys.copy_from_slice(&slice[26..34]);

        let options_mask = u32::from_be_bytes([slice[34], slice[35], slice[36], slice[37]]);

        Ok(VehicleIdentityData {
            vin,
            axle_ratio,
            tire_revs_per_mile,
            immobilizer_keys: immo_keys,
            options_mask,
            raw_payload: slice.to_vec(),
        })
    }

    /// Automatically transfer and graft vehicle identity from Stock ROM to Tuned ROM.
    pub fn auto_transfer_vid(stock_rom: &[u8], tuned_rom: &mut [u8]) -> Result<usize, &'static str> {
        // 1. Locate VID block in stock ROM
        let stock_offset = Self::locate_vid_block(stock_rom)
            .or_else(|| Self::locate_vin(stock_rom).map(|(off, _)| off.saturating_sub(4)))
            .ok_or("Could not locate vehicle identity block in stock ROM")?;

        // 2. Locate destination VID block in tuned ROM
        let tuned_offset = Self::locate_vid_block(tuned_rom)
            .or_else(|| Self::locate_vin(tuned_rom).map(|(off, _)| off.saturating_sub(4)))
            .ok_or("Could not locate vehicle identity destination in tuned ROM")?;

        // 3. Extract stock identity
        let vid = Self::extract_vid_data(stock_rom, stock_offset)?;

        // 4. Graft 64-byte payload into tuned ROM
        let Some(tuned_end) = tuned_offset.checked_add(64) else {
            return Err("Destination VID offset overflows");
        };
        if tuned_end > tuned_rom.len() {
            return Err("Destination ROM capacity insufficient for VID graft");
        }
        tuned_rom[tuned_offset..tuned_end].copy_from_slice(&vid.raw_payload);

        Ok(tuned_offset)
    }
}

/// Decoded ISO 3779 Vehicle Identification Number metadata.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VinDecodeInfo {
    pub vin: String,
    pub wmi: String,
    pub manufacturer: String,
    pub region: String,
    pub model_year: Option<u16>,
    pub plant_code: char,
    pub serial: String,
    pub check_digit_valid: bool,
}

fn vin_transliterate(b: u8) -> Option<u32> {
    Some(match b {
        b'0'..=b'9' => (b - b'0') as u32,
        b'A' | b'J' => 1,
        b'B' | b'K' | b'S' => 2,
        b'C' | b'L' | b'T' => 3,
        b'D' | b'M' | b'U' => 4,
        b'E' | b'N' | b'V' => 5,
        b'F' | b'W' => 6,
        b'G' | b'P' | b'X' => 7,
        b'H' | b'Y' => 8,
        b'R' | b'Z' => 9,
        _ => return None,
    })
}

/// Verifies the ISO 3779 position-9 check digit (modulo-11 weighted sum, `10 -> 'X'`).
pub fn verify_iso3779_check_digit(vin: &str) -> bool {
    let trimmed = vin.trim();
    let bytes = trimmed.as_bytes();
    if !VehicleIdentityBlockManager::is_valid_iso3779_vin(bytes) {
        return false;
    }
    const WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];
    let mut sum = 0u32;
    for (i, &b) in bytes.iter().enumerate() {
        let Some(val) = vin_transliterate(b) else {
            return false;
        };
        sum = sum.saturating_add(val * WEIGHTS[i]);
    }
    let expected = match sum % 11 {
        10 => b'X',
        rem => b'0' + (rem as u8),
    };
    bytes[8] == expected
}

fn vin_region_from_char(c: u8) -> &'static str {
    match c {
        b'A'..=b'H' => "Africa",
        b'J'..=b'R' => "Asia",
        b'S'..=b'Z' => "Europe",
        b'1'..=b'5' | b'7' => "North America",
        b'6' => "Oceania",
        b'8' | b'9' => "South America",
        _ => "Unknown",
    }
}

fn vin_manufacturer_from_wmi(wmi: &str) -> &'static str {
    let w2 = &wmi[..2];
    match wmi {
        "WVW" | "WVG" | "WV1" | "WV2" | "3VW" | "1VW" | "9BW" => "Volkswagen",
        "WAU" | "WUA" | "WA1" | "TRU" => "Audi",
        "WBA" | "WBS" | "WBY" | "4US" | "5UX" | "WBX" => "BMW",
        "WMW" => "MINI (BMW)",
        "WDB" | "WDD" | "WDC" | "WDF" | "WMX" | "4JG" | "55S" => "Mercedes-Benz",
        "WP0" | "WP1" => "Porsche",
        "W0L" | "W0V" | "VSX" => "Opel / Vauxhall",
        "TMB" => "Skoda",
        "VSS" => "SEAT",
        "ZFA" => "Fiat",
        "ZAR" => "Alfa Romeo",
        "ZAM" => "Maserati",
        "ZFF" => "Ferrari",
        "VF3" | "VR3" => "Peugeot",
        "VF7" | "VR7" => "Citroen",
        "VF1" => "Renault",
        "YV1" | "YV4" | "7JR" => "Volvo",
        "JF1" | "JF2" | "4S3" | "4S4" => "Subaru (Fuji Heavy Industries)",
        "JHM" | "JH2" | "JH4" | "1HG" | "2HG" | "5J6" | "MLH" => "Honda / Acura",
        "JTD" | "JTE" | "JTH" | "JTK" | "JTM" | "JTN" | "4T1" | "5TD" => "Toyota / Lexus",
        "JN1" | "JN3" | "JN6" | "JN8" | "1N4" | "5N1" => "Nissan / Infiniti",
        "JM1" | "JMZ" | "3MZ" => "Mazda",
        "JA3" | "JA4" | "JMB" | "4A3" => "Mitsubishi",
        "JS1" | "JS2" | "JS3" | "JSA" => "Suzuki",
        "JYA" | "JY3" | "JY4" | "MH3" => "Yamaha",
        "JKA" | "JKB" | "JK1" | "MH4" => "Kawasaki",
        "KMH" | "KNA" | "KNM" | "5NP" => "Hyundai / Kia",
        "1FA" | "1FB" | "1FC" | "1FD" | "1FM" | "1FT" | "2FM" | "3FA" | "6FP" | "WF0" => "Ford",
        "1G1" | "1G2" | "1G3" | "1G6" | "1GC" | "1GM" | "2G1" | "3G1" | "1GT" => "General Motors",
        "1C3" | "1C4" | "1C6" | "2C3" | "3C4" => "Chrysler / Dodge / Jeep",
        "ZDM" => "Ducati",
        "VBK" => "KTM",
        "ZD4" => "Aprilia",
        "SMT" => "Triumph",
        _ => match w2 {
            "WV" | "1V" | "3V" => "Volkswagen Group",
            "WA" => "Audi",
            "WB" => "BMW",
            "WD" => "Mercedes-Benz",
            "WF" | "1F" | "2F" | "3F" | "6F" => "Ford Motor Company",
            "1G" | "2G" | "3G" => "General Motors",
            "JH" | "1H" | "2H" | "5J" | "ML" => "Honda",
            "JF" | "4S" => "Subaru",
            "JT" | "4T" | "5T" => "Toyota",
            "JN" | "1N" | "5N" => "Nissan",
            "JS" => "Suzuki",
            "JY" | "MH" => "Yamaha / ASEAN OEM",
            "KM" | "KN" => "Hyundai / Kia",
            s if s.starts_with('S') && s.as_bytes()[1].is_ascii_uppercase() => "UK Manufacturer",
            _ => "Unknown OEM",
        },
    }
}

fn vin_model_year(code: u8, pos7: u8) -> Option<u16> {
    const YEARS: &[u8] = b"ABCDEFGHJKLMNPRSTVWXY123456789";
    let idx = YEARS.iter().position(|&c| c == code)?;
    let base = if pos7.is_ascii_alphabetic() { 2010u16 } else { 1980u16 };
    Some(base + idx as u16)
}

/// Decodes WMI manufacturer, world region, model year, and ISO 3779 check-digit validity.
pub fn decode_iso3779_vin(vin: &str) -> Result<VinDecodeInfo, &'static str> {
    let trimmed = vin.trim();
    let bytes = trimmed.as_bytes();
    if !VehicleIdentityBlockManager::is_valid_iso3779_vin(bytes) {
        return Err("Invalid ISO 3779 VIN format (must be 17 ASCII chars excluding I, O, Q)");
    }
    let wmi = &trimmed[0..3];
    Ok(VinDecodeInfo {
        vin: trimmed.to_string(),
        wmi: wmi.to_string(),
        manufacturer: vin_manufacturer_from_wmi(wmi).to_string(),
        region: vin_region_from_char(bytes[0]).to_string(),
        model_year: vin_model_year(bytes[9], bytes[6]),
        plant_code: bytes[10] as char,
        serial: trimmed[11..17].to_string(),
        check_digit_valid: verify_iso3779_check_digit(trimmed),
    })
}
