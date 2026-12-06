use super::*;

fn parse_f64_or_hex(tok: &str) -> Option<f64> {
    if let Some(hex) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    tok.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn find_address_extension(tokens: &[String]) -> Option<u32> {
    let pos = tokens.iter().position(|t| t == "ECU_ADDRESS_EXTENSION")?;
    tokens.get(pos + 1).and_then(|t| parse_u32_any(t))
}

fn parse_axis_descr_blocks(body: &str, diag_out: &mut Vec<String>) -> Vec<A2lAxisDescr> {
    let mut axes = Vec::new();
    let mut rest = body;
    while let Some(pos) = rest.find("/begin AXIS_DESCR") {
        let after = &rest[pos + "/begin AXIS_DESCR".len()..];
        let Some(end_pos) = after.find("/end AXIS_DESCR") else {
            diag_out.push("Unterminated nested AXIS_DESCR skipped".to_string());
            break;
        };
        let sub = &after[..end_pos];
        let mut fix_axis_values = Vec::new();
        if let Some(list_pos) = sub.find("/begin FIX_AXIS_PAR_LIST") {
            let after_list = &sub[list_pos + "/begin FIX_AXIS_PAR_LIST".len()..];
            if let Some(end_list) = after_list.find("/end FIX_AXIS_PAR_LIST") {
                for tok in tokenize(&after_list[..end_list]) {
                    if fix_axis_values.len() >= 4096 {
                        break;
                    }
                    if let Some(v) = parse_f64_or_hex(&tok) {
                        fix_axis_values.push(v);
                    }
                }
            }
        }
        let tokens = tokenize(&strip_subblocks(sub));
        if fix_axis_values.is_empty() {
            if let Some(i) = tokens.iter().position(|t| t == "FIX_AXIS_PAR") {
                if let (Some(offset), Some(Ok(shift)), Some(Ok(num))) = (
                    tokens.get(i + 1).and_then(|s| parse_f64_or_hex(s)),
                    tokens.get(i + 2).map(|s| s.parse::<i32>()),
                    tokens.get(i + 3).map(|s| s.parse::<usize>()),
                ) {
                    if offset.is_finite() && (-30..=30).contains(&shift) {
                        let step = 2f64.powi(shift);
                        let cap = num.min(4096);
                        for k in 0..cap {
                            fix_axis_values.push(offset + (k as f64) * step);
                        }
                    }
                }
            } else if let Some(i) = tokens.iter().position(|t| t == "FIX_AXIS_PAR_DIST") {
                if let (Some(offset), Some(dist), Some(Ok(num))) = (
                    tokens.get(i + 1).and_then(|s| parse_f64_or_hex(s)),
                    tokens.get(i + 2).and_then(|s| parse_f64_or_hex(s)),
                    tokens.get(i + 3).map(|s| s.parse::<usize>()),
                ) {
                    if offset.is_finite() && dist.is_finite() {
                        let cap = num.min(4096);
                        for k in 0..cap {
                            fix_axis_values.push(offset + (k as f64) * dist);
                        }
                    }
                }
            }
        }
        // Standard: attribute, input_quantity, conversion, max_axis_points, lower_limit, upper_limit
        // RE stub fallback (e.g. PCR21 RAIL_PATH): attribute, input_quantity, conversion, max_axis_points
        let parsed_axis = if tokens.len() >= 6 {
            match (
                tokens[3].parse::<usize>(),
                tokens[4].parse::<f64>(),
                tokens[5].parse::<f64>(),
            ) {
                (Ok(pts), Ok(lo), Ok(hi)) => Some((pts, lo, hi)),
                _ => None,
            }
        } else {
            None
        }
        .or_else(|| {
            if tokens.len() >= 4 {
                tokens[3].parse::<usize>().ok().map(|pts| (pts, 0.0, 65535.0))
            } else {
                None
            }
        });
        if let Some((pts, lo, hi)) = parsed_axis {
            let axis_pts_ref = tokens
                .iter()
                .position(|t| t == "AXIS_PTS_REF")
                .and_then(|i| tokens.get(i + 1).cloned());
            let byte_order = find_byte_order(&tokens);
            axes.push(A2lAxisDescr {
                attribute: tokens[0].clone(),
                input_quantity: tokens[1].clone(),
                conversion: tokens[2].clone(),
                max_axis_points: pts,
                lower_limit: lo,
                upper_limit: hi,
                axis_pts_ref,
                byte_order,
                fix_axis_values,
            });
        }
        rest = &after[end_pos + "/end AXIS_DESCR".len()..];
    }
    axes
}

fn is_plain_dim_token(tok: &str, max_dim: usize) -> Option<usize> {
    if !tok.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    tok.parse::<usize>().ok().filter(|&v| (1..=max_dim).contains(&v))
}

/// Parse one `CHARACTERISTIC` body.
pub(super) fn parse_characteristic(body: &str) -> Option<A2lCharacteristic> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    if tokens.len() < 8 {
        return None;
    }
    let address = parse_u32_any(&tokens[3])?;
    let kind = A2lCharacteristicType::from_token(&tokens[2]);
    let byte_order = find_byte_order(&tokens);
    let address_extension = find_address_extension(&tokens);
    let number = tokens
        .iter()
        .position(|t| t == "NUMBER")
        .and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let mut matrix_dim = Vec::new();
    if let Some(pos) = tokens.iter().position(|t| t == "MATRIX_DIM") {
        for tok in tokens.iter().skip(pos + 1).take(3) {
            if let Ok(dim) = tok.parse::<usize>() {
                matrix_dim.push(dim);
            } else {
                break;
            }
        }
    }
    let mut _ignored_sub_diag = Vec::new();
    let axes = parse_axis_descr_blocks(body, &mut _ignored_sub_diag);

    let (lower_limit, upper_limit) = if tokens.len() == 8 || tokens[8].parse::<f64>().is_err() {
        // Stub RE syntax without LowerLimit (EOF or A2L keyword immediately at tokens[8])
        (0.0, tokens[7].parse::<f64>().ok()?)
    } else if axes.is_empty()
        && matrix_dim.is_empty()
        && matches!(kind, A2lCharacteristicType::Map)
        && tokens.len() >= 10
        && is_plain_dim_token(&tokens[8], 256).is_some()
        && is_plain_dim_token(&tokens[9], 256).is_some()
        && (tokens.len() == 10 || !tokens[10].bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    {
        // Stub RE MAP syntax: ... UpperLimit rows cols
        matrix_dim.push(tokens[8].parse::<usize>().unwrap_or(1));
        matrix_dim.push(tokens[9].parse::<usize>().unwrap_or(1));
        (0.0, tokens[7].parse::<f64>().ok()?)
    } else if axes.is_empty()
        && matrix_dim.is_empty()
        && number.is_none()
        && matches!(kind, A2lCharacteristicType::Curve)
        && tokens.len() >= 9
        && is_plain_dim_token(&tokens[8], 512).is_some()
        && (tokens.len() == 9 || !tokens[9].bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    {
        matrix_dim.push(tokens[8].parse::<usize>().unwrap_or(1));
        (0.0, tokens[7].parse::<f64>().ok()?)
    } else {
        (tokens[7].parse::<f64>().ok()?, tokens[8].parse::<f64>().ok()?)
    };

    Some(A2lCharacteristic {
        name: tokens[0].clone(),
        description: tokens[1].clone(),
        kind,
        address,
        address_extension,
        record_layout: tokens[4].clone(),
        conversion: tokens[6].clone(),
        lower_limit,
        upper_limit,
        axes,
        byte_order,
        number,
        matrix_dim,
    })
}

pub(super) fn parse_axis_pts(body: &str) -> Option<A2lAxisPts> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    // Standard: name, desc, address, input_qty, deposit_ref, max_diff, conversion, max_pts, lo, hi
    let byte_order = find_byte_order(&tokens);
    let address_extension = find_address_extension(&tokens);
    if tokens.len() >= 10 {
        if let (Some(address), Ok(max_diff), Ok(max_axis_points), Ok(lower_limit), Ok(upper_limit)) = (
            parse_u32_any(&tokens[2]),
            tokens[5].parse::<f64>(),
            tokens[7].parse::<usize>(),
            tokens[8].parse::<f64>(),
            tokens[9].parse::<f64>(),
        ) {
            return Some(A2lAxisPts {
                name: tokens[0].clone(),
                description: tokens[1].clone(),
                address,
                address_extension,
                input_quantity: tokens[3].clone(),
                deposit: tokens[4].clone(),
                max_diff,
                conversion: tokens[6].clone(),
                max_axis_points,
                lower_limit,
                upper_limit,
                byte_order,
            });
        }
    }
    // RE stub AXIS_PTS (PCR21 REVERSE / RAIL_PATH):
    // name, desc, address, deposit_ref, max_diff, conversion, upper_limit, max_pts
    if tokens.len() >= 8 {
        if let (Some(address), Ok(max_diff), Ok(upper_limit), Ok(max_axis_points)) = (
            parse_u32_any(&tokens[2]),
            tokens[4].parse::<f64>(),
            tokens[6].parse::<f64>(),
            tokens[7].parse::<usize>(),
        ) {
            return Some(A2lAxisPts {
                name: tokens[0].clone(),
                description: tokens[1].clone(),
                address,
                address_extension,
                input_quantity: "NO_INPUT_QUANTITY".to_string(),
                deposit: tokens[3].clone(),
                max_diff,
                conversion: tokens[5].clone(),
                max_axis_points,
                lower_limit: 0.0,
                upper_limit,
                byte_order,
            });
        }
    }
    None
}

pub(super) fn parse_memory_segment(body: &str) -> Option<A2lMemorySegment> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    // name, desc, prg_type, memory_type, attribute, address, size
    if tokens.len() < 7 {
        return None;
    }
    let address = parse_u32_any(&tokens[5])?;
    let size = parse_u32_any(&tokens[6])?;
    let offsets = tokens
        .iter()
        .skip(7)
        .take(5)
        .filter_map(|t| t.parse::<i64>().ok())
        .collect();
    let address_extension = find_address_extension(&tokens);
    Some(A2lMemorySegment {
        name: tokens[0].clone(),
        description: tokens[1].clone(),
        prg_type: tokens[2].clone(),
        memory_type: tokens[3].clone(),
        attribute: tokens[4].clone(),
        address,
        size,
        offsets,
        address_extension,
    })
}

