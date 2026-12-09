//! Safe, bounded recursive-descent mathematical AST for ECU calibration equations.
//!
//! Supports standard C/XDF arithmetic, scientific notation, hex literals,
//! `[...]` / `(...)` grouping, bit shifts, comparisons, ternary `? :`, trig/math
//! functions, `<VAR>` bindings, and cell-context functions (`THIS`, `ROW`, `COL`,
//! `ROWS`, `COLS`, `INDEX`, `INDEXES`, `ADDRESS`, `CELL`).

use std::collections::HashMap;

pub const MAX_TOKENS: usize = 1024;
pub const MAX_AST_DEPTH: usize = 128;

pub type RomReadCallback<'a> = &'a dyn Fn(usize, u8, bool, bool) -> Result<f64, String>;
pub type ThatReadCallback<'a> = &'a dyn Fn(&str, usize, usize, bool, usize) -> Result<f64, String>;

/// Evaluation context passed into equation evaluation for XDF scoped `<MATH>` and `<VAR>`.
#[derive(Default)]
pub struct EvalContext<'a> {
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_address: usize,
    pub base_offset: i64,
    pub eval_depth: usize,
    /// Uppercase variable name -> bound numeric value (`X` is passed explicitly via `x_val`).
    pub vars: Option<&'a HashMap<String, f64>>,
    /// Callback `(row, col, use_raw)` for `THIS(dr, dc)` / `CELL(r, c[, raw])`.
    pub cell_reader: Option<&'a dyn Fn(usize, usize, bool) -> Result<f64, String>>,
    /// Callback `(addr, size_bits, lsb_first, signed)` for `ADDRESS(addr; sizebits; lsbfirst; signed)`.
    pub rom_reader: Option<RomReadCallback<'a>>,
    /// Callback `(uid_or_name, row, col, precalc, next_depth)` for `THAT(id; row; col; precalc)`.
    pub that_reader: Option<ThatReadCallback<'a>>,
}

