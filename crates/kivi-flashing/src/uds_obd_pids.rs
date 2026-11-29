use super::ObdLivePidReading;

pub(super) struct PidSpec {
    pub(super) pid: u8,
    name: &'static str,
    category: &'static str,
    pub(super) unit: &'static str,
    pub(super) min_len: usize,
}

pub(super) const MODE01_SPECS: &[PidSpec] = &[
    PidSpec { pid: 0x04, name: "Calculated Engine Load", category: "Engine & Load", unit: "%", min_len: 1 },
    PidSpec { pid: 0x05, name: "Engine Coolant Temp", category: "Temperatures", unit: "C", min_len: 1 },
    PidSpec { pid: 0x06, name: "Short Term Fuel Trim B1", category: "Fuel & Ignition", unit: "%", min_len: 1 },
    PidSpec { pid: 0x07, name: "Long Term Fuel Trim B1", category: "Fuel & Ignition", unit: "%", min_len: 1 },
    PidSpec { pid: 0x08, name: "Short Term Fuel Trim B2", category: "Fuel & Ignition", unit: "%", min_len: 1 },
    PidSpec { pid: 0x09, name: "Long Term Fuel Trim B2", category: "Fuel & Ignition", unit: "%", min_len: 1 },
    PidSpec { pid: 0x0A, name: "Fuel Rail Pressure (Gauge)", category: "Fuel & Ignition", unit: "kPa", min_len: 1 },
    PidSpec { pid: 0x0B, name: "Intake Manifold Pressure (MAP)", category: "Airflow & Throttle", unit: "kPa", min_len: 1 },
    PidSpec { pid: 0x0C, name: "Engine Speed (RPM)", category: "Engine & Load", unit: "RPM", min_len: 2 },
    PidSpec { pid: 0x0D, name: "Vehicle Speed", category: "Engine & Load", unit: "km/h", min_len: 1 },
    PidSpec { pid: 0x0E, name: "Ignition Timing Advance", category: "Fuel & Ignition", unit: "deg", min_len: 1 },
    PidSpec { pid: 0x0F, name: "Intake Air Temp (IAT)", category: "Temperatures", unit: "C", min_len: 1 },
    PidSpec { pid: 0x10, name: "Mass Air Flow (MAF)", category: "Airflow & Throttle", unit: "g/s", min_len: 2 },
    PidSpec { pid: 0x11, name: "Throttle Position (TPS)", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x14, name: "O2 Bank 1 Sensor 1", category: "O2 & Lambda", unit: "V", min_len: 2 },
    PidSpec { pid: 0x15, name: "O2 Bank 1 Sensor 2", category: "O2 & Lambda", unit: "V", min_len: 2 },
    PidSpec { pid: 0x16, name: "O2 Bank 2 Sensor 1", category: "O2 & Lambda", unit: "V", min_len: 2 },
    PidSpec { pid: 0x17, name: "O2 Bank 2 Sensor 2", category: "O2 & Lambda", unit: "V", min_len: 2 },
    PidSpec { pid: 0x1F, name: "Run Time Since Start", category: "Engine & Load", unit: "s", min_len: 2 },
    PidSpec { pid: 0x21, name: "Distance With MIL On", category: "Electrical & MIL", unit: "km", min_len: 2 },
    PidSpec { pid: 0x22, name: "Fuel Rail Pressure (Rel. Vac)", category: "Fuel & Ignition", unit: "kPa", min_len: 2 },
    PidSpec { pid: 0x23, name: "Fuel Rail Gauge Pressure", category: "Fuel & Ignition", unit: "kPa", min_len: 2 },
    PidSpec { pid: 0x24, name: "Wideband O2S1 Voltage & Lambda", category: "O2 & Lambda", unit: "lambda", min_len: 4 },
    PidSpec { pid: 0x2C, name: "Commanded EGR", category: "Emissions & EVAP", unit: "%", min_len: 1 },
    PidSpec { pid: 0x2D, name: "EGR Error", category: "Emissions & EVAP", unit: "%", min_len: 1 },
    PidSpec { pid: 0x2E, name: "Commanded EVAP Purge", category: "Emissions & EVAP", unit: "%", min_len: 1 },
    PidSpec { pid: 0x2F, name: "Fuel Tank Level", category: "Emissions & EVAP", unit: "%", min_len: 1 },
    PidSpec { pid: 0x30, name: "Warm-ups Since Clear", category: "Electrical & MIL", unit: "cycles", min_len: 1 },
    PidSpec { pid: 0x31, name: "Distance Since DTC Clear", category: "Electrical & MIL", unit: "km", min_len: 2 },
    PidSpec { pid: 0x33, name: "Barometric Pressure", category: "Airflow & Throttle", unit: "kPa", min_len: 1 },
    PidSpec { pid: 0x34, name: "Wideband O2S1 Current & Lambda", category: "O2 & Lambda", unit: "lambda", min_len: 4 },
    PidSpec { pid: 0x3C, name: "Catalyst Temp B1S1", category: "Temperatures", unit: "C", min_len: 2 },
    PidSpec { pid: 0x3D, name: "Catalyst Temp B2S1", category: "Temperatures", unit: "C", min_len: 2 },
    PidSpec { pid: 0x42, name: "Control Module Voltage", category: "Electrical & MIL", unit: "V", min_len: 2 },
    PidSpec { pid: 0x43, name: "Absolute Load", category: "Engine & Load", unit: "%", min_len: 2 },
    PidSpec { pid: 0x44, name: "Commanded Equiv. Ratio", category: "Fuel & Ignition", unit: "lambda", min_len: 2 },
    PidSpec { pid: 0x45, name: "Relative Throttle Position", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x46, name: "Ambient Air Temp", category: "Temperatures", unit: "C", min_len: 1 },
    PidSpec { pid: 0x47, name: "Absolute Throttle Pos B", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x49, name: "Accel Pedal Position D", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x4A, name: "Accel Pedal Position E", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x4C, name: "Commanded Throttle Actuator", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x4D, name: "Time With MIL On", category: "Electrical & MIL", unit: "min", min_len: 2 },
    PidSpec { pid: 0x4E, name: "Time Since DTC Clear", category: "Electrical & MIL", unit: "min", min_len: 2 },
    PidSpec { pid: 0x52, name: "Ethanol Fuel Percentage", category: "Fuel & Ignition", unit: "%", min_len: 1 },
    PidSpec { pid: 0x5A, name: "Relative Accelerator Pedal", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x5B, name: "Hybrid Battery Pack Remaining", category: "Electrical & MIL", unit: "%", min_len: 1 },
    PidSpec { pid: 0x5C, name: "Engine Oil Temp", category: "Temperatures", unit: "C", min_len: 1 },
    PidSpec { pid: 0x5D, name: "Fuel Injection Timing", category: "Fuel & Ignition", unit: "deg", min_len: 2 },
    PidSpec { pid: 0x5E, name: "Engine Fuel Rate", category: "Fuel & Ignition", unit: "L/h", min_len: 2 },
    PidSpec { pid: 0x61, name: "Driver Demand Torque", category: "Engine & Load", unit: "%", min_len: 1 },
    PidSpec { pid: 0x62, name: "Actual Engine Torque", category: "Engine & Load", unit: "%", min_len: 1 },
    PidSpec { pid: 0x63, name: "Engine Reference Torque", category: "Engine & Load", unit: "Nm", min_len: 2 },
    PidSpec { pid: 0x64, name: "Engine Percent Torque Data", category: "Engine & Load", unit: "%", min_len: 5 },
    PidSpec { pid: 0x65, name: "Auxiliary Input / Output", category: "Electrical & MIL", unit: "raw", min_len: 2 },
    PidSpec { pid: 0x66, name: "Mass Air Flow Sensors", category: "Airflow & Throttle", unit: "g/s", min_len: 5 },
    PidSpec { pid: 0x67, name: "Engine Coolant Temp Sensors", category: "Temperatures", unit: "C", min_len: 3 },
    PidSpec { pid: 0x68, name: "Intake Air Temp Sensors", category: "Temperatures", unit: "C", min_len: 3 },
    PidSpec { pid: 0x69, name: "Commanded EGR & Error", category: "Airflow & Throttle", unit: "%", min_len: 7 },
    PidSpec { pid: 0x6A, name: "Diesel Intake Air Flow Control", category: "Airflow & Throttle", unit: "%", min_len: 5 },
    PidSpec { pid: 0x6B, name: "EGR Temperature Sensors", category: "Temperatures", unit: "C", min_len: 5 },
    PidSpec { pid: 0x6C, name: "Throttle Actuator Control", category: "Airflow & Throttle", unit: "%", min_len: 5 },
    PidSpec { pid: 0x6D, name: "Fuel Pressure Control System", category: "Fuel & Ignition", unit: "kPa", min_len: 11 },
    PidSpec { pid: 0x6E, name: "Injection Pressure Control", category: "Fuel & Ignition", unit: "kPa", min_len: 9 },
    PidSpec { pid: 0x6F, name: "Turbo Compressor Inlet Press", category: "Airflow & Throttle", unit: "kPa", min_len: 3 },
    PidSpec { pid: 0x70, name: "Boost Pressure Control", category: "Airflow & Throttle", unit: "kPa", min_len: 10 },
    PidSpec { pid: 0x71, name: "VGT Turbo Control", category: "Airflow & Throttle", unit: "%", min_len: 6 },
    PidSpec { pid: 0x72, name: "Wastegate Control", category: "Airflow & Throttle", unit: "%", min_len: 5 },
    PidSpec { pid: 0x73, name: "Exhaust Pressure", category: "Airflow & Throttle", unit: "kPa", min_len: 5 },
    PidSpec { pid: 0x74, name: "Turbocharger RPM", category: "Engine & Load", unit: "RPM", min_len: 5 },
    PidSpec { pid: 0x75, name: "Turbocharger Temp Bank 1", category: "Temperatures", unit: "C", min_len: 7 },
    PidSpec { pid: 0x76, name: "Turbocharger Temp Bank 2", category: "Temperatures", unit: "C", min_len: 7 },
    PidSpec { pid: 0x77, name: "Charge Air Cooler Temp", category: "Temperatures", unit: "C", min_len: 5 },
    PidSpec { pid: 0x78, name: "EGT Bank 1", category: "Temperatures", unit: "C", min_len: 9 },
    PidSpec { pid: 0x79, name: "EGT Bank 2", category: "Temperatures", unit: "C", min_len: 9 },
    PidSpec { pid: 0x7A, name: "DPF Differential Pressure", category: "Airflow & Throttle", unit: "kPa", min_len: 7 },
    PidSpec { pid: 0x7B, name: "DPF Pressure", category: "Airflow & Throttle", unit: "kPa", min_len: 7 },
    PidSpec { pid: 0x7C, name: "DPF Temperature", category: "Temperatures", unit: "C", min_len: 9 },
    PidSpec { pid: 0x7D, name: "NOx NTE Control Area Status", category: "Electrical & MIL", unit: "raw", min_len: 1 },
    PidSpec { pid: 0x7E, name: "PM NTE Control Area Status", category: "Electrical & MIL", unit: "raw", min_len: 1 },
    PidSpec { pid: 0x7F, name: "Engine Run Time", category: "Electrical & MIL", unit: "s", min_len: 13 },
    PidSpec { pid: 0x81, name: "Engine Run Time AECD #1-#5", category: "Electrical & MIL", unit: "s", min_len: 21 },
    PidSpec { pid: 0x82, name: "Engine Run Time AECD #6-#10", category: "Electrical & MIL", unit: "s", min_len: 21 },
    PidSpec { pid: 0x83, name: "NOx Sensor", category: "Fuel & Ignition", unit: "ppm", min_len: 5 },
    PidSpec { pid: 0x84, name: "Manifold Surface Temperature", category: "Temperatures", unit: "C", min_len: 1 },
    PidSpec { pid: 0x85, name: "NOx Reagent System", category: "Fuel & Ignition", unit: "%", min_len: 10 },
    PidSpec { pid: 0x86, name: "Particulate Matter Sensor", category: "Fuel & Ignition", unit: "ug/m3", min_len: 5 },
    PidSpec { pid: 0x87, name: "Intake Manifold Abs Pressure", category: "Airflow & Throttle", unit: "kPa", min_len: 5 },
    PidSpec { pid: 0x88, name: "SCR Induce System", category: "Electrical & MIL", unit: "raw", min_len: 13 },
    PidSpec { pid: 0x89, name: "Run Time AECD #11-#15", category: "Electrical & MIL", unit: "s", min_len: 41 },
    PidSpec { pid: 0x8A, name: "Run Time AECD #16-#20", category: "Electrical & MIL", unit: "s", min_len: 41 },
    PidSpec { pid: 0x8B, name: "Diesel Aftertreatment", category: "Fuel & Ignition", unit: "raw", min_len: 7 },
    PidSpec { pid: 0x8C, name: "Wide Range O2 Sensor", category: "Fuel & Ignition", unit: "lambda", min_len: 17 },
    PidSpec { pid: 0x8D, name: "Throttle Position G", category: "Airflow & Throttle", unit: "%", min_len: 1 },
    PidSpec { pid: 0x8E, name: "Engine Friction Torque", category: "Engine & Load", unit: "%", min_len: 1 },
    PidSpec { pid: 0x8F, name: "PM Sensor Bank 1 & 2", category: "Fuel & Ignition", unit: "ug/m3", min_len: 5 },
    PidSpec { pid: 0x90, name: "WWH-OBD System Info", category: "Electrical & MIL", unit: "min", min_len: 3 },
    PidSpec { pid: 0x91, name: "WWH-OBD ECU Info", category: "Electrical & MIL", unit: "min", min_len: 5 },
    PidSpec { pid: 0x92, name: "Fuel System Control", category: "Fuel & Ignition", unit: "raw", min_len: 2 },
    PidSpec { pid: 0x93, name: "WWH-OBD Counters Support", category: "Electrical & MIL", unit: "raw", min_len: 3 },
    PidSpec { pid: 0x94, name: "NOx Warning & Inducement", category: "Electrical & MIL", unit: "raw", min_len: 12 },
    PidSpec { pid: 0x98, name: "Exhaust Gas Temp Sensor 1", category: "Temperatures", unit: "C", min_len: 9 },
    PidSpec { pid: 0x99, name: "Exhaust Gas Temp Sensor 2", category: "Temperatures", unit: "C", min_len: 9 },
    PidSpec { pid: 0x9A, name: "Hybrid/EV System Voltage", category: "Electrical & MIL", unit: "V", min_len: 6 },
    PidSpec { pid: 0x9B, name: "DEF Sensor Data", category: "Fuel & Ignition", unit: "%", min_len: 4 },
    PidSpec { pid: 0x9C, name: "O2 Sensor Data", category: "Fuel & Ignition", unit: "lambda", min_len: 17 },
    PidSpec { pid: 0x9D, name: "Engine Fuel Rate (Multi)", category: "Fuel & Ignition", unit: "g/s", min_len: 4 },
    PidSpec { pid: 0x9E, name: "Engine Exhaust Flow Rate", category: "Airflow & Throttle", unit: "kg/h", min_len: 2 },
    PidSpec { pid: 0x9F, name: "Fuel System Percentage Use", category: "Fuel & Ignition", unit: "%", min_len: 9 },
];