pub(super) fn parse_record_layout(body: &str) -> Option<A2lRecordLayout> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    let name = tokens.first()?.clone();
    let fnc_pos = tokens.iter().position(|t| t == "FNC_VALUES");
    let fnc_position = fnc_pos.and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let fnc_datatype = fnc_pos.and_then(|i| tokens.get(i + 2).cloned());
    let fnc_index_mode = fnc_pos.and_then(|i| tokens.get(i + 3).cloned());
    let ax_pos = tokens.iter().position(|t| t == "AXIS_PTS_X");
    let axis_x_position = ax_pos.and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let ax_datatype = ax_pos.and_then(|i| tokens.get(i + 2).cloned());
    let ay_pos = tokens.iter().position(|t| t == "AXIS_PTS_Y");
    let axis_y_position = ay_pos.and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let ay_datatype = ay_pos.and_then(|i| tokens.get(i + 2).cloned());
    let nax_pos = tokens.iter().position(|t| t == "NO_AXIS_PTS_X");
    let no_axis_pts_x_position = nax_pos.and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let no_axis_pts_x_datatype = nax_pos.and_then(|i| tokens.get(i + 2).cloned());
    let nay_pos = tokens.iter().position(|t| t == "NO_AXIS_PTS_Y");
    let no_axis_pts_y_position = nay_pos.and_then(|i| tokens.get(i + 1)?.parse::<usize>().ok());
    let no_axis_pts_y_datatype = nay_pos.and_then(|i| tokens.get(i + 2).cloned());
    Some(A2lRecordLayout {
        name,
        fnc_datatype,
        fnc_index_mode,
        axis_x_datatype: ax_datatype,
        axis_y_datatype: ay_datatype,
        fnc_position,
        axis_x_position,
        axis_y_position,
        no_axis_pts_x_position,
        no_axis_pts_x_datatype,
        no_axis_pts_y_position,
        no_axis_pts_y_datatype,
    })
}

