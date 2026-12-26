//! Deterministic nonplanar synthetic 3D calibration surface fixture (`12x16` VE table).
//!
//! Used exclusively to qualify 3D curvature, Lambertian shading, axis orientation,
//! camera orbit/pan/zoom/reset, vertex picking, and split/detached rendering without
//! modifying the immutable baseline `synthetic-pilot.bin` fixture bytes.

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, MapDef, MapKind, Scaling};

pub const NONPLANAR_ROWS: usize = 12;
pub const NONPLANAR_COLS: usize = 16;

/// Builds a compact synthetic ROM buffer + `MapDef` representing a realistic nonplanar
/// Volumetric Efficiency (`% VE`) surface featuring an idle trough, mid-range Gaussian
/// torque dome, high-RPM taper, and load ridge.
pub fn nonplanar_rom_and_def() -> (Vec<u8>, MapDef) {
    let x_vals: Vec<f64> = (0..NONPLANAR_COLS)
        .map(|c| 800.0 + c as f64 * 450.0)
        .collect();
    let y_vals: Vec<f64> = (0..NONPLANAR_ROWS)
        .map(|r| 20.0 + r as f64 * 14.0)
        .collect();

    let mut rom = vec![0u8; 4096];
    let addr = 0x0200usize;
    for r in 0..NONPLANAR_ROWS {
        let load_norm = r as f64 / (NONPLANAR_ROWS - 1) as f64;
        for c in 0..NONPLANAR_COLS {
            let rpm_norm = c as f64 / (NONPLANAR_COLS - 1) as f64;
            let dome = 26.0
                * (-((rpm_norm - 0.56).powi(2) / 0.09 + (load_norm - 0.68).powi(2) / 0.14)).exp();
            let ridge = 7.5 * (rpm_norm * std::f64::consts::PI).sin() * load_norm.sqrt();
            let idle_trough = -11.0 * (-(rpm_norm.powi(2) / 0.04 + load_norm.powi(2) / 0.08)).exp();
            let high_taper = -8.5 * (rpm_norm - 0.72).max(0.0).powi(2) * 12.0;
            let val = (68.0 + dome + ridge + idle_trough + high_taper).clamp(42.0, 114.0);
            let raw = (val * 100.0).round().clamp(0.0, 65535.0) as u16;
            let off = addr + (r * NONPLANAR_COLS + c) * 2;
            rom[off..off + 2].copy_from_slice(&raw.to_be_bytes());
        }
    }

    let x_labels = x_vals.iter().map(|v| format!("{v:.0}")).collect();
    let y_labels = y_vals.iter().map(|v| format!("{v:.0}")).collect();

    let def = MapDef {
        id: "synth_ve_nonplanar".to_owned(),
        unique_id: Some("0xVE3D0001".to_owned()),
        name: "VE Main Table (Nonplanar Synth)".to_owned(),
        category: "Fuel".to_owned(),
        kind: MapKind::Table,
        address: addr,
        rows: NONPLANAR_ROWS,
        cols: NONPLANAR_COLS,
        dtype: DType::U16,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "x * 0.01".to_owned(),
            unit: "% VE".to_owned(),
            decimals: 2,
        },
        x_axis: Some(AxisDef {
            address: 0,
            length: NONPLANAR_COLS,
            dtype: DType::U16,
            endian: Endian::Big,
            scaling: Scaling {
                equation: "x".to_owned(),
                unit: "RPM".to_owned(),
                decimals: 0,
            },
            values: x_vals,
            labels: x_labels,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::Fixed,
            ..AxisDef::default()
        }),
        y_axis: Some(AxisDef {
            address: 0,
            length: NONPLANAR_ROWS,
            dtype: DType::U16,
            endian: Endian::Big,
            scaling: Scaling {
                equation: "x".to_owned(),
                unit: "kPa".to_owned(),
                decimals: 0,
            },
            values: y_vals,
            labels: y_labels,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::Fixed,
            ..AxisDef::default()
        }),
        read_only: false,
        description: "Deterministic nonplanar VE dome for 3D curvature and shading verification."
            .to_owned(),
        ..MapDef::default()
    };
    (rom, def)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::DocumentSession;
    use crate::surface3d::math::{
        compute_quad_shade, extract_3d_grid, project_point, Surface3DState,
    };

    #[test]
    fn nonplanar_ve_grid_exhibits_genuine_curvature_and_varying_shading() {
        let (rom, def) = nonplanar_rom_and_def();
        assert_eq!(rom.len(), 4096);
        assert_eq!((def.rows, def.cols), (12, 16));

        let session = DocumentSession::from_raw("ve-nonplanar.bin", rom, vec![def], 42);
        let g = extract_3d_grid(&session, 0, false);
        assert_eq!((g.rows, g.cols), (12, 16));
        assert!(
            g.max_val - g.min_val > 30.0,
            "expected substantial Z relief"
        );

        // Second finite difference along X must vary across the dome (nonplanar curvature).
        let r = 7;
        let d2_mid = g.val(r, 9) - 2.0 * g.val(r, 8) + g.val(r, 7);
        let d2_edge = g.val(r, 2) - 2.0 * g.val(r, 1) + g.val(r, 0);
        assert!(
            (d2_mid - d2_edge).abs() > 0.25,
            "surface must be genuinely curved, not a plane ({d2_mid} vs {d2_edge})"
        );

        let y_scale = g.effective_y_scale(1.0);
        let shade_a = compute_quad_shade(
            [2.0, g.val(2, 2), 2.0],
            [3.0, g.val(2, 3), 2.0],
            [2.0, g.val(3, 2), 3.0],
            y_scale,
        );
        let shade_b = compute_quad_shade(
            [10.0, g.val(7, 10), 7.0],
            [11.0, g.val(7, 11), 7.0],
            [10.0, g.val(8, 10), 8.0],
            y_scale,
        );
        assert!(
            (shade_a - shade_b).abs() > 0.05,
            "Lambertian shading must vary across curved slopes ({shade_a} vs {shade_b})"
        );

        // Orbit, zoom, pan, and reset sanity.
        let mut cam = Surface3DState::default();
        let scale = g.base_screen_scale(800.0, 500.0, &cam);
        let p0 = project_point(
            8.0,
            g.val(7, 8),
            7.0,
            g.center,
            &cam,
            0.0,
            0.0,
            800.0,
            500.0,
            scale,
            y_scale,
        )
        .0;
        cam.yaw += 0.6;
        cam.pan_x += 24.0;
        let p1 = project_point(
            8.0,
            g.val(7, 8),
            7.0,
            g.center,
            &cam,
            0.0,
            0.0,
            800.0,
            500.0,
            scale,
            y_scale,
        )
        .0;
        assert!((p1[0] - p0[0]).hypot(p1[1] - p0[1]) > 15.0);
        cam.reset_camera();
        let p_reset = project_point(
            8.0,
            g.val(7, 8),
            7.0,
            g.center,
            &cam,
            0.0,
            0.0,
            800.0,
            500.0,
            scale,
            y_scale,
        )
        .0;
        assert!((p_reset[0] - p0[0]).abs() < 1e-6);
    }
}
