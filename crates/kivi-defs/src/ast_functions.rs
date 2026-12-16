use super::{check_finite, f64_to_i64_wrap, validate_shift, CallArg, Parser, MAX_THAT_DEPTH};

impl<'a, 'b> Parser<'a, 'b> {
    pub(super) fn eval_function(&self, name: &str, raw_args: &[CallArg]) -> Result<f64, String> {
        if !self.eval_enabled {
            return Ok(0.0);
        }
        if name == "THAT" {
            if raw_args.is_empty() || raw_args.len() > 4 {
                return Err(format!("THAT() expects 1..=4 arguments, got {}", raw_args.len()));
            }
            if self.ctx.eval_depth >= MAX_THAT_DEPTH {
                return Err(format!(
                    "THAT() recursion depth limit ({MAX_THAT_DEPTH}) exceeded"
                ));
            }
            let Some(reader) = self.ctx.that_reader else {
                return Err("Linked object reader unavailable for THAT(...)".to_string());
            };
            let uid = match &raw_args[0] {
                CallArg::Str(s) => s.trim().to_string(),
                CallArg::Num(n) => {
                    if !n.is_finite() || *n < 0.0 {
                        return Err(format!("THAT() invalid object id: {n}"));
                    }
                    format!("{}", n.round() as u64)
                }
            };
            let row = raw_args
                .get(1)
                .map(CallArg::as_num)
                .transpose()?
                .unwrap_or(0.0)
                .max(0.0)
                .round() as usize;
            let col = raw_args
                .get(2)
                .map(CallArg::as_num)
                .transpose()?
                .unwrap_or(0.0)
                .max(0.0)
                .round() as usize;
            let precalc = raw_args
                .get(3)
                .map(CallArg::as_num)
                .transpose()?
                .unwrap_or(0.0)
                != 0.0;
            return check_finite(reader(&uid, row, col, precalc, self.ctx.eval_depth + 1)?);
        }

        let args: Vec<f64> = raw_args
            .iter()
            .map(CallArg::as_num)
            .collect::<Result<Vec<_>, _>>()?;

        let expect_arity = |n: usize| -> Result<(), String> {
            if args.len() != n {
                Err(format!("{name}() expects {n} argument(s), got {}", args.len()))
            } else {
                Ok(())
            }
        };
        let expect_min_arity = |min: usize| -> Result<(), String> {
            if args.len() < min {
                Err(format!(
                    "{name}() expects at least {min} argument(s), got {}",
                    args.len()
                ))
            } else {
                Ok(())
            }
        };

        let result = match name {
            "ABS" => {
                expect_arity(1)?;
                args[0].abs()
            }
            "SQRT" => {
                expect_arity(1)?;
                if args[0] < 0.0 {
                    return Err("SQRT() domain error".to_string());
                }
                args[0].sqrt()
            }
            "SQR" => {
                expect_arity(1)?;
                args[0] * args[0]
            }
            "POW" => {
                expect_arity(2)?;
                args[0].powf(args[1])
            }
            "EXP" => {
                expect_arity(1)?;
                args[0].exp()
            }
            "LN" => {
                expect_arity(1)?;
                if args[0] <= 0.0 {
                    return Err("LN() domain error".to_string());
                }
                args[0].ln()
            }
            "LOG" => {
                if args.len() == 1 {
                    if args[0] <= 0.0 {
                        return Err("LOG() domain error".to_string());
                    }
                    args[0].ln()
                } else if args.len() == 2 {
                    if args[0] <= 0.0 || args[1] <= 0.0 || (args[1] - 1.0).abs() < 1e-12 {
                        return Err("LOG() base/value domain error".to_string());
                    }
                    args[0].log(args[1])
                } else {
                    return Err(format!("LOG() expects 1 or 2 arguments, got {}", args.len()));
                }
            }
            "LOG10" => {
                expect_arity(1)?;
                if args[0] <= 0.0 {
                    return Err("LOG10() domain error".to_string());
                }
                args[0].log10()
            }
            "LOG2" => {
                expect_arity(1)?;
                if args[0] <= 0.0 {
                    return Err("LOG2() domain error".to_string());
                }
                args[0].log2()
            }
            "SIN" => {
                expect_arity(1)?;
                args[0].sin()
            }
            "COS" => {
                expect_arity(1)?;
                args[0].cos()
            }
            "TAN" => {
                expect_arity(1)?;
                args[0].tan()
            }
            "ASIN" => {
                expect_arity(1)?;
                if args[0] < -1.0 || args[0] > 1.0 {
                    return Err("ASIN() domain error".to_string());
                }
                args[0].asin()
            }
            "ACOS" => {
                expect_arity(1)?;
                if args[0] < -1.0 || args[0] > 1.0 {
                    return Err("ACOS() domain error".to_string());
                }
                args[0].acos()
            }
            "ATAN" => {
                expect_arity(1)?;
                args[0].atan()
            }
            "ATAN2" => {
                expect_arity(2)?;
                args[0].atan2(args[1])
            }
            "SINH" => {
                expect_arity(1)?;
                args[0].sinh()
            }
            "COSH" => {
                expect_arity(1)?;
                args[0].cosh()
            }
            "TANH" => {
                expect_arity(1)?;
                args[0].tanh()
            }
            "ASINH" => {
                expect_arity(1)?;
                args[0].asinh()
            }
            "ACOSH" => {
                expect_arity(1)?;
                if args[0] < 1.0 {
                    return Err("ACOSH() domain error".to_string());
                }
                args[0].acosh()
            }
            "ATANH" => {
                expect_arity(1)?;
                if args[0] <= -1.0 || args[0] >= 1.0 {
                    return Err("ATANH() domain error".to_string());
                }
                args[0].atanh()
            }
            "RADIANS" => {
                expect_arity(1)?;
                args[0].to_radians()
            }
            "DEGREES" => {
                expect_arity(1)?;
                args[0].to_degrees()
            }
            "ROUND" => {
                if args.len() == 1 {
                    args[0].round()
                } else if args.len() == 2 {
                    let digits = args[1].trunc() as i32;
                    let scale = 10f64.powi(digits.clamp(-12, 12));
                    (args[0] * scale).round() / scale
                } else {
                    return Err(format!("ROUND() expects 1 or 2 arguments, got {}", args.len()));
                }
            }
            "MROUND" => {
                expect_arity(2)?;
                let step = args[1].abs();
                if step == 0.0 {
                    0.0
                } else {
                    (args[0] / step).round() * step
                }
            }
            "FLOOR" => {
                if args.len() == 1 {
                    args[0].floor()
                } else if args.len() == 2 {
                    let step = args[1].abs();
                    if step == 0.0 {
                        return Err("FLOOR() step must be non-zero".to_string());
                    }
                    (args[0] / step).floor() * step
                } else {
                    return Err(format!("FLOOR() expects 1 or 2 arguments, got {}", args.len()));
                }
            }
            "CEIL" | "CEILING" => {
                if args.len() == 1 {
                    args[0].ceil()
                } else if args.len() == 2 {
                    let step = args[1].abs();
                    if step == 0.0 {
                        return Err("CEILING() step must be non-zero".to_string());
                    }
                    (args[0] / step).ceil() * step
                } else {
                    return Err(format!(
                        "{name}() expects 1 or 2 arguments, got {}",
                        args.len()
                    ));
                }
            }
            "TRUNC" => {
                expect_arity(1)?;
                args[0].trunc()
            }
            "SIGN" => {
                expect_arity(1)?;
                if args[0] > 0.0 {
                    1.0
                } else if args[0] < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
            "MOD" => {
                expect_arity(2)?;
                if args[1] == 0.0 {
                    return Err("MOD() divisor cannot be zero".to_string());
                }
                args[0] % args[1]
            }
            "MIN" => {
                expect_min_arity(1)?;
                args.iter().copied().fold(f64::INFINITY, f64::min)
            }
            "MAX" => {
                expect_min_arity(1)?;
                args.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            }
            "SUM" => {
                expect_min_arity(1)?;
                args.iter().sum()
            }
            "AVG" => {
                expect_min_arity(1)?;
                args.iter().sum::<f64>() / (args.len() as f64)
            }
            "IF" => {
                expect_arity(3)?;
                if args[0] != 0.0 { args[1] } else { args[2] }
            }
            "CLAMP" => {
                expect_arity(3)?;
                let lo = args[1].min(args[2]);
                let hi = args[1].max(args[2]);
                args[0].clamp(lo, hi)
            }
            "XOR" => {
                expect_arity(2)?;
                (f64_to_i64_wrap(args[0])? ^ f64_to_i64_wrap(args[1])?) as f64
            }
            "GETBIT" | "TESTBIT" => {
                expect_arity(2)?;
                let bit = validate_shift(args[1])?;
                if (f64_to_i64_wrap(args[0])? >> bit) & 1 != 0 {
                    1.0
                } else {
                    0.0
                }
            }
            "ROW" => {
                expect_arity(0)?;
                self.ctx.row as f64
            }
            "COL" => {
                expect_arity(0)?;
                self.ctx.col as f64
            }
            "ROWS" => {
                expect_arity(0)?;
                self.ctx.rows as f64
            }
            "COLS" => {
                expect_arity(0)?;
                self.ctx.cols as f64
            }
            "INDEX" => {
                expect_arity(0)?;
                (self.ctx.row.saturating_mul(self.ctx.cols.max(1)).saturating_add(self.ctx.col))
                    as f64
            }
            "INDEXES" => {
                expect_arity(0)?;
                self.ctx.rows.saturating_mul(self.ctx.cols) as f64
            }
            "ADDRESS" => match args.len() {
                0 => self.ctx.cell_address as f64,
                1..=4 => {
                    let Some(reader) = self.ctx.rom_reader else {
                        return Err("ROM reader unavailable for ADDRESS(...)".to_string());
                    };
                    let raw_addr = args[0];
                    if !raw_addr.is_finite() || raw_addr < 0.0 {
                        return Err(format!("ADDRESS() invalid address {raw_addr}"));
                    }
                    let eff_addr = (raw_addr.round() as i64).saturating_add(self.ctx.base_offset);
                    if eff_addr < 0 {
                        return Err("ADDRESS() resolves to negative ROM offset".to_string());
                    }
                    let size_bits = args.get(1).copied().unwrap_or(8.0).round() as i64;
                    let bits: u8 = match size_bits {
                        8 | 16 | 32 => size_bits as u8,
                        _ => return Err(format!("ADDRESS() unsupported sizebits {size_bits}")),
                    };
                    let lsb_first = args.get(2).copied().unwrap_or(1.0) != 0.0;
                    let signed = args.get(3).copied().unwrap_or(0.0) != 0.0;
                    reader(eff_addr as usize, bits, lsb_first, signed)?
                }
                n => return Err(format!("ADDRESS() expects 0..=4 arguments, got {n}")),
            },
            "THIS" => {
                let checked_delta = |raw: f64, label: &str| -> Result<isize, String> {
                    if !raw.is_finite() {
                        return Err(format!("THIS() {label} index is non-finite"));
                    }
                    let rounded = raw.round();
                    if rounded < (isize::MIN as f64) || rounded > (isize::MAX as f64) {
                        return Err(format!("THIS() {label} offset overflows index range"));
                    }
                    Ok(rounded as isize)
                };
                match args.len() {
                    0 => self.x_val,
                    1 => {
                        let dr = checked_delta(args[0], "row/col")?;
                        let base_r = isize::try_from(self.ctx.row)
                            .map_err(|_| "THIS() row index overflow".to_string())?;
                        let base_c = isize::try_from(self.ctx.col)
                            .map_err(|_| "THIS() col index overflow".to_string())?;
                        let (tr, tc) = if self.ctx.rows <= 1 {
                            (
                                0isize,
                                base_c
                                    .checked_add(dr)
                                    .ok_or_else(|| "THIS() col offset overflow".to_string())?,
                            )
                        } else {
                            (
                                base_r
                                    .checked_add(dr)
                                    .ok_or_else(|| "THIS() row offset overflow".to_string())?,
                                base_c,
                            )
                        };
                        self.read_relative_cell(tr, tc, false)?
                    }
                    2 => {
                        let dr = checked_delta(args[0], "row")?;
                        let dc = checked_delta(args[1], "col")?;
                        let base_r = isize::try_from(self.ctx.row)
                            .map_err(|_| "THIS() row index overflow".to_string())?;
                        let base_c = isize::try_from(self.ctx.col)
                            .map_err(|_| "THIS() col index overflow".to_string())?;
                        let tr = base_r
                            .checked_add(dr)
                            .ok_or_else(|| "THIS() row offset overflow".to_string())?;
                        let tc = base_c
                            .checked_add(dc)
                            .ok_or_else(|| "THIS() col offset overflow".to_string())?;
                        self.read_relative_cell(tr, tc, false)?
                    }
                    n => return Err(format!("THIS() expects 0..2 arguments, got {n}")),
                }
            }
            "CELL" => {
                if args.len() != 2 && args.len() != 3 {
                    return Err(format!("CELL() expects 2 or 3 arguments, got {}", args.len()));
                }
                if !args[0].is_finite() || !args[1].is_finite() {
                    return Err("CELL() indices must be finite".to_string());
                }
                let r_f = args[0].round();
                let c_f = args[1].round();
                if r_f < (isize::MIN as f64)
                    || r_f > (isize::MAX as f64)
                    || c_f < (isize::MIN as f64)
                    || c_f > (isize::MAX as f64)
                {
                    return Err("CELL() index overflows platform index range".to_string());
                }
                let use_raw = args.get(2).copied().unwrap_or(0.0) != 0.0;
                self.read_relative_cell(r_f as isize, c_f as isize, use_raw)?
            }
            _ => return Err(format!("Unknown function '{name}'")),
        };

        check_finite(result)
    }

}
