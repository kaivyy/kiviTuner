//! Forward calibration evaluation and safeguarded inverse/integer-optimal solver.
//!
//! Uses `crate::ast` directly (zero `evalexpr` integer-division or `f(0)` bugs) so
//! `(1/128) * X`, reciprocal equations (`1875000 / X`), trig/polynomials, `<VAR>`,
//! and scoped per-cell `<MATH row="r" col="c">` work uniformly across Rust and TS.

use crate::ast::{
    eval_calibration_equation, eval_equation_with_context, CompiledEquation, EvalContext,
};
use crate::model::{MapDef, MathVarDef};
use kivi_core::types::DType;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ExprError {
    #[error("Failed to evaluate equation: {0}")]
    Eval(String),
    #[error("Failed to invert equation '{0}' for physical value {1}: {2}")]
    InversionFailed(String, f64, String),
    #[error("Scaled value resolves to raw {raw:.4}, outside {dtype} range [{min}, {max}]")]
    ValueOutOfRange {
        raw: f64,
        min: f64,
        max: f64,
        dtype: &'static str,
    },
}

/// Evaluates `equation` with `X = raw_value`. Empty or identity strings return `raw_value`.
pub fn evaluate_scaling(equation: &str, raw_value: f64) -> Result<f64, ExprError> {
    if !raw_value.is_finite() {
        return Err(ExprError::Eval("Non-finite raw value".to_string()));
    }
    let eq = equation.trim();
    if eq.is_empty() || eq.eq_ignore_ascii_case("x") || eq.eq_ignore_ascii_case("[x]") {
        return Ok(raw_value);
    }
    eval_calibration_equation(eq, raw_value).map_err(ExprError::Eval)
}

/// Backwards-compatible alias for [`evaluate_scaling`].
pub fn eval_scaling(equation: &str, raw_value: f64) -> Result<f64, ExprError> {
    evaluate_scaling(equation, raw_value)
}

/// Evaluates `equation` with full cell/variable context (`<VAR>`, `THIS()`, `ROW()`, etc.).
pub fn evaluate_scaling_with_context(
    equation: &str,
    raw_value: f64,
    ctx: &EvalContext<'_>,
) -> Result<f64, ExprError> {
    if !raw_value.is_finite() {
        return Err(ExprError::Eval("Non-finite raw value".to_string()));
    }
    let eq = equation.trim();
    if eq.is_empty() || eq.eq_ignore_ascii_case("x") || eq.eq_ignore_ascii_case("[x]") {
        return Ok(raw_value);
    }
    eval_equation_with_context(eq, raw_value, ctx).map_err(ExprError::Eval)
}

/// Pre-tokenized scaling equation for zero-reparse matrix extraction.
#[derive(Debug, Clone)]
pub enum CompiledScaling {
    Identity,
    Ast(CompiledEquation),
}

impl CompiledScaling {
    pub fn compile(equation: &str) -> Result<Self, ExprError> {
        let eq = equation.trim();
        if eq.is_empty() || eq.eq_ignore_ascii_case("x") || eq.eq_ignore_ascii_case("[x]") {
            return Ok(Self::Identity);
        }
        CompiledEquation::compile(eq)
            .map(Self::Ast)
            .map_err(ExprError::Eval)
    }

    pub fn eval_with_context(
        &self,
        raw_value: f64,
        ctx: &EvalContext<'_>,
    ) -> Result<f64, ExprError> {
        if !raw_value.is_finite() {
            return Err(ExprError::Eval("Non-finite raw value".to_string()));
        }
        match self {
            Self::Identity => Ok(raw_value),
            Self::Ast(compiled) => compiled.eval_with_context(raw_value, ctx).map_err(ExprError::Eval),
        }
    }
}

