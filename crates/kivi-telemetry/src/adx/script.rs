use kivi_defs::ast::{eval_equation_with_context, EvalContext};
use std::collections::HashMap;

const ADX_SCRIPT_MAX_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const ADX_SCRIPT_MAX_INSTRUCTIONS: usize = 10_000;

/// Safe, bounded ADX scripting interpreter supporting variables, `if (...)`, buffers (`<= 4 MiB`),
/// checksums, parameter injection, and formatted output strings.
#[derive(Debug)]
pub struct AdxScriptEngine {
    pub vars: HashMap<String, f64>,
    pub buffers: HashMap<String, Vec<u8>>,
    pub read_only_buffers: Vec<String>,
    pub saved_buffers: HashMap<String, (Option<String>, Vec<u8>)>,
    pub params: HashMap<String, f64>,
    pub logs: Vec<String>,
    pub display_text: Option<String>,
    text_buf: String,
    instructions: usize,
}

impl Default for AdxScriptEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AdxScriptEngine {
    pub fn new() -> Self {
        let mut engine = Self {
            vars: HashMap::new(),
            buffers: HashMap::new(),
            read_only_buffers: Vec::new(),
            saved_buffers: HashMap::new(),
            params: HashMap::new(),
            logs: Vec::new(),
            display_text: None,
            text_buf: String::new(),
            instructions: 0,
        };
        engine.seed_reserved_context_vars();
        engine
    }

    pub fn seed_reserved_context_vars(&mut self) {
        for key in ["MACROITER", "ENTRYITER", "REPLYLEN", "RESULT"] {
            self.vars.entry(key.to_string()).or_insert(0.0);
        }
    }

    pub fn set_execution_context(
        &mut self,
        macro_iter: usize,
        entry_iter: usize,
        reply_len: usize,
        result: f64,
    ) {
        self.set_context_var("MACROITER", macro_iter as f64);
        self.set_context_var("ENTRYITER", entry_iter as f64);
        self.set_context_var("REPLYLEN", reply_len as f64);
        self.set_context_var("RESULT", result);
    }

    pub fn set_context_var(&mut self, name: &str, value: f64) {
        self.vars.insert(name.to_ascii_uppercase(), value);
    }

    pub fn set_read_only_buffer(&mut self, name: &str, bytes: Vec<u8>) {
        let key = name.to_string();
        if !self.read_only_buffers.contains(&key) {
            self.read_only_buffers.push(key.clone());
        }
        self.buffers.insert(key, bytes.into_iter().take(ADX_SCRIPT_MAX_BUFFER_BYTES).collect());
    }

    fn check_budget(&mut self) -> Result<(), String> {
        self.instructions += 1;
        if self.instructions > ADX_SCRIPT_MAX_INSTRUCTIONS {
            return Err(format!(
                "ADX script exceeded instruction limit ({ADX_SCRIPT_MAX_INSTRUCTIONS})"
            ));
        }
        Ok(())
    }

    fn eval_num(&self, expr: &str) -> Result<f64, String> {
        let ctx = EvalContext {
            vars: Some(&self.vars),
            ..Default::default()
        };
        eval_equation_with_context(expr, 0.0, &ctx)
    }

    /// Executes an ADX script string line by line (supporting `;` statement splits and `#` comments).
    pub fn run(&mut self, script: &str) -> Result<(), String> {
        for raw_line in script.lines() {
            let no_comment = raw_line.split('#').next().unwrap_or("").trim();
            if no_comment.is_empty() {
                continue;
            }
            for stmt in split_script_statements(no_comment) {
                let s = stmt.trim();
                if !s.is_empty() {
                    self.exec_stmt(s)?;
                }
            }
        }
        Ok(())
    }

