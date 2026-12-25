use std::collections::BTreeMap;

use super::schema::{AnimationDef, SkinTokens};

/// Read-only evaluation context passed into skin expressions, visibility rules, and SVG templates.
#[derive(Debug, Clone, Default)]
pub struct SkinContext {
    pub is_dark: bool,
    /// Animation elapsed time in seconds.
    pub time_sec: f64,
    pub hover: bool,
    pub selected: bool,
    pub pressed: bool,
    pub variables: BTreeMap<String, ExprValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprValue {
    Bool(bool),
    Num(f64),
    Str(String),
}

impl ExprValue {
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Num(n) => n.abs() > f64::EPSILON,
            Self::Str(s) => !s.is_empty() && s != "false" && s != "0",
        }
    }

    pub fn as_num(&self) -> f64 {
        match self {
            Self::Num(n) => *n,
            Self::Bool(b) => if *b { 1.0 } else { 0.0 },
            Self::Str(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Self::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e12 {
                    format!("{}", *n as i64)
                } else {
                    format!("{:.2}", n)
                }
            }
        }
    }
}

impl SkinContext {
    pub fn set_bool(&mut self, k: impl Into<String>, v: bool) {
        self.variables.insert(k.into(), ExprValue::Bool(v));
    }
    pub fn set_num(&mut self, k: impl Into<String>, v: f64) {
        self.variables.insert(k.into(), ExprValue::Num(v));
    }
    pub fn set_str(&mut self, k: impl Into<String>, v: impl Into<String>) {
        self.variables.insert(k.into(), ExprValue::Str(v.into()));
    }

    pub fn lookup(&self, key: &str, tokens: &SkinTokens) -> Option<ExprValue> {
        let k = key.trim().strip_prefix('$').unwrap_or(key.trim());
        match k {
            "dark" | "is_dark" => return Some(ExprValue::Bool(self.is_dark)),
            "t" | "time" => return Some(ExprValue::Num(self.time_sec)),
            "hover" => return Some(ExprValue::Bool(self.hover)),
            "selected" => return Some(ExprValue::Bool(self.selected)),
            "pressed" => return Some(ExprValue::Bool(self.pressed)),
            _ => {}
        }
        if let Some(rest) = k.strip_prefix("tokens.") {
            if let Some(s) = tokens.lookup_string(rest) {
                return Some(ExprValue::Str(s.to_string()));
            }
            if let Some(n) = tokens.lookup_number(rest) {
                return Some(ExprValue::Num(n));
            }
        }
        if let Some(v) = self.variables.get(k) {
            return Some(v.clone());
        }
        if let Some(s) = tokens.lookup_string(k) {
            return Some(ExprValue::Str(s.to_string()));
        }
        if let Some(n) = tokens.lookup_number(k) {
            return Some(ExprValue::Num(n));
        }
        None
    }
}