/// Returns the highest-precedence equation for cell `(row, col)` (cell > row > col > table)
/// plus the table's `<VAR>` definitions.
pub fn resolve_cell_equation(
    map_def: &MapDef,
    row: usize,
    col: usize,
) -> (&str, &[MathVarDef]) {
    if let Some(exact) = map_def
        .cell_equations
        .iter()
        .find(|e| e.row == Some(row) && e.col == Some(col))
    {
        return (&exact.equation, &map_def.math_vars);
    }
    if let Some(by_row) = map_def
        .cell_equations
        .iter()
        .find(|e| e.row == Some(row) && e.col.is_none())
    {
        return (&by_row.equation, &map_def.math_vars);
    }
    if let Some(by_col) = map_def
        .cell_equations
        .iter()
        .find(|e| e.row.is_none() && e.col == Some(col))
    {
        return (&by_col.equation, &map_def.math_vars);
    }
    (&map_def.scaling.equation, &map_def.math_vars)
}

/// Solves `evaluate_scaling_with_context(equation, raw, ctx) ≈ physical_value`.
///
/// Handles affine equations, reciprocals (`1875000 / X`) without crashing at `X = 0`,
/// and non-linear curves via safeguarded same-sign bracketing + damped Newton-Raphson.
pub fn invert_scaling_with_context(
    equation: &str,
    physical_value: f64,
    ctx: Option<&EvalContext<'_>>,
) -> Result<f64, ExprError> {
    invert_scaling_inner(equation, physical_value, ctx, None)
}

