//! Shared OBD-II / Bosch Diagnostic Trouble Code (DTC) primitives.

/// Standard OBD-II DTC Category Prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtcCategory {
    Powertrain, // 'P'
    Chassis,    // 'C'
    Body,       // 'B'
    Network,    // 'U'
}

/// Structured Diagnostic Trouble Code Representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtcCode {
    pub category: DtcCategory,
    pub is_standard: bool, // 0/2 = SAE standard, 1/3 = Manufacturer/reserved
    pub sub_category: u8,  // Exact 2-bit second digit (0..=3)
    pub code_hex: u16,     // e.g. 0x0420 for P0420 (Catalyst System Efficiency)
}

impl std::fmt::Display for DtcCode {
    /// Format DTC to standard 5-character string (e.g. "P0420").
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let prefix = match self.category {
            DtcCategory::Powertrain => 'P',
            DtcCategory::Chassis => 'C',
            DtcCategory::Body => 'B',
            DtcCategory::Network => 'U',
        };
        let digit2 = (b'0' + (self.sub_category & 3)) as char;
        let low_digits = format!("{:03X}", self.code_hex & 0x0FFF);
        write!(f, "{}{}{}", prefix, digit2, &low_digits[low_digits.len() - 3..])
    }
}

impl DtcCode {

    /// Parse DTC from raw packed big-endian SAE J2012 byte pair `[hi, lo]`.
    pub fn from_be_bytes(hi: u8, lo: u8) -> Self {
        let category = match (hi >> 6) & 0x03 {
            0 => DtcCategory::Powertrain,
            1 => DtcCategory::Chassis,
            2 => DtcCategory::Body,
            _ => DtcCategory::Network,
        };
        let sub_category = (hi >> 4) & 0x03;
        let is_standard = sub_category == 0 || sub_category == 2;
        let code_hex = (((hi & 0x0F) as u16) << 8) | (lo as u16);
        Self {
            category,
            is_standard,
            sub_category,
            code_hex,
        }
    }

    /// Parse DTC from raw packed 16-bit SAE J2012 word (`((hi as u16) << 8) | (lo as u16)`).
    pub fn from_u16(word: u16) -> Self {
        Self::from_be_bytes((word >> 8) as u8, (word & 0xFF) as u8)
    }

    /// Parse DTC from big-endian SAE J2012 byte pair, returning `None` for empty `[0x00, 0x00]`.
    pub fn from_be_bytes_nonzero(hi: u8, lo: u8) -> Option<Self> {
        if hi == 0 && lo == 0 {
            None
        } else {
            Some(Self::from_be_bytes(hi, lo))
        }
    }

    /// Parse DTC from standard 5-character string (e.g. "P0100").
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let trimmed = text.trim();
        let mut chars = trimmed.chars();
        let Some(c0) = chars.next() else {
            return Err("DTC code must be exactly 5 characters (e.g. 'P0420')");
        };
        let Some(digit2) = chars.next() else {
            return Err("DTC code must be exactly 5 characters (e.g. 'P0420')");
        };
        if chars.as_str().len() != 3 || !trimmed.is_ascii() {
            return Err("DTC code must be exactly 5 characters (e.g. 'P0420')");
        }

        let category = match c0.to_ascii_uppercase() {
            'P' => DtcCategory::Powertrain,
            'C' => DtcCategory::Chassis,
            'B' => DtcCategory::Body,
            'U' => DtcCategory::Network,
            _ => return Err("Invalid DTC prefix, must be P, C, B, or U"),
        };

        let (is_standard, sub_category) = match digit2 {
            '0' => (true, 0),
            '1' => (false, 1),
            '2' => (true, 2),
            '3' => (false, 3),
            _ => return Err("Invalid DTC second digit"),
        };

        let hex_val = u16::from_str_radix(&trimmed[2..], 16)
            .map_err(|_| "Invalid hex digits in DTC")?;

        Ok(Self {
            category,
            is_standard,
            sub_category,
            code_hex: hex_val,
        })
    }
}

/// DTC Configuration Switch State (Bosch / OEM Fault Configuration Byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DtcSwitchState {
    Disabled = 0x00,           // DTC Delete: ECU completely ignores fault, no freeze frame, no MIL
    ActiveNoMil = 0x01,        // Stored silently without lighting Check Engine Lamp
    ActiveMilTwoTrip = 0x02,   // Lights MIL after 2 consecutive drive cycles
    ActiveMilImmediate = 0x03, // Lights MIL immediately on first failure
}

/// Fault Debounce Integrator Model.
///
/// Prevents false positive fault triggers due to transient sensor noise.
pub struct FaultDebounceIntegrator {
    pub fault_counter: i32,
    pub trip_threshold: i32,  // Counter threshold to trigger fault (e.g. +40 cycles)
    pub clear_threshold: i32, // Counter threshold to clear fault (e.g. -40 cycles)
}

impl Default for FaultDebounceIntegrator {
    fn default() -> Self {
        Self {
            fault_counter: 0,
            trip_threshold: 40,
            clear_threshold: -40,
        }
    }
}

impl FaultDebounceIntegrator {
    /// Update debounce integrator with symptom status.
    /// Returns true if fault should be locked in freeze frame.
    pub fn update(&mut self, symptom_active: bool) -> bool {
        if symptom_active {
            self.fault_counter = (self.fault_counter + 1).min(self.trip_threshold + 5);
        } else {
            self.fault_counter = (self.fault_counter - 1).max(self.clear_threshold - 5);
        }
        self.fault_counter >= self.trip_threshold
    }

    pub fn reset(&mut self) {
        self.fault_counter = 0;
    }
}

/// DTC Switch Matrix Manager ("DTC Delete Engine").
pub struct DtcSwitchMatrix;

impl DtcSwitchMatrix {
    /// Apply a DTC Delete patch: sets the corresponding configuration byte to 0x00 (Disabled).
    pub fn patch_dtc_disable(
        rom: &mut [u8],
        switch_address: usize,
    ) -> Result<(), &'static str> {
        if switch_address >= rom.len() {
            return Err("DTC switch address exceeds ROM size");
        }
        rom[switch_address] = DtcSwitchState::Disabled as u8;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_be_bytes_and_u16_roundtrip_j2012() {
        assert_eq!(DtcCode::from_be_bytes(0x04, 0x20).to_string(), "P0420");
        assert_eq!(DtcCode::from_be_bytes(0xC1, 0x00).to_string(), "U0100");
        assert_eq!(DtcCode::from_be_bytes(0x52, 0x34).to_string(), "C1234");
        assert_eq!(DtcCode::from_be_bytes(0xAA, 0xBC).to_string(), "B2ABC");
        assert_eq!(DtcCode::from_u16(0x0171).to_string(), "P0171");
        assert!(DtcCode::from_be_bytes_nonzero(0x00, 0x00).is_none());
        assert_eq!(
            DtcCode::from_be_bytes_nonzero(0x03, 0x00).unwrap().to_string(),
            "P0300"
        );
    }
}