    fn exec_stmt(&mut self, stmt: &str) -> Result<(), String> {
        self.check_budget()?;
        let trimmed = stmt.trim();
        if let Some(rest) = trimmed.strip_prefix("if") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                if let Some((cond, inner_stmt)) = split_balanced_paren(rest) {
                    let cond_val = self.eval_num(cond)?;
                    if cond_val.abs() > 1e-12 {
                        return self.exec_stmt(inner_stmt.trim());
                    }
                    return Ok(());
                }
            }
        }
        if let Some((lhs, rhs)) = split_assignment(trimmed) {
            let var_name = lhs.trim();
            if var_name.is_empty() {
                return Err("Empty variable assignment target".to_string());
            }
            let rhs_trim = rhs.trim();
            let val = if let Some(v) = self.try_exec_call(rhs_trim)? {
                v
            } else {
                self.eval_num(rhs_trim)?
            };
            self.vars.insert(var_name.to_ascii_uppercase(), val);
            return Ok(());
        }
        if self.try_exec_call(trimmed)?.is_some() {
            return Ok(());
        }
        Err(format!("Unsupported ADX script statement: '{trimmed}'"))
    }

    fn try_exec_call(&mut self, expr: &str) -> Result<Option<f64>, String> {
        let Some(open) = expr.find('(') else {
            return Ok(None);
        };
        if !expr.ends_with(')') {
            return Ok(None);
        }
        let fn_name = expr[..open].trim().to_ascii_lowercase();
        if fn_name.is_empty() || !fn_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Ok(None);
        }
        let args_raw = &expr[open + 1..expr.len() - 1];
        let args = parse_call_args(args_raw);
        let ensure_writable = |name: &str, ro: &[String]| -> Result<(), String> {
            if ro.iter().any(|r| r == name) {
                return Err(format!("Buffer '{name}' is read-only"));
            }
            Ok(())
        };

        let ret = match fn_name.as_str() {
            "buf_clear" => {
                let name = expect_str(&args, 0, &fn_name)?;
                ensure_writable(&name, &self.read_only_buffers)?;
                self.buffers.insert(name, Vec::new());
                0.0
            }
            "buf_size" => {
                let name = expect_str(&args, 0, &fn_name)?;
                self.buffers.get(&name).map(|b| b.len() as f64).unwrap_or(0.0)
            }
            "buf_byte" => {
                let name = expect_str(&args, 0, &fn_name)?;
                let idx = self.expect_int(&args, 1, &fn_name)?;
                if idx < 0 {
                    0.0
                } else {
                    self.buffers
                        .get(&name)
                        .and_then(|b| b.get(idx as usize).copied())
                        .unwrap_or(0) as f64
                }
            }
            "buf_setbyte" => {
                let name = expect_str(&args, 0, &fn_name)?;
                ensure_writable(&name, &self.read_only_buffers)?;
                let idx = self.expect_int(&args, 1, &fn_name)?;
                let val = (self.expect_int(&args, 2, &fn_name)? & 0xFF) as u8;
                let buf = self
                    .buffers
                    .get_mut(&name)
                    .ok_or_else(|| format!("Buffer '{name}' does not exist"))?;
                if idx < 0 || (idx as usize) >= buf.len() {
                    return Err(format!("buf_setbyte index {idx} out of bounds"));
                }
                buf[idx as usize] = val;
                0.0
            }
            "buf_append_byte" => {
                let name = expect_str(&args, 0, &fn_name)?;
                ensure_writable(&name, &self.read_only_buffers)?;
                let val = (self.expect_int(&args, 1, &fn_name)? & 0xFF) as u8;
                let buf = self.buffers.entry(name).or_default();
                if buf.len() >= ADX_SCRIPT_MAX_BUFFER_BYTES {
                    return Err("ADX script buffer reached 4 MiB cap".to_string());
                }
                buf.push(val);
                0.0
            }
            "buf_append" => {
                let dst = expect_str(&args, 0, &fn_name)?;
                ensure_writable(&dst, &self.read_only_buffers)?;
                let src = expect_str(&args, 1, &fn_name)?;
                let off = self.expect_int(&args, 2, &fn_name)?;
                let len = self.expect_int(&args, 3, &fn_name)?;
                if off < 0 || len < 0 {
                    return Err("buf_append offset/len cannot be negative".to_string());
                }
                let src_slice = {
                    let sbuf = self
                        .buffers
                        .get(&src)
                        .ok_or_else(|| format!("Source buffer '{src}' does not exist"))?;
                    let start = off as usize;
                    let end = start.saturating_add(len as usize);
                    if end > sbuf.len() {
                        return Err("buf_append slice out of bounds".to_string());
                    }
                    sbuf[start..end].to_vec()
                };
                let dbuf = self.buffers.entry(dst).or_default();
                if dbuf.len().saturating_add(src_slice.len()) > ADX_SCRIPT_MAX_BUFFER_BYTES {
                    return Err("ADX script buffer would exceed 4 MiB cap".to_string());
                }
                dbuf.extend_from_slice(&src_slice);
                0.0
            }
            "buf_save" => {
                let name = expect_str(&args, 0, &fn_name)?;
                let path = if args.len() >= 2 {
                    Some(expect_str(&args, 1, &fn_name)?)
                } else {
                    None
                };
                let data = self
                    .buffers
                    .get(&name)
                    .ok_or_else(|| format!("Buffer '{name}' does not exist"))?
                    .clone();
                self.saved_buffers.insert(name, (path, data));
                1.0
            }
            "checksum" => {
                let name = expect_str(&args, 0, &fn_name)?;
                let start_raw = self.expect_int(&args, 1, &fn_name)?;
                let len_raw = self.expect_int(&args, 2, &fn_name)?;
                let method = self.expect_int(&args, 3, &fn_name)?;
                if start_raw < 0 || len_raw < 0 {
                    return Err("checksum start/len cannot be negative".to_string());
                }
                let start = start_raw as usize;
                let len = len_raw as usize;
                let buf = self
                    .buffers
                    .get(&name)
                    .ok_or_else(|| format!("Buffer '{name}' does not exist"))?;
                let end = start
                    .checked_add(len)
                    .filter(|&e| e <= buf.len())
                    .ok_or_else(|| format!("checksum slice {start}..+{len} exceeds buffer '{name}' len {}", buf.len()))?;
                let sum: u32 = buf[start..end]
                    .iter()
                    .fold(0u32, |acc, &b| acc.wrapping_add(b as u32));
                let res: u32 = match method {
                    1 => sum,
                    2 => 0u32.wrapping_sub(sum),
                    3 => !sum,
                    _ => 0,
                };
                res as f64
            }
            "set_param" => {
                let label = expect_str(&args, 0, &fn_name)?;
                let v = self.expect_num_arg(&args, 1, &fn_name)?;
                self.params.insert(label, v);
                0.0
            }
            "msg" | "log" => {
                let text = expect_str(&args, 0, &fn_name)?;
                self.logs.push(text);
                0.0
            }
            "text_clear" => {
                self.text_buf.clear();
                0.0
            }
            "text_append" => {
                let s = expect_str(&args, 0, &fn_name)?;
                self.text_buf.push_str(&s);
                0.0
            }
            "text_append_num" => {
                let v = self.expect_num_arg(&args, 0, &fn_name)?;
                use std::fmt::Write;
                if args.len() >= 2 {
                    let dec = self.expect_int(&args, 1, &fn_name)?.clamp(0, 8) as usize;
                    let _ = write!(self.text_buf, "{v:.dec$}");
                } else {
                    let _ = write!(self.text_buf, "{}", v.trunc() as i64);
                }
                0.0
            }
            "text_append_hex" => {
                let v = self.expect_num_arg(&args, 0, &fn_name)?;
                let digits = self.expect_int(&args, 1, &fn_name)?;
                if !(1..=16).contains(&digits) {
                    return Err(format!("text_append_hex digits must be in 1..=16 (got {digits})"));
                }
                let raw_u64 = v.trunc() as i64 as u64;
                let width = digits as usize;
                use std::fmt::Write;
                let _ = write!(self.text_buf, "{raw_u64:0width$X}");
                0.0
            }
            "dtc_format" => {
                let hi = (self.expect_int(&args, 0, &fn_name)? & 0xFF) as u8;
                let lo = (self.expect_int(&args, 1, &fn_name)? & 0xFF) as u8;
                let prefix = match hi >> 6 {
                    0 => 'P',
                    1 => 'C',
                    2 => 'B',
                    _ => 'U',
                };
                let d1 = (hi >> 4) & 0x03;
                let d2 = hi & 0x0F;
                use std::fmt::Write;
                let _ = write!(self.text_buf, "{prefix}{d1:X}{d2:X}{lo:02X}");
                self.display_text = Some(self.text_buf.clone());
                0.0
            }
            "set_text" => {
                let text = if args.is_empty() {
                    self.text_buf.clone()
                } else {
                    expect_str(&args, 0, &fn_name)?
                };
                self.display_text = Some(text);
                0.0
            }
            _ => return Err(format!("Unknown ADX script builtin '{fn_name}'")),
        };
        Ok(Some(ret))
    }

    fn expect_num_arg(&self, args: &[String], idx: usize, fn_name: &str) -> Result<f64, String> {
        let raw = args
            .get(idx)
            .ok_or_else(|| format!("{fn_name}() missing argument #{idx}"))?;
        self.eval_num(raw)
    }

    fn expect_int(&self, args: &[String], idx: usize, fn_name: &str) -> Result<i64, String> {
        Ok(self.expect_num_arg(args, idx, fn_name)?.trunc() as i64)
    }
}

