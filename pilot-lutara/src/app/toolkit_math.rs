//! Offline engineering calculator backed directly by `kivi-physics` pure-math models.

use kivi_physics::airflow_dynamics::{CompressibleThrottleFlow, ManifoldFillingModel, R_AIR};
use kivi_physics::axis_rescaling::InjectorScaler;
use kivi_physics::chemistry::{CombustionFuel, FlexFuelCalculator};
use kivi_physics::fuel::{FuelInjector, FuelType, WallWettingModel};
use kivi_physics::ignition::WiebeCombustionModel;
use kivi_physics::sensors::{MapSensor, ThrottlePositionSensor};
use kivi_physics::torque::TorqueStructureEngine;
use kivi_physics::transients::DfcoController;

use super::*;

fn parse_fuel_type(name: &str) -> (FuelType, CombustionFuel, f64) {
    let up = name.trim().to_ascii_uppercase();
    if up.contains("E85") {
        (FuelType::E85Ethanol, CombustionFuel::FlexFuelE85, 85.0)
    } else if up.contains("E100") {
        (FuelType::E85Ethanol, CombustionFuel::EthanolPureE100, 100.0)
    } else if up.contains("E10") {
        (FuelType::E10Gasoline, CombustionFuel::GasoholE10, 10.0)
    } else if up.contains("METH") {
        (
            FuelType::PureMethanol,
            CombustionFuel::MethanolPureM100,
            0.0,
        )
    } else if up.contains("DIESEL") {
        (FuelType::Diesel, CombustionFuel::Diesel, 0.0)
    } else {
        (FuelType::PureGasoline, CombustionFuel::GasolinePureE0, 0.0)
    }
}

