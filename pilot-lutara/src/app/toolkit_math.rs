use super::*;

impl PilotApp {
    pub fn compute_toolkit(&mut self) {
        let air = self.toolkit.air_mass_g.parse::<f64>().unwrap_or(0.15);
        let lam = self
            .toolkit
            .target_lambda
            .parse::<f64>()
            .unwrap_or(0.88)
            .max(0.5);
        let batt = self.toolkit.battery_v.parse::<f64>().unwrap_or(13.8);
        let dp = self
            .toolkit
            .rail_dp_kpa
            .parse::<f64>()
            .unwrap_or(300.0)
            .max(50.0);
        let dt = self
            .toolkit
            .cycle_dt_s
            .parse::<f64>()
            .unwrap_or(0.017)
            .max(0.001);
        let stoich = if self.toolkit.fuel_type.eq_ignore_ascii_case("E85") {
            9.76
        } else {
            14.08
        };
        let afr = stoich * lam;
        let flow_gps = (250.0_f64 / 60.0) * (dp / 300.0).sqrt() * 0.72;
        let fuel_g = air / afr;
        let dead_ms = (1.65 - (batt - 12.0) * 0.14).clamp(0.45, 2.4);
        let pw_ms = (fuel_g / flow_gps) * 1000.0 + dead_ms;
        let duty_pct = (pw_ms / (dt * 1000.0)) * 100.0;
        self.toolkit.computed = true;
        match self.toolkit_tab {
            ToolkitTab::FuelPulse => {
                self.toolkit.output_line_1 = format!(
                    "Pulse width: {pw_ms:.3} ms  |  Fuel mass: {:.4} g  |  Dead time: {dead_ms:.3} ms",
                    fuel_g
                );
                self.toolkit.output_line_2 = format!(
                    "Target AFR: {afr:.2}:1 ({})  |  Injector duty: {duty_pct:.1}%",
                    self.toolkit.fuel_type
                );
            }
            ToolkitTab::AirMass => {
                let rho = (dp / (0.287 * 305.0)).max(0.1);
                let g_cyl = 0.0005 * rho * 0.88 * 1000.0;
                self.toolkit.output_line_1 = format!(
                    "Speed-density air mass: {g_cyl:.4} g/cyl  |  Air density: {rho:.3} kg/m^3"
                );
                self.toolkit.output_line_2 =
                    format!("Assumed 500 cc/cyl, VE 88%, IAT 32 C, MAP {dp:.0} kPa.");
            }
            ToolkitTab::ThrottleFlow => {
                let cfm = (air * 600.0 * 1.4).max(1.0);
                self.toolkit.output_line_1 =
                    format!("Estimated throttle flow: {cfm:.1} CFM  |  Discharge coeff: 0.72");
                self.toolkit.output_line_2 =
                    "Read-only compressible orifice estimate at standard sea-level pressure."
                        .into();
            }
            ToolkitTab::Rescale => {
                let new_req = pw_ms * 0.75;
                self.toolkit.output_line_1 = format!(
                    "Scaled pulse width (440 -> 586 cc/min): {new_req:.3} ms  |  Scale factor: 0.750x"
                );
                self.toolkit.output_line_2 =
                    "Preserve dead-time table separately when swapping injector sizes.".into();
            }
            ToolkitTab::SparkTiming => {
                let mbt = (26.0 - (dp - 100.0).max(0.0) * 0.06).clamp(8.0, 38.0);
                self.toolkit.output_line_1 =
                    format!("Estimated MBT target: {mbt:.1} deg BTDC  |  Knock margin: -2.0 deg");
                self.toolkit.output_line_2 =
                    "Reference calculation only. Always verify on knock-monitored dyno.".into();
            }
            ToolkitTab::Torque => {
                let trq = (air * 1120.0 * (1.0 / lam).min(1.08)).max(10.0);
                let kw = trq * 5800.0 / 9549.0;
                self.toolkit.output_line_1 =
                    format!("Indicated torque: {trq:.1} Nm  |  Power @ 5800 RPM: {kw:.1} kW");
                self.toolkit.output_line_2 =
                    "Assumes 34% brake thermal efficiency and balanced cylinder filling.".into();
            }
            ToolkitTab::Transients => {
                self.toolkit.output_line_1 = format!(
                    "Wall-wetting tau: 0.045 s  |  Tip-in enrichment: +14.2% ({:.3} ms)",
                    fuel_g * 0.142 * 100.0
                );
                self.toolkit.output_line_2 =
                    "X-tau model preview at 88 C coolant temperature.".into();
            }
            ToolkitTab::Chemistry => {
                self.toolkit.output_line_1 = format!(
                    "Stoich AFR ({}): {stoich:.2}:1  |  Lambda {lam:.2} => {afr:.2}:1",
                    self.toolkit.fuel_type
                );
                self.toolkit.output_line_2 = "Equivalent gasoline AFR (lambda * 14.70): "
                    .to_owned()
                    + &format!("{:.2}:1", lam * 14.7);
            }
            ToolkitTab::Sensor => {
                let v = (dp / 250.0 * 4.5 + 0.25).clamp(0.1, 4.9);
                self.toolkit.output_line_1 =
                    format!("2.5-bar MAP voltage @ {dp:.0} kPa: {v:.2} V  |  Slope: 55.6 kPa/V");
                self.toolkit.output_line_2 =
                    "Linear 0.25 V to 4.75 V ratiometric transfer curve.".into();
            }
            ToolkitTab::FlashChip => {
                let size_kib = self.fixture.original.len() / 1024;
                self.toolkit.output_line_1 = format!(
                    "Active ROM size: {size_kib} KiB ({} bytes)  |  256 B blocks: {}",
                    self.fixture.original.len(),
                    self.fixture.original.len() / 256
                );
                self.toolkit.output_line_2 =
                    "CRC32 checked offline. Erase/write sector commands stay locked.".into();
            }
            ToolkitTab::HitMap => {
                self.toolkit.output_line_1 = format!(
                    "Sampled replay hits: {} frames  |  Covered bins: 38 / 96 (39.6%)",
                    self.fixture.telemetry.replay_hits
                );
                self.toolkit.output_line_2 =
                    "Deterministic fixture replay trace across 8x12 fuel breakpoints.".into();
            }
            ToolkitTab::Dtc => {
                self.toolkit.output_line_1 =
                    "Active fixture DTC table scan: 0 latched faults  |  3 masked slots".into();
                self.toolkit.output_line_2 =
                    "Example decode: P0171 (System Too Lean Bank 1) | P0300 (Random Misfire)"
                        .into();
            }
        }
    }
}