fn parse_format_decimals(fmt: &str) -> u8 {
    if let Some(dot) = fmt.rfind('.') {
        let digits: String = fmt[dot + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(d) = digits.parse::<u8>() {
            return d.min(6);
        }
    }
    2
}

/// Parse one `COMPU_METHOD` body (`RAT_FUNC`, `LINEAR`, `FORM`, `IDENTICAL`, `TAB_*`).
pub(super) fn parse_compu_method(body: &str) -> Result<A2lConversion, String> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    if tokens.len() < 4 {
        return Err("Dropped COMPU_METHOD with < 4 tokens".to_string());
    }
    let name = tokens[0].clone();
    let unit = tokens.get(4).cloned().unwrap_or_default();
    let decimals = tokens.get(3).map(|s| parse_format_decimals(s)).unwrap_or(2);

    match tokens[2].as_str() {
        "RAT_FUNC" => {
            let Some(coeffs_at) = tokens.iter().position(|t| t == "COEFFS") else {
                return Err(format!("Dropped RAT_FUNC COMPU_METHOD '{name}' missing COEFFS"));
            };
            if tokens.len() < coeffs_at + 7 {
                return Err(format!("Dropped RAT_FUNC COMPU_METHOD '{name}' with truncated COEFFS"));
            }
            let mut coeffs = [0.0f64; 6];
            for (i, slot) in coeffs.iter_mut().enumerate() {
                let Ok(v) = tokens[coeffs_at + 1 + i].parse::<f64>() else {
                    return Err(format!(
                        "Dropped RAT_FUNC COMPU_METHOD '{name}' with non-numeric COEFFS"
                    ));
                };
                *slot = v;
            }
            Ok(A2lConversion {
                name,
                unit,
                coeffs,
                kind: A2lCompuKind::RatFunc,
                formula: None,
                compu_tab_ref: None,
                decimals,
            })
        }
        "LINEAR" => {
            let coeffs_at = tokens
                .iter()
                .position(|t| t == "COEFFS_LINEAR")
                .or_else(|| tokens.iter().position(|t| t == "COEFFS"))
                .ok_or_else(|| format!("Dropped LINEAR COMPU_METHOD '{name}' missing COEFFS_LINEAR"))?;
            if tokens.len() < coeffs_at + 3 {
                return Err(format!(
                    "Dropped LINEAR COMPU_METHOD '{name}' with truncated COEFFS_LINEAR"
                ));
            }
            let a = tokens[coeffs_at + 1]
                .parse::<f64>()
                .map_err(|_| format!("Dropped LINEAR COMPU_METHOD '{name}' invalid a"))?;
            let b = tokens[coeffs_at + 2]
                .parse::<f64>()
                .map_err(|_| format!("Dropped LINEAR COMPU_METHOD '{name}' invalid b"))?;
            Ok(A2lConversion {
                name,
                unit,
                coeffs: [a, b, 0.0, 0.0, 0.0, 0.0],
                kind: A2lCompuKind::Linear,
                formula: None,
                compu_tab_ref: None,
                decimals,
            })
        }
        "FORM" => {
            let formula = if let Some(pos) = body.find("/begin FORMULA") {
                let after = &body[pos + "/begin FORMULA".len()..];
                after
                    .find("/end FORMULA")
                    .and_then(|end| tokenize(&after[..end]).into_iter().next())
            } else {
                None
            };
            let formula = formula
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("Dropped FORM COMPU_METHOD '{name}' missing FORMULA"))?;
            Ok(A2lConversion {
                name,
                unit,
                coeffs: [0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                kind: A2lCompuKind::Form,
                formula: Some(formula),
                compu_tab_ref: None,
                decimals,
            })
        }
        "IDENTICAL" => Ok(A2lConversion {
            name,
            unit,
            coeffs: [0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            kind: A2lCompuKind::Identical,
            formula: None,
            compu_tab_ref: None,
            decimals,
        }),
        "TAB_INTP" | "TAB_NOINTP" | "TAB_VERB" => {
            let kind = match tokens[2].as_str() {
                "TAB_INTP" => A2lCompuKind::TabIntp,
                "TAB_NOINTP" => A2lCompuKind::TabNointp,
                _ => A2lCompuKind::TabVerb,
            };
            let compu_tab_ref = tokens
                .iter()
                .position(|t| t == "COMPU_TAB_REF")
                .and_then(|i| tokens.get(i + 1).cloned());
            Ok(A2lConversion {
                name,
                unit,
                coeffs: [0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                kind,
                formula: None,
                compu_tab_ref,
                decimals,
            })
        }
        other => Err(format!(
            "Ignored unsupported COMPU_METHOD '{name}' (kind={other})"
        )),
    }
}

fn parse_u32_any(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u32>().ok()
    }
}

pub(super) fn parse_compu_tab(body: &str, is_verbal: bool) -> Option<A2lCompuTab> {
    let outer = strip_subblocks(body);
    let tokens = tokenize(&outer);
    if tokens.len() < 4 {
        return None;
    }
    let name = tokens[0].clone();
    let description = tokens[1].clone();
    let count = tokens[3].parse::<usize>().unwrap_or(0);
    let mut entries = Vec::new();
    let mut idx = 4usize;
    for _ in 0..count {
        if idx + 1 >= tokens.len() {
            break;
        }
        if let Ok(key) = tokens[idx].parse::<f64>() {
            entries.push((key, tokens[idx + 1].clone()));
        }
        idx += 2;
    }
    Some(A2lCompuTab {
        name,
        description,
        is_verbal,
        entries,
    })
}

pub(super) fn parse_function_group(body: &str) -> Option<A2lFunctionGroup> {
    let outer = strip_subblocks(body);
    let outer_toks = tokenize(&outer);
    let name = outer_toks.first()?.clone();
    let description = outer_toks.get(1).cloned().unwrap_or_default();
    let mut characteristics = Vec::new();
    for tag in ["/begin DEF_CHARACTERISTIC", "/begin REF_CHARACTERISTIC"] {
        if let Some(pos) = body.find(tag) {
            let end_tag = if tag.contains("DEF_CHARACTERISTIC") {
                "/end DEF_CHARACTERISTIC"
            } else {
                "/end REF_CHARACTERISTIC"
            };
            let rest = &body[pos + tag.len()..];
            if let Some(end_pos) = rest.find(end_tag) {
                characteristics.extend(tokenize(&rest[..end_pos]));
            }
        }
    }
    Some(A2lFunctionGroup {
        name,
        description,
        characteristics,
    })
}
