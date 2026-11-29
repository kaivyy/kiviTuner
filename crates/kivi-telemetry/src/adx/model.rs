use super::script::AdxScriptEngine;
use kivi_defs::ast::eval_calibration_equation;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// ADX Packet Framing Mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FramingMode {
    StaticLength(usize),
    HeaderFooter {
        header: Vec<u8>,
        footer: Vec<u8>,
        body_length: usize,
    },
}

/// ADX Checksum Mode on Serial Frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameChecksumType {
    None,
    Sum8Modulo256,    // (Sum of body bytes) & 0xFF == LastByte
    TwoComplementSum, // (0x100 - (Sum & 0xFF)) & 0xFF == LastByte (Standard GM ALDL)
    XorLrc,           // XOR of all bytes == LastByte
}

/// 5-mode ADX lookup table evaluation behavior matching DADefLookup specification.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdxLookupMode {
    #[default]
    Exact,
    Closest,
    TruncateLow,
    RoundClosest,
    Interpolated,
}

impl AdxLookupMode {
    pub fn from_code(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "closest" | "closest_value" => Self::Closest,
            "2" | "truncate" | "truncate_low" => Self::TruncateLow,
            "3" | "round" | "round_closest" => Self::RoundClosest,
            "4" | "interp" | "interpolated" => Self::Interpolated,
            _ => Self::Exact,
        }
    }
}

/// Row inside an `<ADXLOOKUPTABLE>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxLookupRow {
    pub input: f64,
    pub output: String,
    #[serde(default)]
    pub numeric_output: Option<f64>,
}

/// ADX lookup table mapping raw/scaled scalar values to discrete labels or interpolated numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxLookupTable {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub mode: AdxLookupMode,
    #[serde(default)]
    pub rows: Vec<AdxLookupRow>,
}

impl AdxLookupTable {
    /// Evaluates `val` against this lookup table according to `self.mode`.
    pub fn evaluate(&self, val: f64) -> Option<String> {
        if self.rows.is_empty() || !val.is_finite() {
            return None;
        }
        let mut sorted = self.rows.clone();
        sorted.sort_by(|a, b| a.input.total_cmp(&b.input));

        match self.mode {
            AdxLookupMode::Exact => sorted
                .iter()
                .find(|r| (r.input - val).abs() < 1e-6)
                .map(|r| r.output.clone()),
            AdxLookupMode::Closest | AdxLookupMode::RoundClosest => sorted
                .iter()
                .min_by(|a, b| (a.input - val).abs().total_cmp(&(b.input - val).abs()))
                .map(|r| r.output.clone()),
            AdxLookupMode::TruncateLow => {
                let candidate = sorted
                    .iter()
                    .rev()
                    .find(|r| r.input <= val + 1e-9)
                    .unwrap_or(&sorted[0]);
                Some(candidate.output.clone())
            }
            AdxLookupMode::Interpolated => {
                if let Some(exact) = sorted.iter().find(|r| (r.input - val).abs() < 1e-9) {
                    return Some(exact.output.clone());
                }
                if val <= sorted[0].input {
                    return Some(sorted[0].output.clone());
                }
                if val >= sorted[sorted.len() - 1].input {
                    return Some(sorted[sorted.len() - 1].output.clone());
                }
                for pair in sorted.windows(2) {
                    let (a, b) = (&pair[0], &pair[1]);
                    if val >= a.input && val <= b.input {
                        if let (Some(ya), Some(yb)) = (
                            a.numeric_output.or_else(|| a.output.trim().parse::<f64>().ok()),
                            b.numeric_output.or_else(|| b.output.trim().parse::<f64>().ok()),
                        ) {
                            let span = b.input - a.input;
                            if span.abs() > 1e-12 {
                                let t = (val - a.input) / span;
                                let y = ya + (yb - ya) * t;
                                return Some(format!("{y:.4}"));
                            }
                        }
                        return if (val - a.input) <= (b.input - val) {
                            Some(a.output.clone())
                        } else {
                            Some(b.output.clone())
                        };
                    }
                }
                None
            }
        }
    }
}