/// Evaluate a template string replacing `{{expr}}` blocks with formatted values.
/// Used for dynamic text AND dynamic variable-bound SVGs.
pub fn eval_template(template: &str, ctx: &SkinContext, tokens: &SkinTokens) -> String {
    if !template.contains("{{") {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let expr = after_open[..end].trim();
            let val = eval_expr(expr, ctx, tokens);
            out.push_str(&val.as_string());
            rest = &after_open[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Substitute `{{name}}` variables into an SVG string, checking `svg_vars` first then `ctx`/`tokens`.
pub fn render_svg_template(
    svg_src: &str,
    svg_vars: &BTreeMap<String, String>,
    ctx: &SkinContext,
    tokens: &SkinTokens,
) -> String {
    if !svg_src.contains("{{") {
        return svg_src.to_string();
    }
    let mut out = String::with_capacity(svg_src.len() + 64);
    let mut rest = svg_src;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = after_open[..end].trim();
            if let Some(raw_val) = svg_vars.get(key) {
                let resolved = eval_template(raw_val, ctx, tokens);
                // If raw_val itself is a token reference like "$colors.accent", resolve it.
                let final_val = super::schema::resolve_token_str(&resolved, tokens);
                out.push_str(&escape_xml_attr(&final_val));
            } else {
                let val = eval_expr(key, ctx, tokens);
                out.push_str(&escape_xml_attr(&val.as_string()));
            }
            rest = &after_open[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn escape_xml_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn eval_bool(expr: &str, ctx: &SkinContext, tokens: &SkinTokens) -> bool {
    eval_expr(expr, ctx, tokens).as_bool()
}

pub fn eval_f64(expr: &str, ctx: &SkinContext, tokens: &SkinTokens) -> f64 {
    eval_expr(expr, ctx, tokens).as_num()
}

/// Evaluate a declarative animation at elapsed time `time_ms`.
pub fn eval_animation(anim: &AnimationDef, time_ms: u64) -> f32 {
    if anim.duration_ms == 0 {
        return anim.to;
    }
    if time_ms < anim.delay_ms as u64 {
        return anim.from;
    }
    let elapsed = time_ms - anim.delay_ms as u64;
    let dur = anim.duration_ms as u64;
    let raw_t = if anim.repeat {
        let cycle = elapsed / dur;
        let frac = (elapsed % dur) as f32 / dur as f32;
        if anim.alternate && (cycle % 2 == 1) {
            1.0 - frac
        } else {
            frac
        }
    } else {
        (elapsed as f32 / dur as f32).min(1.0)
    };

    if anim.kind == "keyframes" && !anim.keyframes.is_empty() {
        return eval_keyframes(&anim.keyframes, raw_t);
    }

    let eased = match anim.kind.as_str() {
        "linear" => raw_t,
        "ease_in_out" => {
            if raw_t < 0.5 {
                2.0 * raw_t * raw_t
            } else {
                1.0 - (-2.0 * raw_t + 2.0).powi(2) / 2.0
            }
        }
        "bounce" => {
            let s = (raw_t * std::f32::consts::PI).sin().abs();
            s
        }
        _ => {
            // "sine" smooth oscillation 0 -> 1 -> 0 over one cycle
            0.5 - 0.5 * (raw_t * std::f32::consts::TAU).cos()
        }
    };
    anim.from + (anim.to - anim.from) * eased
}

fn eval_keyframes(kfs: &[[f32; 2]], t: f32) -> f32 {
    if kfs.len() == 1 {
        return kfs[0][1];
    }
    if t <= kfs[0][0] {
        return kfs[0][1];
    }
    for pair in kfs.windows(2) {
        let (t0, v0) = (pair[0][0], pair[0][1]);
        let (t1, v1) = (pair[1][0], pair[1][1]);
        if t <= t1 {
            let span = (t1 - t0).max(1e-6);
            let f = (t - t0) / span;
            return v0 + (v1 - v0) * f;
        }
    }
    kfs.last().map(|k| k[1]).unwrap_or(0.0)
}

// ---- Recursive-descent safe sandboxed expression parser ----

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Bool(bool),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
    Question,
    Colon,
    Comma,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Vec<Tok> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => { out.push(Tok::Plus); i += 1; }
            '-' => { out.push(Tok::Minus); i += 1; }
            '*' => { out.push(Tok::Star); i += 1; }
            '/' => { out.push(Tok::Slash); i += 1; }
            '%' => { out.push(Tok::Percent); i += 1; }
            '?' => { out.push(Tok::Question); i += 1; }
            ':' => { out.push(Tok::Colon); i += 1; }
            ',' => { out.push(Tok::Comma); i += 1; }
            '(' => { out.push(Tok::LParen); i += 1; }
            ')' => { out.push(Tok::RParen); i += 1; }
            '=' if chars.get(i + 1) == Some(&'=') => { out.push(Tok::EqEq); i += 2; }
            '!' if chars.get(i + 1) == Some(&'=') => { out.push(Tok::NotEq); i += 2; }
            '!' => { out.push(Tok::Bang); i += 1; }
            '<' if chars.get(i + 1) == Some(&'=') => { out.push(Tok::LtEq); i += 2; }
            '<' => { out.push(Tok::Lt); i += 1; }
            '>' if chars.get(i + 1) == Some(&'=') => { out.push(Tok::GtEq); i += 2; }
            '>' => { out.push(Tok::Gt); i += 1; }
            '&' if chars.get(i + 1) == Some(&'&') => { out.push(Tok::And); i += 2; }
            '|' if chars.get(i + 1) == Some(&'|') => { out.push(Tok::Or); i += 2; }
            '\'' | '"' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != quote {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() { i += 1; }
                out.push(Tok::Str(s));
            }
            c if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).map(|d| d.is_ascii_digit()).unwrap_or(false)) => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                out.push(Tok::Num(s.parse::<f64>().unwrap_or(0.0)));
            }
            c if c.is_ascii_alphabetic() || c == '_' || c == '$' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric()
                        || chars[i] == '_'
                        || chars[i] == '.'
                        || chars[i] == '$'
                        || chars[i] == '-')
                {
                    // Don't swallow binary '-' when preceded by something if it looks like subtraction
                    if chars[i] == '-' {
                        break;
                    }
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                match s.as_str() {
                    "true" => out.push(Tok::Bool(true)),
                    "false" => out.push(Tok::Bool(false)),
                    _ => out.push(Tok::Ident(s)),
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    out
}

pub fn eval_expr(input: &str, ctx: &SkinContext, tokens: &SkinTokens) -> ExprValue {
    let toks = tokenize(input);
    if toks.is_empty() {
        return ExprValue::Str(String::new());
    }
    let mut p = Parser {
        toks,
        pos: 0,
        ctx,
        tokens,
        steps: 0,
    };
    p.parse_ternary()
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    ctx: &'a SkinContext,
    tokens: &'a SkinTokens,
    steps: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        self.steps += 1;
        if self.steps > 256 {
            return None;
        }
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_ternary(&mut self) -> ExprValue {
        let cond = self.parse_or();
        if matches!(self.peek(), Some(Tok::Question)) {
            let _ = self.next();
            let when_true = self.parse_ternary();
            if matches!(self.peek(), Some(Tok::Colon)) {
                let _ = self.next();
                let when_false = self.parse_ternary();
                return if cond.as_bool() { when_true } else { when_false };
            }
            return when_true;
        }
        cond
    }

    fn parse_or(&mut self) -> ExprValue {
        let mut left = self.parse_and();
        while matches!(self.peek(), Some(Tok::Or)) {
            let _ = self.next();
            let right = self.parse_and();
            left = ExprValue::Bool(left.as_bool() || right.as_bool());
        }
        left
    }

    fn parse_and(&mut self) -> ExprValue {
        let mut left = self.parse_eq();
        while matches!(self.peek(), Some(Tok::And)) {
            let _ = self.next();
            let right = self.parse_eq();
            left = ExprValue::Bool(left.as_bool() && right.as_bool());
        }
        left
    }

    fn parse_eq(&mut self) -> ExprValue {
        let mut left = self.parse_cmp();
        loop {
            match self.peek() {
                Some(Tok::EqEq) => {
                    let _ = self.next();
                    let right = self.parse_cmp();
                    left = ExprValue::Bool(values_equal(&left, &right));
                }
                Some(Tok::NotEq) => {
                    let _ = self.next();
                    let right = self.parse_cmp();
                    left = ExprValue::Bool(!values_equal(&left, &right));
                }
                _ => break,
            }
        }
        left
    }

    fn parse_cmp(&mut self) -> ExprValue {
        let mut left = self.parse_add();
        loop {
            match self.peek() {
                Some(Tok::Lt) => { let _ = self.next(); let r = self.parse_add(); left = ExprValue::Bool(left.as_num() < r.as_num()); }
                Some(Tok::LtEq) => { let _ = self.next(); let r = self.parse_add(); left = ExprValue::Bool(left.as_num() <= r.as_num()); }
                Some(Tok::Gt) => { let _ = self.next(); let r = self.parse_add(); left = ExprValue::Bool(left.as_num() > r.as_num()); }
                Some(Tok::GtEq) => { let _ = self.next(); let r = self.parse_add(); left = ExprValue::Bool(left.as_num() >= r.as_num()); }
                _ => break,
            }
        }
        left
    }

    fn parse_add(&mut self) -> ExprValue {
        let mut left = self.parse_mul();
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    let _ = self.next();
                    let r = self.parse_mul();
                    if matches!((&left, &r), (ExprValue::Str(_), _) | (_, ExprValue::Str(_))) {
                        left = ExprValue::Str(format!("{}{}", left.as_string(), r.as_string()));
                    } else {
                        left = ExprValue::Num(left.as_num() + r.as_num());
                    }
                }
                Some(Tok::Minus) => { let _ = self.next(); let r = self.parse_mul(); left = ExprValue::Num(left.as_num() - r.as_num()); }
                _ => break,
            }
        }
        left
    }

    fn parse_mul(&mut self) -> ExprValue {
        let mut left = self.parse_unary();
        loop {
            match self.peek() {
                Some(Tok::Star) => { let _ = self.next(); let r = self.parse_unary(); left = ExprValue::Num(left.as_num() * r.as_num()); }
                Some(Tok::Slash) => {
                    let _ = self.next();
                    let r = self.parse_unary();
                    let d = r.as_num();
                    left = ExprValue::Num(if d.abs() < 1e-12 { 0.0 } else { left.as_num() / d });
                }
                Some(Tok::Percent) => {
                    let _ = self.next();
                    let r = self.parse_unary();
                    let d = r.as_num();
                    left = ExprValue::Num(if d.abs() < 1e-12 { 0.0 } else { left.as_num() % d });
                }
                _ => break,
            }
        }
        left
    }

    fn parse_unary(&mut self) -> ExprValue {
        match self.peek() {
            Some(Tok::Bang) => {
                let _ = self.next();
                ExprValue::Bool(!self.parse_unary().as_bool())
            }
            Some(Tok::Minus) => {
                let _ = self.next();
                ExprValue::Num(-self.parse_unary().as_num())
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> ExprValue {
        match self.next() {
            Some(Tok::Num(n)) => ExprValue::Num(n),
            Some(Tok::Str(s)) => ExprValue::Str(s),
            Some(Tok::Bool(b)) => ExprValue::Bool(b),
            Some(Tok::LParen) => {
                let v = self.parse_ternary();
                if matches!(self.peek(), Some(Tok::RParen)) {
                    let _ = self.next();
                }
                v
            }
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    let _ = self.next();
                    let mut args = Vec::new();
                    while !matches!(self.peek(), Some(Tok::RParen) | None) {
                        args.push(self.parse_ternary());
                        if matches!(self.peek(), Some(Tok::Comma)) {
                            let _ = self.next();
                        } else {
                            break;
                        }
                    }
                    if matches!(self.peek(), Some(Tok::RParen)) {
                        let _ = self.next();
                    }
                    eval_fn(&name, &args)
                } else {
                    self.ctx
                        .lookup(&name, self.tokens)
                        .unwrap_or(ExprValue::Str(String::new()))
                }
            }
            _ => ExprValue::Str(String::new()),
        }
    }
}