pub(crate) const MAX_THAT_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Str(String),
    Ident(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Semicolon,
    Question,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Bang,
    Tilde,
    Amp,
    Pipe,
    BitNand,
    BitNor,
    AndAnd,
    OrOr,
    Shl,
    Shr,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if tokens.len() >= MAX_TOKENS {
            return Err(format!("Equation exceeds maximum token limit ({MAX_TOKENS})"));
        }

        // Quoted string literal "..." or '...' (used e.g. for THAT("0x200"; ...))
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < len {
                let c = bytes[i] as char;
                if c == '\\' && i + 1 < len {
                    i += 1;
                    s.push(bytes[i] as char);
                    i += 1;
                    continue;
                }
                if c == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                s.push(c);
                i += 1;
            }
            if !closed {
                return Err("Unterminated string literal in equation".to_string());
            }
            tokens.push(Token::Str(s));
            continue;
        }

        // Hex literal 0x... or 0X...
        if ch == '0' && i + 1 < len && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
            let start = i + 2;
            let mut end = start;
            while end < len && (bytes[end] as char).is_ascii_hexdigit() {
                end += 1;
            }
            if end == start {
                return Err("Malformed hexadecimal literal".to_string());
            }
            let hex_str = &input[start..end];
            let val = u64::from_str_radix(hex_str, 16)
                .map_err(|_| format!("Hex literal overflow: 0x{hex_str}"))?;
            tokens.push(Token::Number(val as f64));
            i = end;
            continue;
        }

        // Decimal / floating-point / scientific literal
        if ch.is_ascii_digit()
            || (ch == '.' && i + 1 < len && (bytes[i + 1] as char).is_ascii_digit())
        {
            let start = i;
            let mut has_dot = false;
            while i < len {
                let c = bytes[i] as char;
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == '.' && !has_dot {
                    has_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            // Optional scientific exponent e.g. 1.5e-4, 2E+3, 1e6
            if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
                let exp_pos = i;
                let mut j = i + 1;
                if j < len && (bytes[j] == b'+' || bytes[j] == b'-') {
                    j += 1;
                }
                if j < len && (bytes[j] as char).is_ascii_digit() {
                    while j < len && (bytes[j] as char).is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                } else {
                    i = exp_pos;
                }
            }
            let num: f64 = input[start..i]
                .parse()
                .map_err(|_| format!("Invalid number '{}'", &input[start..i]))?;
            if !num.is_finite() {
                return Err("Numeric literal out of range".to_string());
            }
            tokens.push(Token::Number(num));
            continue;
        }

        // Identifier / function / variable
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < len {
                let c = bytes[i] as char;
                if c.is_ascii_alphanumeric() || c == '_' {
                    i += 1;
                } else {
                    break;
                }
            }
            tokens.push(Token::Ident(input[start..i].to_ascii_uppercase()));
            continue;
        }

        // Two-character operators
        if i + 1 < len {
            let two = &input[i..i + 2];
            let tok = match two {
                "<<" => Some(Token::Shl),
                ">>" => Some(Token::Shr),
                "<=" => Some(Token::Le),
                ">=" => Some(Token::Ge),
                "==" => Some(Token::EqEq),
                "!=" | "<>" => Some(Token::NotEq),
                "!|" => Some(Token::BitNor),
                "!&" => Some(Token::BitNand),
                "&&" => Some(Token::AndAnd),
                "||" => Some(Token::OrOr),
                _ => None,
            };
            if let Some(t) = tok {
                tokens.push(t);
                i += 2;
                continue;
            }
        }

        // Single-character operators
        let tok = match ch {
            '(' => Token::LParen,
            ')' => Token::RParen,
            '[' => Token::LBracket,
            ']' => Token::RBracket,
            ',' => Token::Comma,
            ';' => Token::Semicolon,
            '?' => Token::Question,
            ':' => Token::Colon,
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '!' => Token::Bang,
            '~' => Token::Tilde,
            '&' => Token::Amp,
            '|' => Token::Pipe,
            '<' => Token::Lt,
            '>' => Token::Gt,
            '=' => Token::EqEq,
            _ => return Err(format!("Unexpected character '{ch}' in equation")),
        };
        tokens.push(tok);
        i += 1;
    }

    Ok(tokens)
}

pub(super) enum CallArg {
    Num(f64),
    Str(String),
}

impl CallArg {
    fn as_num(&self) -> Result<f64, String> {
        match self {
            CallArg::Num(n) => Ok(*n),
            CallArg::Str(s) => Err(format!("Unexpected string argument '{s}'")),
        }
    }
}

pub(super) struct Parser<'a, 'b> {
    tokens: &'b [Token],
    pos: usize,
    x_val: f64,
    pub(super) ctx: &'a EvalContext<'a>,
    pub(super) eval_enabled: bool,
}