/// Telemetry Channel Definition.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxValueChannel {
    pub id: String,
    pub title: String,
    pub packet_offset: usize,
    pub size_bits: usize, // 8, 16, or 32
    pub is_little_endian: bool,
    pub equation: String,
    #[serde(default)]
    pub units: String,
    #[serde(default)]
    pub decimals: u8,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub parent_cmd_id: Option<String>,
    #[serde(default)]
    pub lookup_id: Option<String>,
    #[serde(default)]
    pub lookup_mode: AdxLookupMode,
    #[serde(default)]
    pub gate_tracker_id: Option<String>,
    #[serde(default)]
    pub display_script: Option<String>,
}

impl AdxValueChannel {
    /// Reads big-endian-normalized raw bytes matching the scripting `"raw"` buffer contract.
    pub fn extract_raw_bytes(&self, payload: &[u8]) -> Result<Vec<u8>, String> {
        let byte_len = self.size_bits / 8;
        if !matches!(byte_len, 1 | 2 | 4)
            || self
                .packet_offset
                .checked_add(byte_len)
                .is_none_or(|end| end > payload.len())
        {
            return Err("Packet payload too short for channel offset".to_string());
        }
        let mut slice = payload[self.packet_offset..self.packet_offset + byte_len].to_vec();
        if self.is_little_endian {
            slice.reverse();
        }
        Ok(slice)
    }

    /// Extract channel engineering value from valid packet payload.
    pub fn extract_value(&self, payload: &[u8]) -> Result<f64, String> {
        let byte_len = self.size_bits / 8;
        if byte_len == 0
            || self
                .packet_offset
                .checked_add(byte_len)
                .is_none_or(|end| end > payload.len())
        {
            return Err("Packet payload too short for channel offset".to_string());
        }

        let raw_int: f64 = match self.size_bits {
            8 => {
                let v = payload[self.packet_offset];
                if self.signed {
                    (v as i8) as f64
                } else {
                    v as f64
                }
            }
            16 => {
                let b0 = payload[self.packet_offset] as u16;
                let b1 = payload[self.packet_offset + 1] as u16;
                let val = if self.is_little_endian {
                    b0 | (b1 << 8)
                } else {
                    (b0 << 8) | b1
                };
                if self.signed {
                    (val as i16) as f64
                } else {
                    val as f64
                }
            }
            32 => {
                let b0 = payload[self.packet_offset] as u32;
                let b1 = payload[self.packet_offset + 1] as u32;
                let b2 = payload[self.packet_offset + 2] as u32;
                let b3 = payload[self.packet_offset + 3] as u32;
                let val = if self.is_little_endian {
                    b0 | (b1 << 8) | (b2 << 16) | (b3 << 24)
                } else {
                    (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
                };
                if self.signed {
                    (val as i32) as f64
                } else {
                    val as f64
                }
            }
            _ => return Err(format!("Unsupported bit size: {}", self.size_bits)),
        };

        let eq = if self.equation.trim().is_empty() {
            "X"
        } else {
            self.equation.as_str()
        };
        eval_calibration_equation(eq, raw_int)
    }

    /// Formats engineering numeric value using optional lookup table or display script.
    pub fn format_display(
        &self,
        payload: &[u8],
        lookups: &[AdxLookupTable],
    ) -> Result<String, String> {
        let val = self.extract_value(payload)?;
        if let Some(ref script) = self.display_script {
            if !script.trim().is_empty() {
                let raw = self.extract_raw_bytes(payload)?;
                let mut eng = AdxScriptEngine::default();
                eng.set_read_only_buffer("raw", raw);
                eng.set_context_var("result", val);
                eng.run(script)?;
                if let Some(txt) = eng.display_text {
                    return Ok(txt);
                }
            }
        }
        if let Some(ref lid) = self.lookup_id {
            if let Some(table) = lookups.iter().find(|t| &t.id == lid || &t.title == lid) {
                let mut effective = table.clone();
                effective.mode = self.lookup_mode;
                if let Some(text) = effective.evaluate(val) {
                    return Ok(text);
                }
            }
        }
        let prec = self.decimals as usize;
        Ok(format!("{val:.prec$}"))
    }
}

/// Bitfield Channel Definition (Digital Switch/Lamp status).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdxBitmaskChannel {
    pub id: String,
    pub title: String,
    pub packet_offset: usize,
    #[serde(default = "default_bitmask_size_bits")]
    pub size_bits: usize,
    pub bitmask: u8, // e.g. 0x80 for bit 7 (low 8 bits compatibility)
    #[serde(default)]
    pub bitmask_u32: u32,
    pub active_high: bool,
    #[serde(default)]
    pub true_string: String,
    #[serde(default)]
    pub false_string: String,
    #[serde(default)]
    pub bit_op: String,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub parent_cmd_id: Option<String>,
}