fn values_equal(a: &ExprValue, b: &ExprValue) -> bool {
    match (a, b) {
        (ExprValue::Num(x), ExprValue::Num(y)) => (x - y).abs() < 1e-9,
        (ExprValue::Bool(x), ExprValue::Bool(y)) => x == y,
        _ => a.as_string() == b.as_string(),
    }
}

fn eval_fn(name: &str, args: &[ExprValue]) -> ExprValue {
    let a = |idx: usize| args.get(idx).map(|v| v.as_num()).unwrap_or(0.0);
    match name {
        "sin" => ExprValue::Num(a(0).sin()),
        "cos" => ExprValue::Num(a(0).cos()),
        "abs" => ExprValue::Num(a(0).abs()),
        "floor" => ExprValue::Num(a(0).floor()),
        "ceil" => ExprValue::Num(a(0).ceil()),
        "min" => ExprValue::Num(a(0).min(a(1))),
        "max" => ExprValue::Num(a(0).max(a(1))),
        "clamp" => ExprValue::Num(a(0).clamp(a(1), a(2))),
        "lerp" => {
            let t = a(2).clamp(0.0, 1.0);
            ExprValue::Num(a(0) + (a(1) - a(0)) * t)
        }
        "pingpong" => {
            let period = a(1).max(1e-6);
            let m = a(0).rem_euclid(period * 2.0);
            ExprValue::Num(if m <= period { m } else { period * 2.0 - m })
        }
        _ => ExprValue::Num(0.0),
    }
}