impl<'a, 'b> Parser<'a, 'b> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_expr(&mut self, depth: usize) -> Result<f64, String> {
        if depth > MAX_AST_DEPTH {
            return Err(format!("Equation exceeds maximum AST depth ({MAX_AST_DEPTH})"));
        }
        self.parse_ternary(depth + 1)
    }

    fn parse_ternary(&mut self, depth: usize) -> Result<f64, String> {
        let cond = self.parse_or(depth)?;
        if matches!(self.peek(), Some(Token::Question)) {
            self.next();
            let prev_enabled = self.eval_enabled;
            self.eval_enabled = prev_enabled && cond != 0.0;
            let when_true = self.parse_expr(depth + 1);
            let colon = self.next();
            let when_false = match (when_true, colon) {
                (Ok(wt), Some(Token::Colon)) => {
                    self.eval_enabled = prev_enabled && cond == 0.0;
                    let wf = self.parse_expr(depth + 1);
                    self.eval_enabled = prev_enabled;
                    (wt, wf?)
                }
                (Err(e), _) => {
                    self.eval_enabled = prev_enabled;
                    return Err(e);
                }
                (_, _) => {
                    self.eval_enabled = prev_enabled;
                    return Err("Expected ':' in ternary expression".to_string());
                }
            };
            Ok(if !prev_enabled {
                0.0
            } else if cond != 0.0 {
                when_false.0
            } else {
                when_false.1
            })
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_and(depth)?;
        while matches!(self.peek(), Some(Token::OrOr)) {
            self.next();
            let prev_enabled = self.eval_enabled;
            self.eval_enabled = prev_enabled && lhs == 0.0;
            let rhs_res = self.parse_and(depth);
            self.eval_enabled = prev_enabled;
            let rhs = rhs_res?;
            if prev_enabled {
                lhs = if lhs != 0.0 || rhs != 0.0 { 1.0 } else { 0.0 };
            }
        }
        Ok(lhs)
    }

    fn parse_and(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_bit_or(depth)?;
        while matches!(self.peek(), Some(Token::AndAnd)) {
            self.next();
            let prev_enabled = self.eval_enabled;
            self.eval_enabled = prev_enabled && lhs != 0.0;
            let rhs_res = self.parse_bit_or(depth);
            self.eval_enabled = prev_enabled;
            let rhs = rhs_res?;
            if prev_enabled {
                lhs = if lhs != 0.0 && rhs != 0.0 { 1.0 } else { 0.0 };
            }
        }
        Ok(lhs)
    }

    fn parse_bit_or(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_bit_and(depth)?;
        loop {
            match self.peek() {
                Some(Token::Pipe) => {
                    self.next();
                    let rhs = self.parse_bit_and(depth)?;
                    if self.eval_enabled {
                        lhs = (f64_to_i64_wrap(lhs)? | f64_to_i64_wrap(rhs)?) as f64;
                    }
                }
                Some(Token::BitNor) => {
                    self.next();
                    let rhs = self.parse_bit_and(depth)?;
                    if self.eval_enabled {
                        lhs = (!(f64_to_i64_wrap(lhs)? | f64_to_i64_wrap(rhs)?)) as f64;
                    }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_bit_and(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_eq(depth)?;
        loop {
            match self.peek() {
                Some(Token::Amp) => {
                    self.next();
                    let rhs = self.parse_eq(depth)?;
                    if self.eval_enabled {
                        lhs = (f64_to_i64_wrap(lhs)? & f64_to_i64_wrap(rhs)?) as f64;
                    }
                }
                Some(Token::BitNand) => {
                    self.next();
                    let rhs = self.parse_eq(depth)?;
                    if self.eval_enabled {
                        lhs = (!(f64_to_i64_wrap(lhs)? & f64_to_i64_wrap(rhs)?)) as f64;
                    }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_rel(depth)?;
        loop {
            match self.peek() {
                Some(Token::EqEq) => {
                    self.next();
                    let rhs = self.parse_rel(depth)?;
                    lhs = if (lhs - rhs).abs() <= 1e-12 { 1.0 } else { 0.0 };
                }
                Some(Token::NotEq) => {
                    self.next();
                    let rhs = self.parse_rel(depth)?;
                    lhs = if (lhs - rhs).abs() > 1e-12 { 1.0 } else { 0.0 };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_rel(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_shift(depth)?;
        loop {
            match self.peek() {
                Some(Token::Lt) => {
                    self.next();
                    let rhs = self.parse_shift(depth)?;
                    lhs = if lhs < rhs { 1.0 } else { 0.0 };
                }
                Some(Token::Le) => {
                    self.next();
                    let rhs = self.parse_shift(depth)?;
                    lhs = if lhs <= rhs { 1.0 } else { 0.0 };
                }
                Some(Token::Gt) => {
                    self.next();
                    let rhs = self.parse_shift(depth)?;
                    lhs = if lhs > rhs { 1.0 } else { 0.0 };
                }
                Some(Token::Ge) => {
                    self.next();
                    let rhs = self.parse_shift(depth)?;
                    lhs = if lhs >= rhs { 1.0 } else { 0.0 };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_shift(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_add(depth)?;
        loop {
            match self.peek() {
                Some(Token::Shl) => {
                    self.next();
                    let rhs = self.parse_add(depth)?;
                    if self.eval_enabled {
                        let s = validate_shift(rhs)?;
                        lhs = f64_to_i64_wrap(lhs)?.wrapping_shl(s) as f64;
                    }
                }
                Some(Token::Shr) => {
                    self.next();
                    let rhs = self.parse_add(depth)?;
                    if self.eval_enabled {
                        let s = validate_shift(rhs)?;
                        lhs = f64_to_i64_wrap(lhs)?.wrapping_shr(s) as f64;
                    }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_add(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_mul(depth)?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.next();
                    let rhs = self.parse_mul(depth)?;
                    if self.eval_enabled {
                        lhs = check_finite(lhs + rhs)?;
                    }
                }
                Some(Token::Minus) => {
                    self.next();
                    let rhs = self.parse_mul(depth)?;
                    if self.eval_enabled {
                        lhs = check_finite(lhs - rhs)?;
                    }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self, depth: usize) -> Result<f64, String> {
        let mut lhs = self.parse_unary(depth)?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.next();
                    let rhs = self.parse_unary(depth)?;
                    if self.eval_enabled {
                        lhs = check_finite(lhs * rhs)?;
                    }
                }
                Some(Token::Slash) => {
                    self.next();
                    let rhs = self.parse_unary(depth)?;
                    if self.eval_enabled {
                        if rhs == 0.0 {
                            return Err("Division by zero".to_string());
                        }
                        lhs = check_finite(lhs / rhs)?;
                    }
                }
                Some(Token::Percent) => {
                    self.next();
                    let rhs = self.parse_unary(depth)?;
                    if self.eval_enabled {
                        if rhs == 0.0 {
                            return Err("Modulo by zero".to_string());
                        }
                        lhs = check_finite(lhs % rhs)?;
                    }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<f64, String> {
        if depth > MAX_AST_DEPTH {
            return Err(format!("Equation exceeds maximum AST depth ({MAX_AST_DEPTH})"));
        }
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary(depth + 1)
            }
            Some(Token::Minus) => {
                self.next();
                let v = self.parse_unary(depth + 1)?;
                if self.eval_enabled {
                    check_finite(-v)
                } else {
                    Ok(0.0)
                }
            }
            Some(Token::Bang) => {
                self.next();
                let v = self.parse_unary(depth + 1)?;
                Ok(if self.eval_enabled && v == 0.0 { 1.0 } else { 0.0 })
            }
            Some(Token::Tilde) => {
                self.next();
                let v = self.parse_unary(depth + 1)?;
                if self.eval_enabled {
                    Ok((!f64_to_i64_wrap(v)?) as f64)
                } else {
                    Ok(0.0)
                }
            }
            _ => self.parse_power(depth),
        }
    }

    fn parse_power(&mut self, depth: usize) -> Result<f64, String> {
        let base = self.parse_primary(depth)?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_unary(depth + 1)?;
            if self.eval_enabled {
                check_finite(base.powf(exp))
            } else {
                Ok(0.0)
            }
        } else {
            Ok(base)
        }
    }

    fn parse_if_call(&mut self, depth: usize) -> Result<f64, String> {
        self.next(); // consume '('
        if matches!(self.peek(), Some(Token::RParen | Token::Str(_))) {
            return Err("IF() expects 3 numeric arguments".to_string());
        }
        let cond = self.parse_expr(depth + 1)?;
        match self.next() {
            Some(Token::Comma | Token::Semicolon) => {}
            _ => return Err("Expected ',', ';' in call to IF (expects 3 arguments)".to_string()),
        }
        let prev_enabled = self.eval_enabled;
        self.eval_enabled = prev_enabled && cond != 0.0;
        if matches!(self.peek(), Some(Token::Str(_))) {
            self.eval_enabled = prev_enabled;
            return Err("IF() expects numeric branch arguments".to_string());
        }
        let when_true = match self.parse_expr(depth + 1) {
            Ok(v) => v,
            Err(e) => {
                self.eval_enabled = prev_enabled;
                return Err(e);
            }
        };
        match self.next() {
            Some(Token::Comma | Token::Semicolon) => {}
            _ => {
                self.eval_enabled = prev_enabled;
                return Err("Expected ',', ';' in call to IF (expects 3 arguments)".to_string());
            }
        }
        self.eval_enabled = prev_enabled && cond == 0.0;
        if matches!(self.peek(), Some(Token::Str(_))) {
            self.eval_enabled = prev_enabled;
            return Err("IF() expects numeric branch arguments".to_string());
        }
        let when_false = match self.parse_expr(depth + 1) {
            Ok(v) => v,
            Err(e) => {
                self.eval_enabled = prev_enabled;
                return Err(e);
            }
        };
        self.eval_enabled = prev_enabled;
        match self.next() {
            Some(Token::RParen) => {}
            _ => return Err("Expected ')' in call to IF (expects 3 arguments)".to_string()),
        }
        Ok(if !prev_enabled {
            0.0
        } else if cond != 0.0 {
            when_true
        } else {
            when_false
        })
    }

    fn parse_primary(&mut self, depth: usize) -> Result<f64, String> {
        if depth > MAX_AST_DEPTH {
            return Err(format!("Equation exceeds maximum AST depth ({MAX_AST_DEPTH})"));
        }
        match self.next() {
            Some(Token::Number(n)) => {
                if self.eval_enabled {
                    check_finite(n)
                } else {
                    Ok(0.0)
                }
            }
            Some(Token::LParen) => {
                let v = self.parse_expr(depth + 1)?;
                match self.next() {
                    Some(Token::RParen) => Ok(v),
                    _ => Err("Expected closing ')'".to_string()),
                }
            }
            Some(Token::LBracket) => {
                let v = self.parse_expr(depth + 1)?;
                match self.next() {
                    Some(Token::RBracket) => Ok(v),
                    _ => Err("Expected closing ']'".to_string()),
                }
            }
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    if name == "IF" {
                        return self.parse_if_call(depth);
                    }
                    self.next();
                    let mut args: Vec<CallArg> = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            let arg = if let Some(Token::Str(s)) = self.peek().cloned() {
                                self.next();
                                CallArg::Str(s)
                            } else {
                                CallArg::Num(self.parse_expr(depth + 1)?)
                            };
                            args.push(arg);
                            match self.peek() {
                                Some(Token::Comma | Token::Semicolon) => {
                                    self.next();
                                }
                                Some(Token::RParen) => break,
                                _ => {
                                    return Err(format!(
                                        "Expected ',', ';' or ')' in call to {name}"
                                    ));
                                }
                            }
                        }
                    }
                    self.next(); // consume ')'
                    self.eval_function(&name, &args)
                } else if !self.eval_enabled {
                    Ok(0.0)
                } else if name == "X" {
                    check_finite(self.x_val)
                } else if let Some(vars) = self.ctx.vars {
                    if let Some(&val) = vars.get(&name) {
                        return check_finite(val);
                    }
                    match name.as_str() {
                        "PI" => Ok(std::f64::consts::PI),
                        "E" => Ok(std::f64::consts::E),
                        "TRUE" => Ok(1.0),
                        "FALSE" => Ok(0.0),
                        _ => Err(format!("Unknown variable '{name}'")),
                    }
                } else {
                    match name.as_str() {
                        "PI" => Ok(std::f64::consts::PI),
                        "E" => Ok(std::f64::consts::E),
                        "TRUE" => Ok(1.0),
                        "FALSE" => Ok(0.0),
                        _ => Err(format!("Unknown variable '{name}'")),
                    }
                }
            }
            Some(other) => Err(format!("Unexpected token {:?}", other)),
            None => Err("Unexpected end of equation".to_string()),
        }
    }

    pub(super) fn read_relative_cell(&self, r: isize, c: isize, use_raw: bool) -> Result<f64, String> {
        if r < 0 || c < 0 {
            return Err(format!("Cell reference ({r}, {c}) out of bounds"));
        }
        let (ru, cu) = (r as usize, c as usize);
        if self.ctx.rows > 0 && ru >= self.ctx.rows {
            return Err(format!("Cell row {ru} >= rows {}", self.ctx.rows));
        }
        if self.ctx.cols > 0 && cu >= self.ctx.cols {
            return Err(format!("Cell col {cu} >= cols {}", self.ctx.cols));
        }
        let Some(reader) = self.ctx.cell_reader else {
            return Err("Cell reader unavailable in this context".to_string());
        };
        check_finite(reader(ru, cu, use_raw)?)
    }
}

pub(super) fn f64_to_i64_wrap(v: f64) -> Result<i64, String> {
    if !v.is_finite() || v.abs() >= 1.701_411_834_604_692_3e38 {
        return Err("Bitwise operation requires finite operand within integer range".to_string());
    }
    Ok((v.trunc() as i128) as i64)
}

pub(super) fn validate_shift(rhs: f64) -> Result<u32, String> {
    if !rhs.is_finite() || (rhs - rhs.round()).abs() > 1e-9 {
        return Err(format!("Invalid bit shift count: {rhs}"));
    }
    let shift = rhs.round() as i64;
    if !(0..64).contains(&shift) {
        return Err(format!("Invalid bit shift count: {rhs}"));
    }
    Ok(shift as u32)
}

pub(super) fn check_finite(v: f64) -> Result<f64, String> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err("Equation produced non-finite value".to_string())
    }
}

/// Pre-tokenized calibration equation for fast repeated per-cell evaluation.
#[derive(Debug, Clone)]
pub struct CompiledEquation {
    tokens: Vec<Token>,
}

impl CompiledEquation {
    pub fn compile(equation: &str) -> Result<Self, String> {
        let trimmed = equation.trim();
        if trimmed.is_empty() {
            return Err("Empty calibration equation".to_string());
        }
        let tokens = tokenize(trimmed)?;
        if tokens.is_empty() {
            return Err("Empty calibration equation".to_string());
        }
        Ok(Self { tokens })
    }

    pub fn eval_with_context(&self, x_val: f64, ctx: &EvalContext<'_>) -> Result<f64, String> {
        eval_tokens_with_context(&self.tokens, x_val, ctx)
    }
}

fn eval_tokens_with_context(
    tokens: &[Token],
    x_val: f64,
    ctx: &EvalContext<'_>,
) -> Result<f64, String> {
    if tokens.is_empty() {
        return Err("Empty calibration equation".to_string());
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        x_val,
        ctx,
        eval_enabled: true,
    };
    let val = parser.parse_expr(0)?;
    if parser.pos < parser.tokens.len() {
        return Err(format!(
            "Unexpected trailing token {:?}",
            parser.tokens[parser.pos]
        ));
    }
    check_finite(val)
}

/// Evaluates `equation` with `X = x_val` and an empty default context.
pub fn eval_calibration_equation(equation: &str, x_val: f64) -> Result<f64, String> {
    eval_equation_with_context(equation, x_val, &EvalContext::default())
}

/// Evaluates `equation` with `X = x_val` and explicit variable / table cell context.
pub fn eval_equation_with_context(
    equation: &str,
    x_val: f64,
    ctx: &EvalContext<'_>,
) -> Result<f64, String> {
    let trimmed = equation.trim();
    if trimmed.is_empty() {
        return Err("Empty calibration equation".to_string());
    }
    let tokens = tokenize(trimmed)?;
    eval_tokens_with_context(&tokens, x_val, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_scientific_notation_and_float_division() {
        assert!((eval_calibration_equation("(1/128)*X", 256.0).unwrap() - 2.0).abs() < 1e-12);
        assert!((eval_calibration_equation("1.5e-2 * X + 1e1", 200.0).unwrap() - 13.0).abs() < 1e-12);
        assert!((eval_calibration_equation("1875000 / X", 312.5).unwrap() - 6000.0).abs() < 1e-12);
    }

    #[test]
    fn evaluates_brackets_functions_and_vars() {
        assert!((eval_calibration_equation("[X] * 3 + SQRT(16)", 10.0).unwrap() - 34.0).abs() < 1e-12);
        assert!((eval_calibration_equation("MROUND(14.3, 0.5)", 0.0).unwrap() - 14.5).abs() < 1e-12);
        let mut vars = HashMap::new();
        vars.insert("A".to_string(), 5.0);
        let ctx = EvalContext {
            row: 2,
            col: 3,
            rows: 10,
            cols: 8,
            cell_address: 0x1000,
            vars: Some(&vars),
            cell_reader: Some(&|r, c, _| Ok((r * 10 + c) as f64)),
            ..Default::default()
        };
        let v = eval_equation_with_context("X * A + ROW() + CELL(1, 2)", 4.0, &ctx).unwrap();
        assert!((v - 34.0).abs() < 1e-12);
    }

    #[test]
    fn evaluates_nor_nand_and_semicolon_separators() {
        // 0b1010 !& 0b1100 = !(0b1000) in i64 = -9; verify exact integer bit identity via `& 0x0F`
        let nand_low = eval_calibration_equation("(10 !& 12) & 15", 0.0).unwrap();
        assert_eq!(nand_low, 7.0); // ~(10 & 12) & 0xF = ~8 & 0xF = 7

        let nor_low = eval_calibration_equation("(10 !| 12) & 15", 0.0).unwrap();
        assert_eq!(nor_low, 1.0); // ~(10 | 12) & 0xF = ~14 & 0xF = 1

        // Semicolon multi-argument separator parity:
        assert!((eval_calibration_equation("MROUND(14.3; 0.5)", 0.0).unwrap() - 14.5).abs() < 1e-12);
        let ctx = EvalContext {
            row: 0,
            col: 0,
            rows: 4,
            cols: 4,
            cell_address: 0,
            vars: None,
            cell_reader: Some(&|r, c, _| Ok((r * 10 + c) as f64)),
            ..Default::default()
        };
        assert_eq!(eval_equation_with_context("CELL(2; 3)", 0.0, &ctx).unwrap(), 23.0);
    }

    #[test]
    fn short_circuits_dead_branches_and_wraps_u64_hex_bits() {
        let ctx = EvalContext {
            row: 0,
            col: 0,
            rows: 4,
            cols: 4,
            cell_address: 0,
            vars: None,
            cell_reader: Some(&|r, c, _| {
                if r >= 4 || c >= 4 {
                    Err("oob".to_string())
                } else {
                    Ok((r * 10 + c) as f64)
                }
            }),
            ..Default::default()
        };
        assert_eq!(eval_equation_with_context("IF(X == 0, 42, 100 / X)", 0.0, &ctx).unwrap(), 42.0);
        assert_eq!(eval_equation_with_context("X == 0 ? 7 : CELL(99, 99)", 0.0, &ctx).unwrap(), 7.0);
        assert_eq!(eval_equation_with_context("TRUE || (1 / 0 == 1)", 0.0, &ctx).unwrap(), 1.0);
        assert_eq!(eval_equation_with_context("FALSE && (1 / 0 == 1)", 0.0, &ctx).unwrap(), 0.0);
        assert_eq!(eval_calibration_equation("1 << 3.99999999999", 0.0).unwrap(), 16.0);
        // 0xFFFFFFFFFFFFF800 fits 53-bit f64 mantissa cleanly and wraps to -2048 i64 (rather than saturating to i64::MAX).
        assert_eq!(eval_calibration_equation("(0xFFFFFFFFFFFFF800) & 15", 0.0).unwrap(), 0.0);
        assert_eq!(eval_calibration_equation("(0xFFFFFFFFFFFFF800) | 3", 0.0).unwrap(), -2045.0);
    }
}

#[path = "ast_functions.rs"]
mod ast_functions;