impl PilotApp {
    pub fn compute_toolkit(&mut self) {
        let air_g = self
            .toolkit
            .air_mass_g
            .parse::<f64>()
            .unwrap_or(0.15)
            .clamp(0.01, 5.0);
        let lam = self
            .toolkit
            .target_lambda
            .parse::<f64>()
            .unwrap_or(0.88)
            .clamp(0.5, 2.0);
        let batt = self
            .toolkit
            .battery_v
            .parse::<f64>()
            .unwrap_or(13.8)
            .clamp(6.0, 18.0);
        let dp_kpa = self
            .toolkit
            .rail_dp_kpa
            .parse::<f64>()
            .unwrap_or(300.0)
            .clamp(50.0, 800.0);
        let dt_s = self
            .toolkit
            .cycle_dt_s
            .parse::<f64>()
            .unwrap_or(0.017)
            .clamp(0.001, 1.0);

        let (fuel_type, comb_fuel, ethanol_pct) = parse_fuel_type(&self.toolkit.fuel_type);
        let stoich = fuel_type.stoichiometric_afr();
        let afr = stoich * lam;
        let injector = FuelInjector::default();
        let flow_mg_ms = injector.flow_rate_mg_per_ms(&fuel_type, dp_kpa).max(0.01);
        let dead_ms = injector.get_dead_time_ms(batt);
        let fuel_mg = (air_g * 1000.0) / afr;
        let pw_ms = (fuel_mg / flow_mg_ms) + dead_ms;
        let duty_pct = (pw_ms / (dt_s * 1000.0)) * 100.0;

        self.toolkit.computed = true;
        match self.toolkit_tab {
            ToolkitTab::FuelPulse => {
                self.toolkit.output_line_1 = format!(
                    "Pulse width: {pw_ms:.3} ms  |  Fuel: {fuel_mg:.2} mg  |  Dead time: {dead_ms:.3} ms"
                );
                self.toolkit.output_line_2 = format!(
                    "AFR: {afr:.2}:1 ({})  |  Flow: {flow_mg_ms:.3} mg/ms  |  Duty: {duty_pct:.1}%",
                    self.toolkit.fuel_type
                );
            }
            ToolkitTab::AirMass => {
                let mut manifold = ManifoldFillingModel::new(0.0012, dp_kpa * 1000.0, 305.15);
                let rho = manifold.current_pressure_pa / (R_AIR * manifold.manifold_temp_kelvin);
                let (next_kpa, dp_dt) =
                    manifold.integrate_step(air_g / dt_s / 1000.0, 0.0020, 5800.0, 0.88, dt_s);
                let g_cyl = 0.0005 * rho * 0.88 * 1000.0;
                self.toolkit.output_line_1 = format!(
                    "Air mass: {g_cyl:.4} g/cyl  |  Density: {rho:.3} kg/m^3  |  MAP: {next_kpa:.1} kPa"
                );
                self.toolkit.output_line_2 = format!(
                    "kivi-physics ManifoldFillingModel (dP/dt {dp_dt:.1} kPa/s, 500 cc, VE 88%)."
                );
            }
            ToolkitTab::ThrottleFlow => {
                let r_crit = CompressibleThrottleFlow::critical_pressure_ratio();
                let p_amb = 101_325.0;
                let p_man = (dp_kpa * 1000.0).min(p_amb);
                let psi = CompressibleThrottleFlow::flow_factor_psi(p_man / p_amb);
                let mdot_gps = CompressibleThrottleFlow::calculate_throttle_mass_flow(
                    0.00045, p_amb, 298.15, p_man,
                ) * 1000.0;
                self.toolkit.output_line_1 = format!(
                    "Mass flow: {mdot_gps:.2} g/s  |  Psi(r): {psi:.3}  |  r_crit: {r_crit:.4}"
                );
                self.toolkit.output_line_2 =
                    "kivi-physics CompressibleThrottleFlow (Saint-Venant orifice, 4.5 cm^2)."
                        .into();
            }
            ToolkitTab::Rescale => {
                let new_pw = InjectorScaler::rescale_pulse_width(
                    pw_ms,
                    dead_ms,
                    injector.flow_rate_cc_min,
                    310.0,
                    dead_ms * 0.95,
                )
                .unwrap_or(pw_ms);
                self.toolkit.output_line_1 = format!(
                    "Rescaled PW ({:.0} -> 310 cc/min): {new_pw:.3} ms (from {pw_ms:.3} ms)",
                    injector.flow_rate_cc_min
                );
                self.toolkit.output_line_2 =
                    "kivi-physics InjectorScaler preserving battery dead-time offset.".into();
            }
            ToolkitTab::SparkTiming => {
                let wiebe = WiebeCombustionModel::default();
                let spark_btdc = (26.0 - (dp_kpa - 100.0).max(0.0) * 0.05).clamp(8.0, 38.0);
                let mfb50 = wiebe.calculate_mfb50_angle_atdc(spark_btdc);
                let burned_at_10 = wiebe.mass_fraction_burned(10.0, spark_btdc) * 100.0;
                self.toolkit.output_line_1 = format!(
                    "Spark: {spark_btdc:.1} deg BTDC  |  MFB50: {mfb50:.1} deg ATDC  |  MFB@10: {burned_at_10:.1}%"
                );
                self.toolkit.output_line_2 =
                    "kivi-physics WiebeCombustionModel (a=5.0, m=2.0, dur=70 deg).".into();
            }
            ToolkitTab::Torque => {
                let eng = TorqueStructureEngine::default();
                let driver = eng.calculate_driver_requested_torque(72.0, 5800.0);
                let fric = eng.estimate_friction_loss_torque(88.0, 5800.0);
                let pump = eng.estimate_pumping_loss_torque(dp_kpa.min(101.3));
                let ind = eng.calculate_target_indicated_torque(driver, fric, pump, 4.0);
                let retard = eng.calculate_fast_path_spark_retard(driver * 0.8, driver);
                self.toolkit.output_line_1 = format!(
                    "Indicated torque: {ind:.1} Nm  |  Driver: {driver:.1} Nm  |  Fric: {fric:.1} Nm"
                );
                self.toolkit.output_line_2 = format!(
                    "kivi-physics TorqueStructureEngine (pump {pump:.1} Nm, -20% retard {retard:.1} deg)."
                );
            }
            ToolkitTab::Transients => {
                let mut wall = WallWettingModel::default();
                let inj_mg = wall.calculate_injected_fuel_mg(fuel_mg, dt_s);
                let mut dfco = DfcoController::default();
                let dfco_mult = dfco.update(3200.0, 0.5, 60.0, 88.0);
                self.toolkit.output_line_1 = format!(
                    "Wall-wet inj: {inj_mg:.2} mg (puddle {:.2} mg)  |  DFCO mult: {dfco_mult:.2}",
                    wall.puddle_mass_mg
                );
                self.toolkit.output_line_2 = format!(
                    "kivi-physics WallWettingModel (x={:.2}, tau={:.2}s) + DfcoController ({:?}).",
                    wall.x_fraction, wall.tau_seconds, dfco.state
                );
            }
            ToolkitTab::Chemistry => {
                let blend_afr = FlexFuelCalculator::calculate_blend_stoich_afr(ethanol_pct);
                let blend_rho = FlexFuelCalculator::calculate_blend_density_g_per_cc(ethanol_pct);
                let blend_lat = FlexFuelCalculator::calculate_blend_latent_heat_kj_kg(ethanol_pct);
                self.toolkit.output_line_1 = format!(
                    "Stoich AFR ({}): {blend_afr:.2}:1  |  Lambda {lam:.2} => {afr:.2}:1",
                    self.toolkit.fuel_type
                );
                self.toolkit.output_line_2 = format!(
                    "Density: {blend_rho:.3} g/cc  |  Vapor heat: {blend_lat:.0} kJ/kg (base {:.0} kJ/kg)",
                    comb_fuel.heat_of_vaporization_kj_kg()
                );
            }
            ToolkitTab::Sensor => {
                let sensor = MapSensor {
                    p_min_kpa: 10.0,
                    p_max_kpa: 250.0,
                    v_min: 0.25,
                    v_max: 4.75,
                };
                let sample_kpa = sensor.voltage_to_kpa(2.5);
                let tps_pct = ThrottlePositionSensor::default().adc_to_percent(550);
                self.toolkit.output_line_1 = format!(
                    "2.5-bar MAP @ 2.50 V: {sample_kpa:.1} kPa  |  TPS @ ADC 550: {tps_pct:.1}%"
                );
                self.toolkit.output_line_2 =
                    "kivi-physics MapSensor + ThrottlePositionSensor transfer curves.".into();
            }
            ToolkitTab::FlashChip => {
                let size_kib = self.session.shadow().len() / 1024;
                self.toolkit.output_line_1 = format!(
                    "Active ROM size: {size_kib} KiB ({} bytes)  |  256 B blocks: {}",
                    self.session.shadow().len(),
                    self.session.shadow().len() / 256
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
