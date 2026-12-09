//! Ported from `ecu_engine_rust::physics::sensors`.
//!
//! Pure physics maths: no I/O, no hardware access, deterministic.
//! Constants and formulas are reproduced from the source; deviations are noted
//! inline. Verified by unit tests with hand-derived expectations, **not** by
//! comparison against a physical ECU.

use super::thermo::{celsius_to_kelvin, kelvin_to_celsius};

/// Steinhart-Hart NTC Thermistor Calibration Model.
///
/// Governing equation:
/// 1 / T = A + B * ln(R) + C * (ln(R))^3
/// (where T is in Kelvin, R is in Ohms)
#[derive(Debug, Clone, Copy)]
pub struct SteinhartHartModel {
    pub a: f64,
    pub b: f64,
    pub c: f64,
}

impl Default for SteinhartHartModel {
    fn default() -> Self {
        // Typical automotive Bosch NTC coolant sensor: -20°C (15100 Ω), 20°C (2500 Ω), 80°C (330 Ω)
        Self {
            a: 1.265_787_252_194_947_4e-3,
            b: 2.649_113_594_529_252_7e-4,
            c: 1.519_079_952_767_089_6e-7,
        }
    }
}

impl SteinhartHartModel {
    /// Calculate temperature in Celsius from thermistor resistance in Ohms.
    pub fn resistance_to_celsius(&self, resistance_ohms: f64) -> f64 {
        if !resistance_ohms.is_finite() || resistance_ohms <= 0.0 {
            return -40.0;
        }
        let ln_r = resistance_ohms.ln();
        let inv_t = self.a + self.b * ln_r + self.c * ln_r.powi(3);
        if !inv_t.is_finite() || inv_t <= 0.0 {
            return 150.0;
        }
        kelvin_to_celsius(1.0 / inv_t)
    }

    /// Calculate thermistor resistance in Ohms from temperature in Celsius.
    pub fn celsius_to_resistance(&self, celsius: f64) -> f64 {
        if !celsius.is_finite() || celsius <= -273.15 {
            return f64::NAN;
        }
        let t_k = celsius_to_kelvin(celsius);
        let inv_t = 1.0 / t_k;
        if self.c.abs() < 1e-18 {
            if !self.b.is_finite() || self.b.abs() < 1e-18 {
                return f64::NAN;
            }
            return ((inv_t - self.a) / self.b).exp();
        }
        let y = (self.a - inv_t) / (2.0 * self.c);
        let p_third = self.b / (3.0 * self.c);
        let disc = p_third.powi(3) + y.powi(2);
        let ln_r = if disc >= 0.0 {
            let x = disc.sqrt();
            (x - y).cbrt() - (x + y).cbrt()
        } else {
            // Casus irreducibilis (C < 0): three real roots; the physical thermistor branch lies closest to 0.
            let p = self.b / self.c;
            let q = (self.a - inv_t) / self.c;
            let m = 2.0 * (-p / 3.0).sqrt();
            let cos_arg = ((3.0 * q / p) * (-3.0 / p).sqrt() * 0.5).clamp(-1.0, 1.0);
            let phi = cos_arg.acos();
            let mut best = m * (phi / 3.0).cos();
            for k in 1..=2 {
                let cand = m * ((phi - 2.0 * std::f64::consts::PI * k as f64) / 3.0).cos();
                if cand.abs() < best.abs() {
                    best = cand;
                }
            }
            best
        };
        ln_r.exp()
    }

    /// Analytical 3-Point Solver for Steinhart-Hart Coefficients.
    ///
    /// Given 3 experimental pairs: (T1_celsius, R1_ohms), (T2_celsius, R2_ohms), (T3_celsius, R3_ohms),
    /// solves the 3x3 linear system.
    pub fn solve_from_three_points(
        t1_c: f64,
        r1: f64,
        t2_c: f64,
        r2: f64,
        t3_c: f64,
        r3: f64,
    ) -> Result<Self, &'static str> {
        if !t1_c.is_finite()
            || !t2_c.is_finite()
            || !t3_c.is_finite()
            || !r1.is_finite()
            || !r2.is_finite()
            || !r3.is_finite()
            || r1 <= 0.0
            || r2 <= 0.0
            || r3 <= 0.0
            || t1_c <= -273.15
            || t2_c <= -273.15
            || t3_c <= -273.15
        {
            return Err("Calibration points must have positive resistances and temperatures above -273.15°C");
        }
        let y1 = 1.0 / celsius_to_kelvin(t1_c);
        let y2 = 1.0 / celsius_to_kelvin(t2_c);
        let y3 = 1.0 / celsius_to_kelvin(t3_c);

        let l1 = r1.ln();
        let l2 = r2.ln();
        let l3 = r3.ln();

        let l1_3 = l1.powi(3);
        let l2_3 = l2.powi(3);
        let l3_3 = l3.powi(3);

        let det = (l2 - l1) * (l3_3 - l1_3) - (l3 - l1) * (l2_3 - l1_3);
        if !det.is_finite() || det.abs() < 1e-15 {
            return Err("Singular matrix: calibration points are too close or identical");
        }