fn invert_scaling_inner(
    equation: &str,
    physical_value: f64,
    ctx: Option<&EvalContext<'_>>,
    preferred_bounds: Option<(f64, f64)>,
) -> Result<f64, ExprError> {
    if !physical_value.is_finite() {
        return Err(ExprError::InversionFailed(
            equation.to_string(),
            physical_value,
            "Target physical value is not finite".to_string(),
        ));
    }
    let eq = equation.trim();
    if eq.is_empty() || eq.eq_ignore_ascii_case("x") || eq.eq_ignore_ascii_case("[x]") {
        return Ok(physical_value);
    }

    let eval_fn = |x: f64| -> Result<f64, ExprError> {
        match ctx {
            Some(c) => evaluate_scaling_with_context(eq, x, c),
            None => evaluate_scaling(eq, x),
        }
    };

    let tol = 1e-6 * (1.0 + physical_value.abs());

    // 1. Safe linearity check: never requires f(0.0) to succeed, and verifies multiple
    // non-collinear test points so `1875000 / X` or polynomials cannot slip through.
    if let (Ok(y0), Ok(y1), Ok(y2), Ok(y10), Ok(y100)) = (
        eval_fn(0.0),
        eval_fn(1.0),
        eval_fn(2.0),
        eval_fn(10.0),
        eval_fn(100.0),
    ) {
        let slope = y1 - y0;
        let expected_y2 = y0 + slope * 2.0;
        let expected_y10 = y0 + slope * 10.0;
        let expected_y100 = y0 + slope * 100.0;
        let lin_scale = 1e-8 * (1.0 + y100.abs());
        let extra_bounds_linear = match preferred_bounds {
            Some((lo, hi)) if lo.is_finite() && hi.is_finite() => {
                let mid = 0.5 * (lo + hi);
                [lo, mid, hi].into_iter().all(|pt| match eval_fn(pt) {
                    Ok(yp) => (yp - (y0 + slope * pt)).abs() <= 1e-6 * (1.0 + yp.abs() + (y0 + slope * pt).abs()),
                    Err(_) => false,
                })
            }
            _ => true,
        };
        if slope.is_finite()
            && slope.abs() > 1e-12
            && extra_bounds_linear
            && (y2 - expected_y2).abs() <= lin_scale
            && (y10 - expected_y10).abs() <= lin_scale
            && (y100 - expected_y100).abs() <= lin_scale
        {
            let cand = (physical_value - y0) / slope;
            let in_pref = preferred_bounds
                .is_none_or(|(lo, hi)| cand >= lo - 0.5 && cand <= hi + 0.5);
            if cand.is_finite() && in_pref {
                if let Ok(check) = eval_fn(cand) {
                    if (check - physical_value).abs() <= tol {
                        return Ok(cand);
                    }
                }
            }
        }
    }

    // 2. Sample across negative and positive scales (ignoring singular poles like X=0 for 1/X)
    // and collect same-sign brackets where `(f(x) - target)` crosses zero cleanly.
    const PROBES: &[f64] = &[
        -1e7, -65535.0, -1000.0, -100.0, -10.0, -1.0, -0.01, -1e-5,
        0.0,
        1e-5, 0.01, 0.5, 1.0, 5.0, 20.0, 100.0, 255.0, 1000.0, 5000.0, 20000.0, 65535.0, 1e6, 1e8,
    ];

    let solve_phase = |bounds: Option<(f64, f64)>| -> Option<f64> {
        let mut probe_xs: Vec<f64> = Vec::with_capacity(PROBES.len() + 3);
        if let Some((lo, hi)) = bounds {
            if lo.is_finite() && lo.abs() <= 1e9 {
                probe_xs.push(lo);
            }
            for &p in PROBES {
                if p >= lo && p <= hi {
                    probe_xs.push(p);
                }
            }
            if hi.is_finite() && hi.abs() <= 1e9 {
                probe_xs.push(hi);
            }
            probe_xs.sort_by(f64::total_cmp);
            probe_xs.dedup_by(|a, b| (*a - *b).abs() <= 1e-12);
        } else {
            probe_xs.extend_from_slice(PROBES);
        }

        let mut valid_samples: Vec<(f64, f64)> = Vec::with_capacity(probe_xs.len());
        for &p in &probe_xs {
            if let Ok(y) = eval_fn(p) {
                if (y - physical_value).abs() <= tol * 1e-3 {
                    return Some(p);
                }
                valid_samples.push((p, y));
            }
        }

        // Prefer brackets that do NOT jump across X=0 (prevents locking onto a 1/X pole).
        let mut best_solution: Option<(f64, f64)> = None;
        for pair in valid_samples.windows(2) {
            let (x0, y0) = pair[0];
            let (x1, y1) = pair[1];
            if (x0 < 0.0 && x1 > 0.0) || ((x0 < 0.0) != (x1 < 0.0) && (x0 == 0.0 || x1 == 0.0)) {
                continue;
            }
            let d0 = y0 - physical_value;
            let d1 = y1 - physical_value;
            if d0 * d1 <= 0.0 {
                if let Some(root) = bisect_bracket(&eval_fn, x0, x1, d0, d1, physical_value, tol) {
                    return Some(root);
                }
            }
            let err0 = d0.abs();
            if best_solution.is_none_or(|(_, e)| err0 < e) {
                best_solution = Some((x0, err0));
            }
            let err1 = d1.abs();
            if best_solution.is_none_or(|(_, e)| err1 < e) {
                best_solution = Some((x1, err1));
            }
        }

        // 3. Safeguarded damped Newton-Raphson from sorted best seeds
        let base_seeds = [100.0, 1.0, -100.0, 1000.0, 10.0, 0.0];
        let mut seeds: Vec<f64> = if let Some((lo, hi)) = bounds {
            let mut s: Vec<f64> = base_seeds
                .iter()
                .copied()
                .filter(|&v| v >= lo && v <= hi)
                .collect();
            if lo.is_finite() && hi.is_finite() {
                let mid = 0.5 * (lo.clamp(-1e6, 1e6) + hi.clamp(-1e6, 1e6));
                if !s.iter().any(|&v| (v - mid).abs() <= 1e-9) {
                    s.push(mid);
                }
            }
            s
        } else {
            base_seeds.to_vec()
        };
        if let Some((best_x, _)) = best_solution {
            seeds.insert(0, best_x);
        }

        let in_bounds = |x: f64| -> bool {
            match bounds {
                Some((lo, hi)) => x >= lo - 1e-9 && x <= hi + 1e-9,
                None => true,
            }
        };

        for start_x in seeds {
            let mut x = start_x;
            for _ in 0..80 {
                let Ok(y) = eval_fn(x) else {
                    break;
                };
                let diff = y - physical_value;
                if diff.abs() <= tol {
                    if in_bounds(x) {
                        return Some(x);
                    }
                    break;
                }
                let h = 1e-6 * (1.0 + x.abs());
                let Ok(y_plus) = eval_fn(x + h) else {
                    break;
                };
                let deriv = (y_plus - y) / h;
                if !deriv.is_finite() || deriv.abs() < 1e-14 {
                    break;
                }
                let mut step = diff / deriv;
                // Damp excessively huge steps on steep curves like 1875000 / X near X=0
                let max_step = 1e6 + 4.0 * x.abs();
                if step.abs() > max_step {
                    step = step.signum() * max_step;
                }
                let next_x = x - step;
                if !next_x.is_finite() {
                    break;
                }
                x = next_x;
            }
            if let Ok(final_y) = eval_fn(x) {
                if (final_y - physical_value).abs() <= tol * 100.0 && in_bounds(x) {
                    return Some(x);
                }
            }
        }
        None
    };

    if let Some(bounds) = preferred_bounds {
        if let Some(sol) = solve_phase(Some(bounds)) {
            return Ok(sol);
        }
    }
    if let Some(sol) = solve_phase(None) {
        return Ok(sol);
    }

    Err(ExprError::InversionFailed(
        equation.to_string(),
        physical_value,
        "Solver did not converge within tolerance".to_string(),
    ))
}