fn default_bitmask_size_bits() -> usize {
    8
}

impl Default for AdxBitmaskChannel {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            packet_offset: 0,
            size_bits: 8,
            bitmask: 0,
            bitmask_u32: 0,
            active_high: false,
            true_string: String::new(),
            false_string: String::new(),
            bit_op: String::new(),
            result: None,
            parent_cmd_id: None,
        }
    }
}

impl AdxBitmaskChannel {
    pub fn is_active(&self, payload: &[u8]) -> bool {
        let mask = if self.bitmask_u32 != 0 {
            self.bitmask_u32
        } else {
            self.bitmask as u32
        };
        let raw_val = match self.size_bits {
            16 => {
                if self.packet_offset.checked_add(2).is_none_or(|e| e > payload.len()) {
                    return false;
                }
                u16::from_be_bytes([payload[self.packet_offset], payload[self.packet_offset + 1]]) as u32
            }
            32 => {
                if self.packet_offset.checked_add(4).is_none_or(|e| e > payload.len()) {
                    return false;
                }
                u32::from_be_bytes([
                    payload[self.packet_offset],
                    payload[self.packet_offset + 1],
                    payload[self.packet_offset + 2],
                    payload[self.packet_offset + 3],
                ])
            }
            _ => {
                let Some(&b) = payload.get(self.packet_offset) else {
                    return false;
                };
                b as u32
            }
        };
        let bit_set = if self.bit_op.eq_ignore_ascii_case("xor") {
            (raw_val ^ mask) != 0
        } else if self.bit_op.eq_ignore_ascii_case("or") {
            (raw_val | mask) != 0
        } else {
            (raw_val & mask) != 0
        };
        if self.active_high {
            bit_set
        } else {
            !bit_set
        }
    }
}

/// ADX State Tracker transition condition (`<ADXSTCOND>`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxStateCondition {
    pub target_id: String,
    pub operator: String,
    pub threshold: f64,
}

impl AdxStateCondition {
    pub fn matches(&self, channel_values: &HashMap<String, f64>) -> bool {
        let Some(&val) = channel_values.get(&self.target_id) else {
            return false;
        };
        match self.operator.trim().to_ascii_lowercase().as_str() {
            "==" | "eq" | "equal" => (val - self.threshold).abs() < 1e-6,
            "!=" | "ne" | "notequal" => (val - self.threshold).abs() >= 1e-6,
            ">" | "gt" => val > self.threshold,
            ">=" | "ge" => val >= self.threshold,
            "<" | "lt" => val < self.threshold,
            "<=" | "le" => val <= self.threshold,
            _ => val != 0.0,
        }
    }
}

/// ADX State Tracker state entry (`<ADXSTSTATE>`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxStateDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub conditions: Vec<AdxStateCondition>,
}

/// ADX State Tracker (`<ADXSTATETRACKER>`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxStateTracker {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub initial_state_id: Option<String>,
    #[serde(default)]
    pub default_string: Option<String>,
    #[serde(default)]
    pub states: Vec<AdxStateDef>,
}