        let delta_y2 = y2 - y1;
        let delta_y3 = y3 - y1;

        let delta_l2 = l2 - l1;
        let delta_l3 = l3 - l1;

        let delta_l2_3 = l2_3 - l1_3;
        let delta_l3_3 = l3_3 - l1_3;

        let c = (delta_y3 * delta_l2 - delta_y2 * delta_l3) / (delta_l3_3 * delta_l2 - delta_l2_3 * delta_l3);
        let b = (delta_y2 - c * delta_l2_3) / delta_l2;
        let a = y1 - b * l1 - c * l1_3;
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            return Err("Degenerate calibration points yielded non-finite coefficients");
        }

        Ok(Self { a, b, c })
    }
}

/// Analog-to-Digital Converter (ADC) Circuit Model for Pull-up Thermistors.
pub struct AdcThermistorCircuit {
    pub pullup_resistor_ohms: f64,
    pub max_adc_counts: u32,
    pub steinhart_hart: SteinhartHartModel,
}

impl Default for AdcThermistorCircuit {
    fn default() -> Self {
        Self {
            pullup_resistor_ohms: 2490.0, // Standard 2.49k precision pull-up in automotive ECUs
            max_adc_counts: 1023,        // 10-bit ADC
            steinhart_hart: SteinhartHartModel::default(),
        }
    }
}

impl AdcThermistorCircuit {
    /// Convert raw ADC counts to temperature in Celsius.
    pub fn adc_to_celsius(&self, adc_count: u32) -> f64 {
        if self.max_adc_counts <= 1
            || !self.pullup_resistor_ohms.is_finite()
            || self.pullup_resistor_ohms <= 0.0
        {
            return -40.0;
        }
        let clamped_adc = adc_count.clamp(1, self.max_adc_counts - 1) as f64;
        let max_adc = self.max_adc_counts as f64;

        // Voltage divider: V_adc = V_ref * (R_therm / (R_pullup + R_therm))
        // => R_therm = R_pullup * (ADC / (MAX_ADC - ADC))
        let r_thermistor = self.pullup_resistor_ohms * (clamped_adc / (max_adc - clamped_adc));
        self.steinhart_hart.resistance_to_celsius(r_thermistor)
    }
}

/// Manifold Absolute Pressure (MAP) Sensor Linear Transfer Function.
pub struct MapSensor {
    /// Pressure at minimum voltage output (0.5V) in kPa
    pub p_min_kpa: f64,
    /// Pressure at maximum voltage output (4.5V) in kPa
    pub p_max_kpa: f64,
    /// Minimum output voltage (typically 0.5V)
    pub v_min: f64,
    /// Maximum output voltage (typically 4.5V)
    pub v_max: f64,
}

impl Default for MapSensor {
    fn default() -> Self {
        // Standard 1-bar naturally aspirated MAP sensor (e.g. GM 1-bar or Yamaha sensor)
        Self {
            p_min_kpa: 10.0,
            p_max_kpa: 105.0,
            v_min: 0.5,
            v_max: 4.5,
        }
    }
}

impl MapSensor {
    /// Calculate pressure in kPa from measured sensor voltage.
    pub fn voltage_to_kpa(&self, voltage: f64) -> f64 {
        if !voltage.is_finite()
            || !self.v_min.is_finite()
            || !self.v_max.is_finite()
            || !self.p_min_kpa.is_finite()
            || !self.p_max_kpa.is_finite()
        {
            return f64::NAN;
        }
        let dv = self.v_max - self.v_min;
        if dv.abs() < 1e-12 {
            return self.p_min_kpa;
        }
        let (lo, hi) = if self.v_min <= self.v_max {
            (self.v_min, self.v_max)
        } else {
            (self.v_max, self.v_min)
        };
        let v_clamped = voltage.clamp(lo, hi);
        let slope = (self.p_max_kpa - self.p_min_kpa) / dv;
        self.p_min_kpa + (v_clamped - self.v_min) * slope
    }
}

/// Throttle Position Sensor (TPS) Calibrator.
pub struct ThrottlePositionSensor {
    pub adc_closed: u32,
    pub adc_wot: u32,
}

impl Default for ThrottlePositionSensor {
    fn default() -> Self {
        Self {
            adc_closed: 180, // ~0.88V on 10-bit ADC
            adc_wot: 920,    // ~4.50V on 10-bit ADC
        }
    }
}

impl ThrottlePositionSensor {
    /// Calculate percentage throttle opening (0.0% to 100.0%), supporting both rising and falling TPS tracks.
    pub fn adc_to_percent(&self, adc_raw: u32) -> f64 {
        if self.adc_wot == self.adc_closed {
            return 0.0;
        }
        let pct = ((adc_raw as f64 - self.adc_closed as f64)
            / (self.adc_wot as f64 - self.adc_closed as f64))
            * 100.0;
        pct.clamp(0.0, 100.0)
    }
}