fn expect_str(args: &[String], idx: usize, fn_name: &str) -> Result<String, String> {
    let raw = args
        .get(idx)
        .ok_or_else(|| format!("{fn_name}() missing string argument #{idx}"))?
        .trim();
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        Ok(raw[1..raw.len() - 1].to_string())
    } else {
        Err(format!("{fn_name}() argument #{idx} must be a quoted string"))
    }
}

fn split_script_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut paren_depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '(' if !in_quotes => paren_depth += 1,
            ')' if !in_quotes => paren_depth = paren_depth.saturating_sub(1),
            ';' if !in_quotes && paren_depth == 0 => {
                out.push(&line[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out
}

fn split_assignment(stmt: &str) -> Option<(&str, &str)> {
    let mut in_quotes = false;
    let bytes = stmt.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && b == b'=' {
            let prev = idx.checked_sub(1).and_then(|i| bytes.get(i).copied());
            let next = bytes.get(idx + 1).copied();
            if matches!(prev, Some(b'<' | b'>' | b'!' | b'=')) || next == Some(b'=') {
                continue;
            }
            return Some((&stmt[..idx], &stmt[idx + 1..]));
        }
    }
    None
}

fn split_balanced_paren(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut in_quotes = false;
    for (idx, ch) in s.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '(' if !in_quotes => depth += 1,
            ')' if !in_quotes => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[1..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_call_args(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut in_quotes = false;
    let mut paren_depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '(' if !in_quotes => paren_depth += 1,
            ')' if !in_quotes => paren_depth = paren_depth.saturating_sub(1),
            ',' | ';' if !in_quotes && paren_depth == 0 => {
                out.push(raw[start..idx].trim().to_string());
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(raw[start..].trim().to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::AdxScriptEngine;

    #[test]
    fn seeds_reserved_execution_context_variables() {
        let mut engine = AdxScriptEngine::default();
        for key in ["MACROITER", "ENTRYITER", "REPLYLEN", "RESULT"] {
            assert_eq!(engine.vars.get(key).copied(), Some(0.0), "missing reserved var {key}");
        }
        engine.set_execution_context(3, 12, 24, 98.5);
        assert_eq!(engine.vars.get("MACROITER").copied(), Some(3.0));
        assert_eq!(engine.vars.get("ENTRYITER").copied(), Some(12.0));
        assert_eq!(engine.vars.get("REPLYLEN").copied(), Some(24.0));
        assert_eq!(engine.vars.get("RESULT").copied(), Some(98.5));
    }
}