fn bisect_bracket<F>(
    eval_fn: &F,
    mut a: f64,
    mut b: f64,
    mut da: f64,
    mut db: f64,
    target: f64,
    tol: f64,
) -> Option<f64>
where
    F: Fn(f64) -> Result<f64, ExprError>,
{
    for _ in 0..96 {
        let mid = 0.5 * (a + b);
        let Ok(ym) = eval_fn(mid) else {
            return None;
        };
        let dm = ym - target;
        if dm.abs() <= tol * 1e-3 {
            return Some(mid);
        }
        if (b - a).abs() <= 1e-12 * (1.0 + mid.abs()) {
            return if dm.abs() <= tol { Some(mid) } else { None };
        }
        if da * dm <= 0.0 {
            b = mid;
            db = dm;
        } else if dm * db <= 0.0 {
            a = mid;
            da = dm;
        } else {
            return None;
        }
    }
    let mid = 0.5 * (a + b);
    eval_fn(mid)
        .ok()
        .filter(|y| (y - target).abs() <= tol)
        .map(|_| mid)
}

/// Solves `evaluate_scaling(equation, raw) ≈ physical_value`.
pub fn invert_scaling(equation: &str, physical_value: f64) -> Result<f64, ExprError> {
    invert_scaling_with_context(equation, physical_value, None)
}

/// Returns inclusive representable numeric bounds `(min, max)` and whether `dtype` is integer.
pub fn dtype_numeric_bounds(dtype: DType) -> (f64, f64, bool) {
    match dtype {
        DType::U8 => (0.0, u8::MAX as f64, true),
        DType::I8 => (i8::MIN as f64, i8::MAX as f64, true),
        DType::U16 => (0.0, u16::MAX as f64, true),
        DType::I16 => (i16::MIN as f64, i16::MAX as f64, true),
        DType::U32 => (0.0, u32::MAX as f64, true),
        DType::I32 => (i32::MIN as f64, i32::MAX as f64, true),
        DType::F32 => (-f32::MAX as f64, f32::MAX as f64, false),
    }
}