pub fn list_supported_mode01_pids() -> Vec<u8> {
    MODE01_SPECS.iter().map(|s| s.pid).collect()
}

pub fn decode_obd_pid_data_public(pid: u8, data: &[u8]) -> Option<ObdLivePidReading> {
    decode_obd_pid_data(pid, data)
}

pub(super) fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn find_pid_spec(pid: u8) -> PidSpec {
    for spec in MODE01_SPECS {
        if spec.pid == pid {
            return PidSpec {
                pid: spec.pid,
                name: spec.name,
                category: spec.category,
                unit: spec.unit,
                min_len: spec.min_len,
            };
        }
    }
    PidSpec {
        pid,
        name: "Custom OBD PID",
        category: "Custom",
        unit: "raw",
        min_len: 1,
    }
}

pub(super) fn decode_obd_pid_data(pid: u8, data: &[u8]) -> Option<ObdLivePidReading> {
    let spec = find_pid_spec(pid);
    if data.len() < spec.min_len {
        return None;
    }
    let a = f32::from(data[0]);
    let ab = if data.len() >= 2 {
        f32::from((u16::from(data[0]) << 8) | u16::from(data[1]))
    } else {
        a
    };
    let cd = if data.len() >= 4 {
        f32::from((u16::from(data[2]) << 8) | u16::from(data[3]))
    } else {
        0.0
    };
    let byte_f = |idx: usize| -> f32 { data.get(idx).copied().map(f32::from).unwrap_or(0.0) };
    let u16_at = |idx: usize| -> f32 {
        if data.len() >= idx + 2 {
            f32::from((u16::from(data[idx]) << 8) | u16::from(data[idx + 1]))
        } else {
            0.0
        }
    };
    let u32_at = |idx: usize| -> f32 {
        if data.len() >= idx + 4 {
            u32::from_be_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]) as f32
        } else {
            0.0
        }
    };

    let (value, display) = match pid {
        0x04 | 0x11 | 0x2C | 0x2E | 0x2F | 0x45 | 0x47 | 0x49 | 0x4A | 0x4C | 0x52 | 0x5A
        | 0x5B | 0x8D => {
            let v = (a * 100.0) / 255.0;
            (v, format!("{v:.1} %"))
        }
        0x05 | 0x0F | 0x46 | 0x5C | 0x84 => {
            let v = a - 40.0;
            (v, format!("{v:.1} C"))
        }
        0x06..=0x09 | 0x2D => {
            let v = (a * 100.0) / 128.0 - 100.0;
            (v, format!("{v:+.1} %"))
        }
        0x0A => {
            let v = a * 3.0;
            (v, format!("{v:.0} kPa"))
        }
        0x0B | 0x33 => (a, format!("{a:.0} kPa")),
        0x0C => {
            let v = ab / 4.0;
            (v, format!("{v:.0} RPM"))
        }
        0x0D => (a, format!("{a:.0} km/h")),
        0x0E => {
            let v = a / 2.0 - 64.0;
            (v, format!("{v:+.1} deg"))
        }
        0x10 => {
            let v = ab / 100.0;
            (v, format!("{v:.2} g/s"))
        }
        0x14..=0x17 => {
            let volts = a / 200.0;
            let label = if data[1] == 0xFF {
                format!("{volts:.3} V")
            } else {
                let stft = f32::from(data[1]) * 100.0 / 128.0 - 100.0;
                format!("{volts:.3} V ({stft:+.1}%)")
            };
            (volts, label)
        }
        0x1F | 0x21 | 0x31 | 0x4D | 0x4E | 0x63 => {
            (ab, format!("{ab:.0} {}", spec.unit))
        }
        0x22 => {
            let v = ab * 0.079;
            (v, format!("{v:.1} kPa"))
        }
        0x23 => {
            let v = ab * 10.0;
            (v, format!("{v:.0} kPa"))
        }
        0x24 => {
            let lambda = ab / 32768.0;
            let volts = (cd * 8.0) / 65536.0;
            (lambda, format!("{lambda:.3} ({volts:.2} V)"))
        }
        0x30 => (a, format!("{a:.0} cycles")),
        0x34 => {
            let lambda = ab / 32768.0;
            let current = (cd / 256.0) - 128.0;
            (lambda, format!("{lambda:.3} ({current:+.1} mA)"))
        }
        0x3C | 0x3D => {
            let v = (ab / 10.0) - 40.0;
            (v, format!("{v:.1} C"))
        }
        0x42 => {
            let v = ab / 1000.0;
            (v, format!("{v:.2} V"))
        }
        0x43 => {
            let v = (ab * 100.0) / 255.0;
            (v, format!("{v:.1} %"))
        }
        0x44 => {
            let v = (ab * 2.0) / 65536.0;
            (v, format!("{v:.3} lambda"))
        }
        0x5D => {
            let v = (ab / 128.0) - 210.0;
            (v, format!("{v:+.1} deg"))
        }
        0x5E => {
            let v = ab / 20.0;
            (v, format!("{v:.2} L/h"))
        }
        0x61 | 0x62 | 0x8E => {
            let v = a - 125.0;
            (v, format!("{v:+.0} %"))
        }
        0x64 => {
            let v = byte_f(1) - 125.0;
            (v, format!("{v:+.0} %"))
        }
        0x66 => {
            let v = u16_at(1) / 32.0;
            (v, format!("{v:.2} g/s"))
        }
        0x67 | 0x68 | 0x6B | 0x77 => {
            let v = byte_f(1) - 40.0;
            (v, format!("{v:.1} C"))
        }
        0x75 | 0x76 => {
            let v = byte_f(2) - 40.0;
            (v, format!("{v:.1} C"))
        }
        0x69 | 0x6A | 0x6C | 0x71 | 0x72 => {
            let v = (byte_f(2) * 100.0) / 255.0;
            (v, format!("{v:.1} %"))
        }
        0x6D | 0x6E => {
            let v = u16_at(3) * 10.0;
            (v, format!("{v:.0} kPa"))
        }
        0x6F => {
            let v = byte_f(1);
            (v, format!("{v:.0} kPa"))
        }
        0x70 => {
            let v = u16_at(3) * 0.03125;
            (v, format!("{v:.2} kPa"))
        }
        0x73 | 0x7A | 0x7B => {
            let v = u16_at(1) * 0.01;
            (v, format!("{v:.2} kPa"))
        }
        0x74 | 0x83 | 0x8F => {
            let v = u16_at(1);
            (v, format!("{v:.0} {}", spec.unit))
        }
        0x78 | 0x79 | 0x7C | 0x98 | 0x99 => {
            let v = u16_at(1) * 0.1 - 40.0;
            (v, format!("{v:.1} C"))
        }
        0x7F | 0x81 | 0x82 | 0x89 | 0x8A => {
            let v = u32_at(1);
            (v, format!("{v:.0} s"))
        }
        0x85 => {
            let v = (byte_f(5) * 100.0) / 255.0;
            (v, format!("{v:.1} %"))
        }
        0x86 => {
            let v = u16_at(1) * 0.0125;
            (v, format!("{v:.3} ug/m3"))
        }
        0x87 => {
            let v = u16_at(1) * 0.03125;
            (v, format!("{v:.2} kPa"))
        }
        0x8C | 0x9C => {
            let v = u16_at(1) / 32768.0;
            (v, format!("{v:.3} lambda"))
        }
        0x90 | 0x91 => (ab, format!("{ab:.0} min")),
        0x9A => {
            let v = u16_at(2) * 0.1;
            (v, format!("{v:.1} V"))
        }
        0x9B => {
            let v = (byte_f(3) * 100.0) / 255.0;
            (v, format!("{v:.1} %"))
        }
        0x9D => {
            let v = ab * 0.02;
            (v, format!("{v:.2} g/s"))
        }
        0x9E => {
            let v = ab * 0.2;
            (v, format!("{v:.1} kg/h"))
        }
        0x9F => {
            let v = byte_f(1);
            (v, format!("{v:.1} %"))
        }
        _ => (a, to_hex(data)),
    };

    Some(ObdLivePidReading {
        pid,
        pid_hex: format!("0x{pid:02X}"),
        name: spec.name.to_string(),
        category: spec.category.to_string(),
        value,
        display,
        unit: spec.unit.to_string(),
        raw_hex: to_hex(data),
    })
}