impl AdxStateTracker {
    /// Evaluates active state label given current channel telemetry values.
    pub fn evaluate_state(&self, channel_values: &HashMap<String, f64>) -> Option<&str> {
        for state in &self.states {
            if !state.conditions.is_empty()
                && state.conditions.iter().all(|c| c.matches(channel_values))
            {
                return Some(state.name.as_str());
            }
        }
        if let Some(ref init_id) = self.initial_state_id {
            if let Some(s) = self.states.iter().find(|st| &st.id == init_id) {
                return Some(s.name.as_str());
            }
        }
        if let Some(ref def) = self.default_string {
            if !def.is_empty() {
                return Some(def.as_str());
            }
        }
        self.states.first().map(|s| s.name.as_str())
    }
}

/// Kind of ADX command block (`Send`, `Listen`, `Silence`, `160Baud`, `Script`, `Macro`, `Trigger`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdxCommandKind {
    #[default]
    SendCommand,
    ListenPacket,
    ListenSilence,
    Listen160Baud,
    Script,
    Macro,
    Trigger,
}

/// Parsed ADX acquisition command / macro / script item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxCommandDef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub kind: AdxCommandKind,
    #[serde(default)]
    pub hex_payload: Vec<u8>,
    #[serde(default)]
    pub repeat_count: usize,
    #[serde(default)]
    pub timeout_ms: usize,
    #[serde(default)]
    pub body_length: usize,
    #[serde(default)]
    pub payload_offset: usize,
    #[serde(default)]
    pub payload_size: usize,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub on_send_script: Option<String>,
    #[serde(default)]
    pub on_reply_script: Option<String>,
    #[serde(default)]
    pub child_cmd_ids: Vec<String>,
}

/// Trouble Code table entry (`<ADXTCENTRY>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxTroubleCodeEntry {
    pub code: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub target_id: String,
}

/// Trouble Code table (`<ADXTROUBLECODES>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxTroubleCodeTable {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub clear_cmd_id: Option<String>,
    #[serde(default)]
    pub entries: Vec<AdxTroubleCodeEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxPortDef {
    #[serde(default)]
    pub port: String,
    #[serde(default)]
    pub baud: u32,
    #[serde(default)]
    pub parity: String,
    #[serde(default)]
    pub data_bits: u8,
    #[serde(default)]
    pub stop_bits: u8,
    #[serde(default)]
    pub flow_control: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxGaugeDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxDashboardDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub gauges: Vec<AdxGaugeDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxListViewItem {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub target_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxListViewDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub items: Vec<AdxListViewItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxHistogramDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub x_id: String,
    #[serde(default)]
    pub y_id: String,
    #[serde(default)]
    pub z_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdxMonitorDef {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub command_ids: Vec<String>,
}

/// Full parsed `.adx` telemetry definition document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdxDocument {
    #[serde(default)]
    pub file_version: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub baud: u32,
    #[serde(default)]
    pub port_def: Option<AdxPortDef>,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub has_open_password: bool,
    #[serde(default)]
    pub connect_cmd_id: Option<String>,
    #[serde(default)]
    pub monitor_cmd_id: Option<String>,
    #[serde(default)]
    pub disconnect_cmd_id: Option<String>,
    #[serde(default)]
    pub pause_cmd_id: Option<String>,
    #[serde(default)]
    pub unpause_cmd_id: Option<String>,
    #[serde(default)]
    pub commands: Vec<AdxCommandDef>,
    #[serde(default)]
    pub values: Vec<AdxValueChannel>,
    #[serde(default)]
    pub bitmasks: Vec<AdxBitmaskChannel>,
    #[serde(default)]
    pub lookup_tables: Vec<AdxLookupTable>,
    #[serde(default)]
    pub state_trackers: Vec<AdxStateTracker>,
    #[serde(default)]
    pub trouble_code_tables: Vec<AdxTroubleCodeTable>,
    #[serde(default)]
    pub dashboards: Vec<AdxDashboardDef>,
    #[serde(default)]
    pub list_views: Vec<AdxListViewDef>,
    #[serde(default)]
    pub histograms: Vec<AdxHistogramDef>,
    #[serde(default)]
    pub monitors: Vec<AdxMonitorDef>,
}