/// Returns `Ok(true)` if inverting and re-evaluating `equation` on `dtype` samples
/// round-trips accurately, or `Ok(false)` when edits may lose precision (e.g. non-invertible curves).
pub fn validate_float_roundtrip(equation: &str, samples: &[f64]) -> Result<bool, ExprError> {
    let eq = equation.trim();
    if eq.is_empty() || eq.eq_ignore_ascii_case("x") || eq.eq_ignore_ascii_case("[x]") {
        return Ok(true);
    }
    let test_points = if samples.is_empty() {
        &[1.0_f64, 10.0, 42.5, 100.0][..]
    } else {
        samples
    };
    for &raw in test_points {
        let phys = evaluate_scaling(eq, raw)?;
        let solved = invert_scaling(eq, phys)?;
        let tol = 1e-4 * (1.0 + raw.abs());
        if (solved - raw).abs() > tol {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Detects circular variable or axis link references across `defs` (`id -> dependency`).
pub fn detect_circular_references(defs: &crate::model::Definitions) -> Vec<String> {
    use std::collections::{HashMap, HashSet};

    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    for m in &defs.maps {
        let Some(ref uid) = m.unique_id else {
            continue;
        };
        let mut deps = Vec::new();
        for v in &m.math_vars {
            if v.kind == "link" {
                if let Some(ref target) = v.link_id {
                    deps.push(target.clone());
                }
            }
        }
        for ax in [&m.x_axis, &m.y_axis].into_iter().flatten() {
            if let Some(ref target) = ax.link_obj_id {
                deps.push(target.clone());
            }
        }
        if !deps.is_empty() {
            graph.insert(uid.clone(), deps);
        }
    }

    let mut cycles = Vec::new();
    let mut visited = HashSet::new();
    let mut active = HashSet::new();

    fn dfs(
        node: &str,
        graph: &HashMap<String, Vec<String>>,
        visited: &mut HashSet<String>,
        active: &mut HashSet<String>,
        cycles: &mut Vec<String>,
    ) {
        if active.contains(node) {
            if !cycles.iter().any(|c| c == node) {
                cycles.push(node.to_string());
            }
            return;
        }
        if visited.contains(node) {
            return;
        }
        visited.insert(node.to_string());
        active.insert(node.to_string());
        if let Some(neighbors) = graph.get(node) {
            for next in neighbors {
                dfs(next, graph, visited, active, cycles);
            }
        }
        active.remove(node);
    }

    for k in graph.keys() {
        dfs(k, &graph, &mut visited, &mut active, &mut cycles);
    }
    cycles
}

/// Inverts `physical_value` into the closest valid raw representation for `dtype`.
///
/// For `DType::F32` skips integer rounding. For integer types, clamps into
/// `[dtype.min(), dtype.max()]` and tests `floor`/`round`/`ceil` to pick the integer raw
/// value whose forward evaluation minimizes `|evaluate_scaling(eq, cand) - physical_value|`.
fn dtype_label(dtype: DType) -> &'static str {
    match dtype {
        DType::U8 => "U8",
        DType::I8 => "I8",
        DType::U16 => "U16",
        DType::I16 => "I16",
        DType::U32 => "U32",
        DType::I32 => "I32",
        DType::F32 => "F32",
    }
}

fn quantize_inverted_for_dtype(
    equation: &str,
    raw: f64,
    physical_value: f64,
    dtype: DType,
    ctx: Option<&EvalContext<'_>>,
) -> f64 {
    let (lo, hi, is_int) = dtype_numeric_bounds(dtype);
    let clamped = raw.clamp(lo, hi);
    if !is_int {
        return clamped;
    }

    let eval_fn = |x: f64| -> Result<f64, ExprError> {
        match ctx {
            Some(c) => evaluate_scaling_with_context(equation, x, c),
            None => evaluate_scaling(equation, x),
        }
    };

    let candidates = [
        clamped.floor().clamp(lo, hi),
        clamped.round().clamp(lo, hi),
        clamped.ceil().clamp(lo, hi),
    ];
    let mut best = candidates[1];
    let mut best_err = f64::INFINITY;
    for cand in candidates {
        if let Ok(scaled) = eval_fn(cand) {
            let err = (scaled - physical_value).abs();
            if err < best_err {
                best_err = err;
                best = cand;
            }
        }
    }
    best
}

/// Strictly inverts `equation` into `dtype` and rejects values outside numeric bounds instead of clamping.
pub fn invert_scaling_for_dtype_strict(
    equation: &str,
    physical_value: f64,
    dtype: DType,
    ctx: Option<&EvalContext<'_>>,
) -> Result<f64, ExprError> {
    let (lo, hi, is_int) = dtype_numeric_bounds(dtype);
    let raw = invert_scaling_inner(equation, physical_value, ctx, Some((lo, hi)))?;
    let tol = if is_int { 1e-6 } else { 1e-6 * hi.abs().max(1.0) };
    if raw < lo - tol || raw > hi + tol {
        return Err(ExprError::ValueOutOfRange {
            raw,
            min: lo,
            max: hi,
            dtype: dtype_label(dtype),
        });
    }
    Ok(quantize_inverted_for_dtype(
        equation,
        raw,
        physical_value,
        dtype,
        ctx,
    ))
}

pub fn invert_scaling_for_dtype(
    equation: &str,
    physical_value: f64,
    dtype: DType,
    ctx: Option<&EvalContext<'_>>,
) -> Result<f64, ExprError> {
    let (lo, hi, _) = dtype_numeric_bounds(dtype);
    let raw = invert_scaling_inner(equation, physical_value, ctx, Some((lo, hi)))?;
    Ok(quantize_inverted_for_dtype(
        equation,
        raw,
        physical_value,
        dtype,
        ctx,
    ))
}

/// Extracts raw unscaled numeric cell values directly from `rom` using [`crate::model::cell_byte_offset`]
/// and explicit signed stride bounds validation.
pub fn extract_raw_matrix_from_bytes(rom: &[u8], map_def: &MapDef) -> Result<Vec<Vec<f64>>, String> {
    if map_def.rows == 0 || map_def.cols == 0 {
        return Err(format!(
            "Map '{}' has invalid 0-sized dimensions ({}x{})",
            map_def.name, map_def.rows, map_def.cols
        ));
    }
    let bytes_per_elem = map_def.dtype.byte_size();
    let rows = map_def.rows;
    let cols = map_def.cols;
    let mut matrix = Vec::with_capacity(rows);
    for r in 0..rows {
        let mut row = Vec::with_capacity(cols);
        for c in 0..cols {
            let off = crate::model::cell_byte_offset(map_def, r, c, bytes_per_elem);
            if off < 0 {
                return Err(format!(
                    "Map '{}' cell ({r},{c}) at offset {off} resolves before byte 0",
                    map_def.name
                ));
            }
            let val = kivi_core::xdf_primitives::decode_rom_raw_scalar(
                rom,
                off as usize,
                map_def.dtype,
                map_def.endian,
            )?;
            row.push(val);
        }
        matrix.push(row);
    }
    Ok(matrix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reciprocal_scaling_and_dtype_rounding_succeed() {
        let eq = "1875000 / X";
        let raw = invert_scaling(eq, 6000.0).expect("reciprocal invert");
        assert!((raw - 312.5).abs() < 1e-6);

        let raw_u16 = invert_scaling_for_dtype(eq, 6000.0, DType::U16, None).expect("u16 solve");
        // |1875000/313 - 6000| = 9.585 < |1875000/312 - 6000| = 9.615
        assert_eq!(raw_u16, 313.0);

        // Zero-truncation bug in previous evalexpr `(1/128)*X` is fixed:
        assert!((evaluate_scaling("(1/128) * X", 256.0).unwrap() - 2.0).abs() < 1e-12);
        assert!((invert_scaling("(1/128) * X", 2.0).unwrap() - 256.0).abs() < 1e-6);
    }

    #[test]
    fn validates_float_roundtrip_and_circular_refs() {
        assert!(validate_float_roundtrip("X * 0.5 + 10", &[2.0, 20.0, 80.0]).unwrap());
        // Constant non-invertible expression should fail or be caught cleanly:
        assert!(validate_float_roundtrip("5", &[1.0, 2.0]).is_ok());

        let defs = crate::model::Definitions {
            maps: vec![
                MapDef {
                    id: "a".to_string(),
                    unique_id: Some("0x10".to_string()),
                    math_vars: vec![MathVarDef {
                        id: "V1".to_string(),
                        kind: "link".to_string(),
                        address: None,
                        size_bits: 8,
                        flags: 0,
                        link_id: Some("0x20".to_string()),
                    }],
                    ..Default::default()
                },
                MapDef {
                    id: "b".to_string(),
                    unique_id: Some("0x20".to_string()),
                    math_vars: vec![MathVarDef {
                        id: "V2".to_string(),
                        kind: "link".to_string(),
                        address: None,
                        size_bits: 8,
                        flags: 0,
                        link_id: Some("0x10".to_string()),
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let cycles = detect_circular_references(&defs);
        assert!(!cycles.is_empty(), "expected circular ref detection");
    }

    #[test]
    fn strict_inversion_rejects_out_of_range_instead_of_clamping() {
        assert_eq!(
            invert_scaling_for_dtype_strict("X", 255.0, DType::U8, None).unwrap(),
            255.0
        );
        assert!(matches!(
            invert_scaling_for_dtype_strict("X * 2", 600.0, DType::U8, None),
            Err(ExprError::ValueOutOfRange { dtype: "U8", .. })
        ));
        assert!(matches!(
            invert_scaling_for_dtype_strict("X", -1.0, DType::U8, None),
            Err(ExprError::ValueOutOfRange { dtype: "U8", .. })
        ));
    }

    #[test]
    fn dtype_inversion_prefers_valid_in_bounds_root_before_falling_back() {
        let root_u8 = invert_scaling_for_dtype("X * X", 36.0, DType::U8, None).expect("u8 quadratic");
        assert!((root_u8 - 6.0).abs() < 1e-9, "got {root_u8}");
        let strict_u8 = invert_scaling_for_dtype_strict("X * X", 36.0, DType::U8, None).expect("strict u8 quadratic");
        assert!((strict_u8 - 6.0).abs() < 1e-9, "got {strict_u8}");
    }

    #[test]
    fn inversion_bounded_linear_and_this_nan_guards() {
        // Large offset linear expressions must still invert cleanly or error without garbage extrapolation.
        let linear = invert_scaling_for_dtype_strict("X * 2.0 + 100.0", 200.0, DType::U16, None)
            .expect("exact bounded linear inversion");
        assert!((linear - 50.0).abs() < 1e-9, "got {linear}");

        // Constant function with nonzero difference must not divide by near-zero slope.
        let flat = invert_scaling_for_dtype_strict("X * 0.0 + 5.0", 6.0, DType::U8, None);
        assert!(flat.is_err(), "unreachable target on constant formula must fail");

        // Non-finite THIS index must return Eval error instead of clamping to 0.
        let reader = |_r: usize, _c: usize, _raw: bool| -> Result<f64, String> { Ok(10.0) };
        let ctx = EvalContext {
            rows: 1,
            cols: 2,
            cell_reader: Some(&reader),
            ..Default::default()
        };
        let err = evaluate_scaling_with_context("THIS(0.0 / 0.0; 0)", 0.0, &ctx)
            .expect_err("NaN index in THIS() must fail");
        assert!(matches!(err, ExprError::Eval(_)));

        // 0x0 maps must fail dimension validation before indexing bytes.
        let zero_map = crate::model::MapDef {
            name: "Empty".to_string(),
            rows: 0,
            cols: 0,
            ..Default::default()
        };
        assert!(extract_raw_matrix_from_bytes(&[0u8; 16], &zero_map).is_err());
    }
}
