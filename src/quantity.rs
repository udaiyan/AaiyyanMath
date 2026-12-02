use std::collections::HashMap;
use std::fmt;
use std::ops::{Add, Div, Mul, Sub};
use std::str::FromStr;

use exmex::{BinOp, Express, FlatEx, MakeOperators, Operator};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dim(pub [i8; 7]);

impl Dim {
    pub const ZERO: Dim = Dim([0; 7]);
    pub const MASS: Dim = Dim([1, 0, 0, 0, 0, 0, 0]);
    pub const LENGTH: Dim = Dim([0, 1, 0, 0, 0, 0, 0]);
    pub const TIME: Dim = Dim([0, 0, 1, 0, 0, 0, 0]);
    pub const CURRENT: Dim = Dim([0, 0, 0, 1, 0, 0, 0]);
    pub const TEMP: Dim = Dim([0, 0, 0, 0, 1, 0, 0]);
    pub const AMOUNT: Dim = Dim([0, 0, 0, 0, 0, 1, 0]);
    pub const LUMINOUS: Dim = Dim([0, 0, 0, 0, 0, 0, 1]);

    // Derived SI dimensions (Step 8). Order: [kg, m, s, A, K, mol, cd].
    pub const FORCE: Dim = Dim([1, 1, -2, 0, 0, 0, 0]); // N
    pub const ENERGY: Dim = Dim([1, 2, -2, 0, 0, 0, 0]); // J
    pub const POWER: Dim = Dim([1, 2, -3, 0, 0, 0, 0]); // W
    pub const PRESSURE: Dim = Dim([1, -1, -2, 0, 0, 0, 0]); // Pa
    pub const FREQUENCY: Dim = Dim([0, 0, -1, 0, 0, 0, 0]); // Hz
    pub const CHARGE: Dim = Dim([0, 0, 1, 1, 0, 0, 0]); // C
    pub const VOLTAGE: Dim = Dim([1, 2, -3, -1, 0, 0, 0]); // V
    pub const RESISTANCE: Dim = Dim([1, 2, -3, -2, 0, 0, 0]); // ohm
    pub const CAPACITANCE: Dim = Dim([-1, -2, 4, 2, 0, 0, 0]); // F
    pub const INDUCTANCE: Dim = Dim([1, 2, -2, -2, 0, 0, 0]); // H
    pub const FLUX: Dim = Dim([1, 2, -2, -1, 0, 0, 0]); // Wb
    pub const FLUX_DENSITY: Dim = Dim([1, 0, -2, -1, 0, 0, 0]); // T
    pub const CONDUCTANCE: Dim = Dim([-1, -2, 3, 2, 0, 0, 0]); // S

    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|&x| x == 0)
    }
}

impl Add for Dim {
    type Output = Option<Dim>;
    fn add(self, rhs: Self) -> Self::Output {
        if self == rhs {
            Some(self)
        } else {
            None
        }
    }
}

impl Sub for Dim {
    type Output = Option<Dim>;
    fn sub(self, rhs: Self) -> Self::Output {
        if self == rhs {
            Some(self)
        } else {
            None
        }
    }
}

impl Mul for Dim {
    type Output = Dim;
    // Exponent vectors ADD when quantities multiply (m·s → m^1·s^1) — intentional.
    #[allow(clippy::suspicious_arithmetic_impl)]
    fn mul(self, rhs: Self) -> Self::Output {
        let mut out = [0; 7];
        for i in 0..7 {
            out[i] = self.0[i] + rhs.0[i];
        }
        Dim(out)
    }
}

impl Div for Dim {
    type Output = Dim;
    // Exponent vectors SUBTRACT when quantities divide (m/s → m^1·s^-1) — intentional.
    #[allow(clippy::suspicious_arithmetic_impl)]
    fn div(self, rhs: Self) -> Self::Output {
        let mut out = [0; 7];
        for i in 0..7 {
            out[i] = self.0[i] - rhs.0[i];
        }
        Dim(out)
    }
}

/// Derived SI dimensions rendered by `Dim::Display` with their unit symbol.
/// One shared table so the binding list and the display can never drift apart.
/// `Hz` (s^-1) is deliberately absent — see the `Display` impl for why.
const DERIVED_DIM_NAMES: &[(Dim, &str)] = &[
    (Dim::FORCE, "N"),
    (Dim::ENERGY, "J"),
    (Dim::POWER, "W"),
    (Dim::PRESSURE, "Pa"),
    (Dim::CHARGE, "C"),
    (Dim::VOLTAGE, "V"),
    (Dim::RESISTANCE, "ohm"),
    (Dim::CAPACITANCE, "F"),
    (Dim::INDUCTANCE, "H"),
    (Dim::FLUX, "Wb"),
    (Dim::FLUX_DENSITY, "T"),
    (Dim::CONDUCTANCE, "S"),
];

impl fmt::Display for Dim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // An exact match to a named derived unit renders with its symbol (N, J, W…).
        // Hz is intentionally excluded: s^-1 is ambiguous (frequency, decay rate,
        // angular velocity), so inverse time keeps its base-unit rendering.
        if let Some((_, name)) = DERIVED_DIM_NAMES.iter().find(|(d, _)| d == self) {
            return write!(f, " {}", name);
        }
        let names = ["kg", "m", "s", "A", "K", "mol", "cd"];
        let mut parts = Vec::new();
        for i in 0..7 {
            if self.0[i] != 0 {
                let suffix = if self.0[i] == 1 {
                    "".to_string()
                } else {
                    format!("^{}", self.0[i])
                };
                parts.push(format!("{}{}", names[i], suffix));
            }
        }
        if parts.is_empty() {
            write!(f, "")
        } else {
            write!(f, " {}", parts.join("·"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quantity {
    pub value: f64,
    pub dim: Dim,
    pub error: Option<String>,
}

impl Quantity {
    pub fn new(value: f64, dim: Dim) -> Self {
        Self {
            value,
            dim,
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            value: f64::NAN,
            dim: Dim::ZERO,
            error: Some(msg.into()),
        }
    }
}

impl Default for Quantity {
    fn default() -> Self {
        Self {
            value: 0.0,
            dim: Dim::ZERO,
            error: None,
        }
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(e) = &self.error {
            write!(f, "Error: {}", e)
        } else {
            write!(f, "{}{}", self.value, self.dim)
        }
    }
}

impl Add for Quantity {
    type Output = Quantity;
    fn add(self, rhs: Self) -> Self::Output {
        if let Some(e) = self.error {
            return Quantity::err(e);
        }
        if let Some(e) = rhs.error {
            return Quantity::err(e);
        }
        match self.dim + rhs.dim {
            Some(d) => Quantity::new(self.value + rhs.value, d),
            None => Quantity::err(format!(
                "Dimension mismatch: cannot add '{}' and '{}'",
                self.dim, rhs.dim
            )),
        }
    }
}

impl Sub for Quantity {
    type Output = Quantity;
    fn sub(self, rhs: Self) -> Self::Output {
        if let Some(e) = self.error {
            return Quantity::err(e);
        }
        if let Some(e) = rhs.error {
            return Quantity::err(e);
        }
        match self.dim - rhs.dim {
            Some(d) => Quantity::new(self.value - rhs.value, d),
            None => Quantity::err(format!(
                "Dimension mismatch: cannot subtract '{}' and '{}'",
                self.dim, rhs.dim
            )),
        }
    }
}

impl Mul for Quantity {
    type Output = Quantity;
    fn mul(self, rhs: Self) -> Self::Output {
        if let Some(e) = self.error {
            return Quantity::err(e);
        }
        if let Some(e) = rhs.error {
            return Quantity::err(e);
        }
        Quantity::new(self.value * rhs.value, self.dim * rhs.dim)
    }
}

impl Div for Quantity {
    type Output = Quantity;
    fn div(self, rhs: Self) -> Self::Output {
        if let Some(e) = self.error {
            return Quantity::err(e);
        }
        if let Some(e) = rhs.error {
            return Quantity::err(e);
        }
        Quantity::new(self.value / rhs.value, self.dim / rhs.dim)
    }
}

impl FromStr for Quantity {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let val: f64 = s.parse().map_err(|_| format!("invalid number: {}", s))?;
        Ok(Quantity::new(val, Dim::ZERO))
    }
}

/// Functions whose name followed by `(` is application, not juxtaposition.
/// `deriv`/`integ`/`root` are expanded later by `expand_calculus`. `min`/`max`
/// are binary operators in both engines, so 3+ arguments are folded into nested
/// binary calls by `Rewriter::variadic_args`. `atan2`/`mod` are binary and
/// `factorial` unary exmex operators.
const FUNCTIONS: &[&str] = &[
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "sinh",
    "cosh",
    "tanh",
    "ln",
    "log",
    "exp",
    "sqrt",
    "abs",
    "min",
    "max",
    "floor",
    "ceil",
    "round",
    "mod",
    "factorial",
    "deriv",
    "integ",
    "root",
];

#[derive(Clone)]
enum Tok {
    Num(String),
    Ident(String),
    Op(char),
    LParen,
    RParen,
    Comma,
    Other(char),
}

fn tokenize(input: &str) -> Vec<Tok> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            i = scan_exponent(&chars, i);
            toks.push(Tok::Num(chars[start..i].iter().collect()));
            continue;
        }
        // Leading-dot literals (".5", ".5e3") are recognized only in prefix
        // position — start of input or after an operator, '(' or ','. After an
        // operand the '.' stays Other, so "x.5" and "2.5.3" keep their existing
        // malformed-input behavior instead of silently becoming a number.
        if c == '.'
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_digit()
            && matches!(
                toks.last(),
                None | Some(Tok::Op(_)) | Some(Tok::LParen) | Some(Tok::Comma)
            )
        {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            i = scan_exponent(&chars, i);
            toks.push(Tok::Num(chars[start..i].iter().collect()));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        match c {
            '+' | '-' | '*' | '/' | '^' => toks.push(Tok::Op(c)),
            '(' => toks.push(Tok::LParen),
            ')' => toks.push(Tok::RParen),
            ',' => toks.push(Tok::Comma),
            _ => toks.push(Tok::Other(c)),
        }
        i += 1;
    }
    toks
}

/// Consume an adjacent scientific-notation suffix (`e`/`E`, optional `+`/`-`,
/// then at least one digit) starting at `i`. Returns the new scan position,
/// unchanged when no valid suffix is present — so `1e` stays `1*e`, `2 e`
/// stays `2*e` (whitespace breaks adjacency) and `2e-x` stays `2*e-x`.
fn scan_exponent(chars: &[char], i: usize) -> usize {
    if i >= chars.len() || (chars[i] != 'e' && chars[i] != 'E') {
        return i;
    }
    let mut j = i + 1;
    if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
        j += 1;
    }
    let digits_start = j;
    while j < chars.len() && chars[j].is_ascii_digit() {
        j += 1;
    }
    if j == digits_start {
        i
    } else {
        j
    }
}

/// Expand a scientific-notation literal to a plain decimal by shifting the
/// decimal point over the digit string — pure text, no f64 parsing here, so
/// exmex keeps its default digits-and-dots number pattern and each engine's
/// own correctly-rounded parser yields bit-identical values (Python shares
/// this rewrite). Plain literals pass through byte-identical, and the output
/// never contains an exponent marker, which keeps preprocess idempotent.
///
/// Magnitudes beyond f64 range are clamped to a canonical decimal that parses
/// to inf / 0 in BOTH engines (matching Python `float()` semantics), so the
/// output stays length-bounded even for `1e999999999999999999999`.
fn expand_sci_num(s: &str) -> String {
    let e_pos = match s.find(['e', 'E']) {
        Some(p) => p,
        None => return s.to_string(),
    };
    let mantissa = &s[..e_pos];
    let exp_str = &s[e_pos + 1..];
    // Saturating: the exponent may have arbitrarily many digits.
    let exp: i64 = exp_str.parse().unwrap_or(if exp_str.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    });
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((a, b)) => (a, b),
        None => (mantissa, ""),
    };
    let all_digits = format!("{int_part}{frac_part}");
    let digits = all_digits.trim_start_matches('0');
    if digits.is_empty() {
        return "0".to_string();
    }
    let stripped = (all_digits.len() - digits.len()) as i64;
    // value = 0.<digits> * 10^point, with digits[0] != '0'.
    let point = (int_part.len() as i64)
        .saturating_add(exp)
        .saturating_sub(stripped);
    if point > 400 {
        // >= 1e400 overflows to inf for every f64 parser.
        return format!("1{}", "0".repeat(400));
    }
    if point <= -400 {
        // < 1e-400 underflows to 0 for every f64 parser.
        return "0".to_string();
    }
    let out = if point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else if point as usize >= digits.len() {
        format!("{digits}{}", "0".repeat(point as usize - digits.len()))
    } else {
        format!(
            "{}.{}",
            &digits[..point as usize],
            &digits[point as usize..]
        )
    };
    if out.contains('.') {
        out.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        out
    }
}

struct Rewriter {
    toks: Vec<Tok>,
    pos: usize,
}

impl Rewriter {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    /// A juxtaposed product continues with a number, identifier or `(` —
    /// never across an explicit operator (so `2 -3` stays subtraction).
    fn chain_continues(&self) -> bool {
        matches!(
            self.peek(),
            Some(Tok::Num(_)) | Some(Tok::Ident(_)) | Some(Tok::LParen)
        )
    }

    /// A unit is an atom (number, identifier, function call, parenthesized
    /// sequence) with an optional `^` suffix — powers bind tighter than
    /// juxtaposition, so `2 x^2` is `2*(x^2)`, never `(2*x)^2`.
    fn unit(&mut self) -> String {
        let mut out = String::new();
        if let Some(Tok::Op(c)) = self.peek() {
            if *c == '+' || *c == '-' {
                let sign = *c;
                self.pos += 1;
                out.push(sign);
                out.push_str(&self.unit());
                return out;
            }
        }
        match self.peek().cloned() {
            Some(Tok::Num(s)) => {
                self.pos += 1;
                out.push_str(&expand_sci_num(&s));
            }
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                out.push_str(&name);
                if FUNCTIONS.contains(&name.as_str()) && matches!(self.peek(), Some(Tok::LParen)) {
                    self.pos += 1;
                    out.push('(');
                    if name == "min" || name == "max" {
                        out.push_str(&self.variadic_args(&name));
                    } else {
                        out.push_str(&self.seq());
                    }
                    if matches!(self.peek(), Some(Tok::RParen)) {
                        self.pos += 1;
                        out.push(')');
                    }
                }
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                out.push('(');
                out.push_str(&self.seq());
                if matches!(self.peek(), Some(Tok::RParen)) {
                    self.pos += 1;
                    out.push(')');
                }
            }
            _ => return out,
        }
        if matches!(self.peek(), Some(Tok::Op('^'))) {
            self.pos += 1;
            out.push('^');
            out.push_str(&self.unit());
        }
        out
    }

    /// A maximal juxtaposition chain. It is parenthesized only when it is the
    /// right operand of `/` (Mathcad: `5 m / 2 s` = `5*m/(2*s)`); anywhere
    /// else plain `*` insertion is value-equivalent and keeps output minimal.
    fn chain(&mut self, wrap: bool) -> String {
        let first = self.unit();
        if !self.chain_continues() {
            return first;
        }
        let mut parts = vec![first];
        while self.chain_continues() {
            parts.push(self.unit());
        }
        let joined = parts.join("*");
        if wrap {
            format!("({joined})")
        } else {
            joined
        }
    }

    /// One comma-free argument: chains joined by explicit operators, stopping
    /// at a top-level ',' (or ')' / end of input). Same operator handling as
    /// `seq`, so `min(5 m / 2 s, …)` still groups the juxtaposed denominator.
    fn arg(&mut self) -> String {
        let mut out = self.chain(false);
        loop {
            match self.peek() {
                Some(Tok::Op(c)) if *c != '^' => {
                    let is_div = *c == '/';
                    out.push(*c);
                    self.pos += 1;
                    out.push_str(&self.chain(is_div));
                }
                Some(Tok::Other(c)) => {
                    out.push(*c);
                    self.pos += 1;
                    out.push_str(&self.chain(false));
                }
                _ => break,
            }
        }
        out
    }

    /// min/max are BINARY operators in both engines (exmex prio 3;
    /// np.minimum/np.maximum). Fold 3+ arguments into left-nested binary calls
    /// so `min(a,b,c)` becomes `min(min(a,b),c)` in BOTH engines. Returns the
    /// INSIDE of the call — `unit` has already emitted `name(`. 1-2 arguments
    /// pass through unchanged, which keeps preprocess idempotent.
    fn variadic_args(&mut self, name: &str) -> String {
        let mut args = vec![self.arg()];
        while matches!(self.peek(), Some(Tok::Comma)) {
            self.pos += 1;
            args.push(self.arg());
        }
        if args.len() <= 2 {
            return args.join(",");
        }
        let last = args.pop().unwrap();
        let mut folded = args.remove(0);
        for arg in args {
            folded = format!("{name}({folded},{arg})");
        }
        format!("{folded},{last}")
    }

    /// Chains separated by explicit operators / commas, within one paren scope.
    fn seq(&mut self) -> String {
        let mut out = self.arg();
        while matches!(self.peek(), Some(Tok::Comma)) {
            out.push(',');
            self.pos += 1;
            out.push_str(&self.arg());
        }
        out
    }
}

/// Normalize an expression for exmex: strip whitespace and make implicit
/// multiplication explicit with **Mathcad precedence** — juxtaposition binds
/// tighter than `*` and `/` (but looser than `^`).
///
/// `5 m / 2 s` becomes `5*m/(2*s)` (= 2.5 m/s), not `5*m/2*s` (= 2.5 m·s).
/// `ms` stays one identifier (milliseconds); `m s` is m·s. Malformed input is
/// passed through for exmex to reject. Idempotent: the output contains no
/// juxtaposition, so re-processing it changes nothing.
///
/// Scientific-notation literals (`1e-5`, `2E3`) are expanded to plain decimals
/// here (shared with the Python codegen); a bare `e` remains Euler's constant.
pub fn preprocess(input: &str) -> String {
    let mut rw = Rewriter {
        toks: tokenize(input),
        pos: 0,
    };
    let mut out = rw.seq();
    // Pass through anything the rewriter could not place (malformed input —
    // exmex produces the parse error, not us).
    for tok in &rw.toks[rw.pos..] {
        match tok {
            Tok::Num(s) => out.push_str(&expand_sci_num(s)),
            Tok::Ident(s) => out.push_str(s),
            Tok::Op(c) | Tok::Other(c) => out.push(*c),
            Tok::LParen => out.push('('),
            Tok::RParen => out.push(')'),
            Tok::Comma => out.push(','),
        }
    }
    out
}

pub fn default_bindings() -> Vec<(&'static str, Quantity)> {
    vec![
        ("m", Quantity::new(1.0, Dim::LENGTH)),
        ("s", Quantity::new(1.0, Dim::TIME)),
        ("kg", Quantity::new(1.0, Dim::MASS)),
        ("A", Quantity::new(1.0, Dim::CURRENT)),
        ("K", Quantity::new(1.0, Dim::TEMP)),
        ("mol", Quantity::new(1.0, Dim::AMOUNT)),
        ("cd", Quantity::new(1.0, Dim::LUMINOUS)),
        ("km", Quantity::new(1000.0, Dim::LENGTH)),
        ("cm", Quantity::new(0.01, Dim::LENGTH)),
        ("mm", Quantity::new(0.001, Dim::LENGTH)),
        ("g", Quantity::new(0.001, Dim::MASS)),
        ("ms", Quantity::new(0.001, Dim::TIME)),
        ("us", Quantity::new(1e-6, Dim::TIME)),
        ("ns", Quantity::new(1e-9, Dim::TIME)),
        // Derived SI units (Step 8). Values are exact by definition.
        ("N", Quantity::new(1.0, Dim::FORCE)),
        ("J", Quantity::new(1.0, Dim::ENERGY)),
        ("W", Quantity::new(1.0, Dim::POWER)),
        ("Pa", Quantity::new(1.0, Dim::PRESSURE)),
        ("Hz", Quantity::new(1.0, Dim::FREQUENCY)),
        ("C", Quantity::new(1.0, Dim::CHARGE)),
        ("V", Quantity::new(1.0, Dim::VOLTAGE)),
        ("ohm", Quantity::new(1.0, Dim::RESISTANCE)),
        ("F", Quantity::new(1.0, Dim::CAPACITANCE)),
        ("H", Quantity::new(1.0, Dim::INDUCTANCE)),
        ("Wb", Quantity::new(1.0, Dim::FLUX)),
        ("T", Quantity::new(1.0, Dim::FLUX_DENSITY)),
        ("S", Quantity::new(1.0, Dim::CONDUCTANCE)),
        // Curated prefixed forms (flat bindings, same style as km/ms/us; u = micro).
        ("kN", Quantity::new(1e3, Dim::FORCE)),
        ("MN", Quantity::new(1e6, Dim::FORCE)),
        ("kJ", Quantity::new(1e3, Dim::ENERGY)),
        ("MJ", Quantity::new(1e6, Dim::ENERGY)),
        ("mW", Quantity::new(1e-3, Dim::POWER)),
        ("kW", Quantity::new(1e3, Dim::POWER)),
        ("MW", Quantity::new(1e6, Dim::POWER)),
        ("hPa", Quantity::new(1e2, Dim::PRESSURE)),
        ("kPa", Quantity::new(1e3, Dim::PRESSURE)),
        ("MPa", Quantity::new(1e6, Dim::PRESSURE)),
        ("kHz", Quantity::new(1e3, Dim::FREQUENCY)),
        ("MHz", Quantity::new(1e6, Dim::FREQUENCY)),
        ("GHz", Quantity::new(1e9, Dim::FREQUENCY)),
        ("uV", Quantity::new(1e-6, Dim::VOLTAGE)),
        ("mV", Quantity::new(1e-3, Dim::VOLTAGE)),
        ("kV", Quantity::new(1e3, Dim::VOLTAGE)),
        ("uA", Quantity::new(1e-6, Dim::CURRENT)),
        ("mA", Quantity::new(1e-3, Dim::CURRENT)),
        ("kohm", Quantity::new(1e3, Dim::RESISTANCE)),
        ("Mohm", Quantity::new(1e6, Dim::RESISTANCE)),
        ("mF", Quantity::new(1e-3, Dim::CAPACITANCE)),
        ("uF", Quantity::new(1e-6, Dim::CAPACITANCE)),
        ("nF", Quantity::new(1e-9, Dim::CAPACITANCE)),
        ("pF", Quantity::new(1e-12, Dim::CAPACITANCE)),
        ("mH", Quantity::new(1e-3, Dim::INDUCTANCE)),
        ("uH", Quantity::new(1e-6, Dim::INDUCTANCE)),
        ("nH", Quantity::new(1e-9, Dim::INDUCTANCE)),
        ("pH", Quantity::new(1e-12, Dim::INDUCTANCE)),
        ("pi", Quantity::new(std::f64::consts::PI, Dim::ZERO)),
        ("e", Quantity::new(std::f64::consts::E, Dim::ZERO)),
    ]
}

pub fn find_func_call(s: &str, name: &str) -> Option<(usize, usize)> {
    let start = s.find(&format!("{}(", name))?;
    let mut depth = 0;
    for (i, c) in s[start..].char_indices() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                return Some((start, start + i));
            }
        }
    }
    None
}

pub fn split_top_level(s: &str, delim: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut last = 0;
    for (i, c) in s.char_indices() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        } else if c == delim && depth == 0 {
            parts.push(&s[last..i]);
            last = i + 1;
        }
    }
    parts.push(&s[last..]);
    parts
}

pub fn evaluate_single_expr(expr: &str, bindings: &HashMap<String, Quantity>) -> Option<Quantity> {
    let expanded = expand_calculus(expr, bindings).ok()?;
    let parsed: FlatEx<Quantity, QuantityOpsFactory> = FlatEx::parse(&expanded).ok()?;
    let var_names = parsed.var_names();
    let mut vars = Vec::new();
    for name in var_names {
        let q = bindings.get(name)?;
        vars.push(q.clone());
    }
    parsed.eval(&vars).ok()
}

pub fn numerical_derivative(
    expr: &str,
    var: &str,
    at: f64,
    bindings: &HashMap<String, Quantity>,
) -> Quantity {
    let h = 1e-5;
    let eval_at = |x: f64| -> f64 {
        let mut local_bindings = bindings.clone();
        local_bindings.insert(var.to_string(), Quantity::new(x, Dim::ZERO));
        evaluate_single_expr(expr, &local_bindings)
            .map(|q| q.value)
            .unwrap_or(f64::NAN)
    };

    let f_at = eval_at(at);
    let f_plus = eval_at(at + h);
    let f_minus = eval_at(at - h);
    // A pole AT the evaluation point (e.g. 1/x at 0) can still yield a finite
    // central difference by straddling the singularity (±1e-5 -> ~1e10). Require
    // f itself to be finite at the point and at both stencil points so the guard
    // in expand_calculus rejects it with a clear error instead of substituting a
    // misleading number. (Removable singularities like sin(x)/x at 0 evaluate to
    // 0/0 = NaN here and are therefore rejected too — a documented limitation.)
    if !f_at.is_finite() || !f_plus.is_finite() || !f_minus.is_finite() {
        return Quantity::new(f64::NAN, Dim::ZERO);
    }
    let deriv_value = (f_plus - f_minus) / (2.0 * h);

    let mut local_bindings = bindings.clone();
    local_bindings.insert(var.to_string(), Quantity::new(1.0, Dim::ZERO));
    let inner_dim = evaluate_single_expr(expr, &local_bindings)
        .map(|q| q.dim)
        .unwrap_or(Dim::ZERO);

    Quantity::new(deriv_value, inner_dim)
}

pub fn numerical_integral(
    expr: &str,
    var: &str,
    a: f64,
    b: f64,
    bindings: &HashMap<String, Quantity>,
) -> Quantity {
    let n = 1000;
    let h = (b - a) / n as f64;
    let eval_at = |x: f64| -> f64 {
        let mut local_bindings = bindings.clone();
        local_bindings.insert(var.to_string(), Quantity::new(x, Dim::ZERO));
        evaluate_single_expr(expr, &local_bindings)
            .map(|q| q.value)
            .unwrap_or(f64::NAN)
    };

    let mut sum = eval_at(a) + eval_at(b);
    for i in 1..n {
        let x = a + i as f64 * h;
        let val = eval_at(x);
        if i % 2 == 0 {
            sum += 2.0 * val;
        } else {
            sum += 4.0 * val;
        }
    }
    let integral_value = (h / 3.0) * sum;

    let mut local_bindings = bindings.clone();
    local_bindings.insert(var.to_string(), Quantity::new(1.0, Dim::ZERO));
    let inner_dim = evaluate_single_expr(expr, &local_bindings)
        .map(|q| q.dim)
        .unwrap_or(Dim::ZERO);

    Quantity::new(integral_value, inner_dim)
}

/// Numerical root of `expr` (in `var`) near `guess`, via Newton's method with a
/// central-difference derivative. The solver variable is dimensionless, so the
/// result is dimensionless. Convergence requires a tiny step AND a small
/// residual — a residual-only test would accept asymptotic "false roots" like
/// 1/x -> 0 at infinity. Clear errors on divergence / non-convergence.
pub fn numerical_root(
    expr: &str,
    var: &str,
    guess: f64,
    bindings: &HashMap<String, Quantity>,
) -> Quantity {
    let h = 1e-5;
    let eval_at = |x: f64| -> f64 {
        let mut local_bindings = bindings.clone();
        local_bindings.insert(var.to_string(), Quantity::new(x, Dim::ZERO));
        evaluate_single_expr(expr, &local_bindings)
            .map(|q| q.value)
            .unwrap_or(f64::NAN)
    };

    let mut x = guess;
    let f0 = eval_at(x);
    if !f0.is_finite() {
        return Quantity::err("root hit a non-finite value while iterating");
    }
    if f0.abs() < 1e-10 {
        return Quantity::new(x, Dim::ZERO);
    }
    for _ in 0..100 {
        let fx = eval_at(x);
        if !fx.is_finite() {
            return Quantity::err("root hit a non-finite value while iterating");
        }
        let dfx = (eval_at(x + h) - eval_at(x - h)) / (2.0 * h);
        if !dfx.is_finite() || dfx == 0.0 {
            return Quantity::err("root cannot continue: derivative is zero or non-finite");
        }
        let next = x - fx / dfx;
        if !next.is_finite() {
            return Quantity::err("root diverged to a non-finite value");
        }
        let step = (next - x).abs();
        x = next;
        if step < 1e-12 * (1.0 + x.abs()) {
            let fnext = eval_at(x);
            if fnext.is_finite() && fnext.abs() < 1e-8 {
                return Quantity::new(x, Dim::ZERO);
            }
            return Quantity::err("root did not converge within 100 iterations");
        }
    }
    Quantity::err("root did not converge within 100 iterations")
}

fn format_f64(val: f64) -> String {
    let s = format!("{:.10}", val);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// Turn a numerical calculus result into the text that replaces the call.
///
/// exmex must never see "(inf)" or "(NaN)": those parse as unknown variables and
/// surface as a confusing "Unknown variable 'inf'". Propagate a carried
/// `Quantity.error` if present; otherwise reject non-finite values with an
/// actionable message. Finite results are formatted exactly as before.
fn calculus_replacement(kind: &str, args: &str, val: Quantity) -> Result<String, String> {
    if let Some(err) = val.error {
        return Err(format!("{kind}({args}) failed: {err}"));
    }
    if !val.value.is_finite() {
        return Err(format!(
            "{kind}({args}) is non-finite at the evaluation point — singular or overflow"
        ));
    }
    Ok(format!("({})", format_f64(val.value)))
}

pub fn expand_calculus(
    input: &str,
    bindings: &HashMap<String, Quantity>,
) -> Result<String, String> {
    let mut processed = preprocess(input);

    loop {
        let mut changed = false;

        if let Some((start, end)) = find_func_call(&processed, "deriv") {
            let inner = &processed[start + 6..end];
            let parts = split_top_level(inner, ',');
            if parts.len() == 2 {
                let expr_str = parts[0].trim();
                let var = parts[1].trim();
                let at = bindings.get(var).map(|q| q.value).unwrap_or(0.0);
                let val = numerical_derivative(expr_str, var, at, bindings);
                let replacement = calculus_replacement("deriv", inner, val)?;
                processed.replace_range(start..=end, &replacement);
                changed = true;
            } else {
                return Err("deriv requires (expr, var)".to_string());
            }
        } else if let Some((start, end)) = find_func_call(&processed, "integ") {
            let inner = &processed[start + 6..end];
            let parts = split_top_level(inner, ',');
            if parts.len() == 4 {
                let expr_str = parts[0].trim();
                let var = parts[1].trim();
                let a = evaluate_single_expr(parts[2].trim(), bindings)
                    .map(|q| q.value)
                    .ok_or_else(|| "Invalid integral lower bound".to_string())?;
                let b = evaluate_single_expr(parts[3].trim(), bindings)
                    .map(|q| q.value)
                    .ok_or_else(|| "Invalid integral upper bound".to_string())?;
                let val = numerical_integral(expr_str, var, a, b, bindings);
                let replacement = calculus_replacement("integ", inner, val)?;
                processed.replace_range(start..=end, &replacement);
                changed = true;
            } else {
                return Err("integ requires (expr, var, a, b)".to_string());
            }
        } else if let Some((start, end)) = find_func_call(&processed, "root") {
            let inner = &processed[start + 5..end];
            let parts = split_top_level(inner, ',');
            if parts.len() == 3 {
                let expr_str = parts[0].trim();
                let var = parts[1].trim();
                let guess = evaluate_single_expr(parts[2].trim(), bindings)
                    .map(|q| q.value)
                    .ok_or_else(|| "Invalid root guess".to_string())?;
                let val = numerical_root(expr_str, var, guess, bindings);
                let replacement = calculus_replacement("root", inner, val)?;
                processed.replace_range(start..=end, &replacement);
                changed = true;
            } else {
                return Err("root requires (expr, var, guess)".to_string());
            }
        }

        if !changed {
            break;
        }
    }

    Ok(processed)
}

#[derive(Clone, Debug)]
pub struct QuantityOpsFactory;

impl MakeOperators<Quantity> for QuantityOpsFactory {
    fn make<'a>() -> Vec<Operator<'a, Quantity>> {
        vec![
            Operator::make_bin_unary(
                "+",
                BinOp {
                    apply: |a, b| a + b,
                    prio: 0,
                    is_commutative: true,
                },
                |a| a,
            ),
            Operator::make_bin_unary(
                "-",
                BinOp {
                    apply: |a, b| a - b,
                    prio: 0,
                    is_commutative: false,
                },
                |a| Quantity::new(-a.value, a.dim),
            ),
            Operator::make_bin(
                "*",
                BinOp {
                    apply: |a, b| a * b,
                    prio: 1,
                    is_commutative: true,
                },
            ),
            Operator::make_bin(
                "/",
                BinOp {
                    apply: |a, b| a / b,
                    prio: 1,
                    is_commutative: false,
                },
            ),
            Operator::make_bin(
                "^",
                BinOp {
                    apply: |a, b| {
                        if !b.dim.is_zero() {
                            return Quantity::err("Exponent must be dimensionless");
                        }
                        if !b.value.is_finite() {
                            return Quantity::err("Exponent must be a finite number");
                        }
                        if b.value.fract() != 0.0 {
                            // Fractional powers keep Dim = [i8; 7]: only a
                            // dimensionless base is allowed (use sqrt to halve
                            // dimensioned units). Negative bases would give NaN
                            // via powf, so reject them with a clear error.
                            if !a.dim.is_zero() {
                                return Quantity::err(
                                    "Fractional exponents require a dimensionless base",
                                );
                            }
                            if a.value < 0.0 {
                                return Quantity::err(
                                    "Fractional exponent of a negative base is not a real number",
                                );
                            }
                            return Quantity::new(a.value.powf(b.value), Dim::ZERO);
                        }
                        let exp = b.value as i8;
                        let mut new_dim = a.dim;
                        for d in new_dim.0.iter_mut() {
                            *d *= exp;
                        }
                        Quantity::new(a.value.powf(b.value), new_dim)
                    },
                    prio: 2,
                    is_commutative: false,
                },
            ),
            Operator::make_unary("sin", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.sin(), Dim::ZERO)
                }
            }),
            Operator::make_unary("cos", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.cos(), Dim::ZERO)
                }
            }),
            Operator::make_unary("tan", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.tan(), Dim::ZERO)
                }
            }),
            Operator::make_unary("asin", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.asin(), Dim::ZERO)
                }
            }),
            Operator::make_unary("acos", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.acos(), Dim::ZERO)
                }
            }),
            Operator::make_unary("atan", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.atan(), Dim::ZERO)
                }
            }),
            Operator::make_unary("sinh", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.sinh(), Dim::ZERO)
                }
            }),
            Operator::make_unary("cosh", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.cosh(), Dim::ZERO)
                }
            }),
            Operator::make_unary("tanh", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.tanh(), Dim::ZERO)
                }
            }),
            Operator::make_unary("ln", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.ln(), Dim::ZERO)
                }
            }),
            Operator::make_unary("log", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.log10(), Dim::ZERO)
                }
            }),
            Operator::make_unary("exp", |a| {
                if !a.dim.is_zero() {
                    Quantity::err("Argument must be dimensionless")
                } else {
                    Quantity::new(a.value.exp(), Dim::ZERO)
                }
            }),
            Operator::make_unary("abs", |a| Quantity::new(a.value.abs(), a.dim)),
            Operator::make_unary("floor", |a| Quantity::new(a.value.floor(), a.dim)),
            Operator::make_unary("ceil", |a| Quantity::new(a.value.ceil(), a.dim)),
            Operator::make_unary("round", |a| Quantity::new(a.value.round(), a.dim)),
            Operator::make_unary("sqrt", |a| {
                let mut new_dim = a.dim;
                for i in 0..7 {
                    if a.dim.0[i] % 2 != 0 {
                        return Quantity::err("Cannot take sqrt of a dimension with odd exponent");
                    }
                    new_dim.0[i] /= 2;
                }
                Quantity::new(a.value.sqrt(), new_dim)
            }),
            Operator::make_unary("factorial", |a| {
                if let Some(e) = a.error {
                    return Quantity::err(e);
                }
                if !a.dim.is_zero() {
                    return Quantity::err("factorial requires a dimensionless argument");
                }
                if !a.value.is_finite() || a.value < 0.0 || a.value.fract() != 0.0 {
                    return Quantity::err("factorial requires a non-negative integer");
                }
                if a.value > 170.0 {
                    return Quantity::err("factorial overflow: argument must be <= 170");
                }
                let n = a.value as u32;
                let mut acc = 1.0;
                for k in 2..=n {
                    acc *= k as f64;
                }
                Quantity::new(acc, Dim::ZERO)
            }),
            Operator::make_bin(
                "min",
                BinOp {
                    apply: |a, b| {
                        if let Some(e) = a.error {
                            return Quantity::err(e);
                        }
                        if let Some(e) = b.error {
                            return Quantity::err(e);
                        }
                        if a.dim == b.dim {
                            Quantity::new(a.value.min(b.value), a.dim)
                        } else {
                            Quantity::err("min requires matching dimensions")
                        }
                    },
                    prio: 3,
                    is_commutative: true,
                },
            ),
            Operator::make_bin(
                "max",
                BinOp {
                    apply: |a, b| {
                        if let Some(e) = a.error {
                            return Quantity::err(e);
                        }
                        if let Some(e) = b.error {
                            return Quantity::err(e);
                        }
                        if a.dim == b.dim {
                            Quantity::new(a.value.max(b.value), a.dim)
                        } else {
                            Quantity::err("max requires matching dimensions")
                        }
                    },
                    prio: 3,
                    is_commutative: true,
                },
            ),
            Operator::make_bin(
                "atan2",
                BinOp {
                    apply: |a, b| {
                        if let Some(e) = a.error {
                            return Quantity::err(e);
                        }
                        if let Some(e) = b.error {
                            return Quantity::err(e);
                        }
                        if !a.dim.is_zero() || !b.dim.is_zero() {
                            return Quantity::err("atan2 requires dimensionless arguments");
                        }
                        Quantity::new(a.value.atan2(b.value), Dim::ZERO)
                    },
                    prio: 3,
                    is_commutative: false,
                },
            ),
            Operator::make_bin(
                "mod",
                BinOp {
                    apply: |a, b| {
                        if let Some(e) = a.error {
                            return Quantity::err(e);
                        }
                        if let Some(e) = b.error {
                            return Quantity::err(e);
                        }
                        if a.dim != b.dim {
                            return Quantity::err("mod requires matching dimensions");
                        }
                        if b.value == 0.0 {
                            return Quantity::err("mod requires a non-zero divisor");
                        }
                        // Floor modulo (sign of the divisor) to match Python /
                        // np.mod, not Rust's truncated `%`. Adjust fmod once.
                        let rem = a.value % b.value;
                        let r = if rem != 0.0 && (rem < 0.0) != (b.value < 0.0) {
                            rem + b.value
                        } else {
                            rem
                        };
                        let r = if r == 0.0 { 0.0 } else { r }; // normalize -0.0
                        Quantity::new(r, a.dim)
                    },
                    prio: 3,
                    is_commutative: false,
                },
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(v: f64) -> Quantity {
        Quantity::new(v, Dim::ZERO)
    }

    fn eval_str(s: &str) -> Quantity {
        eval_with(s, &[])
    }

    fn eval_with(s: &str, extra: &[(&str, Quantity)]) -> Quantity {
        let binds = binds_with(extra);
        let processed = expand_calculus(s, &binds).unwrap();
        let expr: FlatEx<Quantity, QuantityOpsFactory> = FlatEx::parse(&processed).unwrap();
        let var_names = expr.var_names();
        let mut vars = Vec::new();
        for name in var_names {
            if let Some(q) = binds.get(name) {
                vars.push(q.clone());
            } else {
                panic!("Unknown variable in test: {}", name);
            }
        }
        expr.eval(&vars).unwrap()
    }

    fn binds_with(extra: &[(&str, Quantity)]) -> HashMap<String, Quantity> {
        let mut binds = HashMap::new();
        for (k, v) in default_bindings() {
            binds.insert(k.to_string(), v);
        }
        for (k, v) in extra {
            binds.insert((*k).to_string(), v.clone());
        }
        binds
    }

    #[test]
    fn dim_math() {
        assert_eq!(Dim::LENGTH * Dim::TIME, Dim([0, 1, 1, 0, 0, 0, 0]));
        assert_eq!(Dim::LENGTH / Dim::TIME, Dim([0, 1, -1, 0, 0, 0, 0]));
        assert_eq!(Dim::LENGTH + Dim::LENGTH, Some(Dim::LENGTH));
        assert_eq!(Dim::LENGTH + Dim::TIME, None);
    }

    #[test]
    fn preprocess_spaces() {
        assert_eq!(preprocess("5 m"), "5*m");
        assert_eq!(preprocess("5 * m"), "5*m");
        assert_eq!(preprocess("2(x)"), "2*(x)");
        assert_eq!(preprocess("2.5"), "2.5");
        assert_eq!(preprocess("(a)2"), "(a)*2");
        assert_eq!(preprocess("m s"), "m*s");
        assert_eq!(preprocess("m/s"), "m/s");
        assert_eq!(preprocess("sin(x)"), "sin(x)");
        assert_eq!(preprocess("sin (x)"), "sin(x)");
        assert_eq!(preprocess("2 sin(x)"), "2*sin(x)");
        assert_eq!(preprocess("min(a, b)"), "min(a,b)");
    }

    #[test]
    fn preprocess_mathcad_juxtaposition() {
        // Juxtaposition binds tighter than '/' — denominators get grouped.
        assert_eq!(preprocess("5 m / 2 s"), "5*m/(2*s)");
        assert_eq!(preprocess("1 / 2 x"), "1/(2*x)");
        assert_eq!(preprocess("2 x / 3 y"), "2*x/(3*y)");
        assert_eq!(preprocess("6 kg m / 2 s^2"), "6*kg*m/(2*s^2)");
        assert_eq!(preprocess("2 (a+b) / 3 c"), "2*(a+b)/(3*c)");
        assert_eq!(preprocess("a / b c / d e"), "a/(b*c)/(d*e)");
        // Powers bind tighter than juxtaposition.
        assert_eq!(preprocess("2 m^2"), "2*m^2");
        assert_eq!(preprocess("x^2 y"), "x^2*y");
        assert_eq!(preprocess("2^3 m"), "2^3*m");
        // Everything else keeps the minimal, left-to-right form.
        assert_eq!(preprocess("kg m / s^2"), "kg*m/s^2");
        assert_eq!(preprocess("5 * m / 2 * s"), "5*m/2*s");
        assert_eq!(preprocess("a b c"), "a*b*c");
        assert_eq!(preprocess("(a+b)(c+d)"), "(a+b)*(c+d)");
        assert_eq!(preprocess("sin(x) cos(x)"), "sin(x)*cos(x)");
        assert_eq!(preprocess("-2 m"), "-2*m");
        assert_eq!(preprocess("5 m / (2 s)"), "5*m/(2*s)");
    }

    #[test]
    fn preprocess_idempotent() {
        for s in [
            "5 m / 2 s",
            "1 / 2 x",
            "2 x / 3 y",
            "6 kg m / 2 s^2",
            "2 m^2",
            "min(2 m, 3 m)",
            "deriv(x^2, x)",
            "5*m/(2*s)",
            "(a+b)(c+d)",
            "2 sin(x)",
        ] {
            let once = preprocess(s);
            assert_eq!(preprocess(&once), once, "not idempotent for {s:?}");
        }
    }

    #[test]
    fn preprocess_malformed_passthrough() {
        // preprocess never panics; exmex produces the parse error downstream.
        assert_eq!(preprocess("2 +"), "2+");
        assert_eq!(preprocess("(a"), "(a");
        assert_eq!(preprocess("a)"), "a)");
        assert_eq!(preprocess(""), "");
        assert_eq!(preprocess("()"), "()");
    }

    #[test]
    fn preprocess_function_and_variable_spacing() {
        // deriv/integ tolerate a space before '(' (previously broken).
        assert_eq!(preprocess("deriv (x^2, x)"), "deriv(x^2,x)");
        assert_eq!(preprocess("integ (x^2, x, 0, 3)"), "integ(x^2,x,0,3)");
        // Non-function identifier + parens is implicit multiplication,
        // with or without a space (previously inconsistent).
        assert_eq!(preprocess("x(y)"), "x*(y)");
        assert_eq!(preprocess("x (y)"), "x*(y)");
    }

    // ---- Step 11a: scientific-notation literals (shared preprocess) ----

    #[test]
    fn preprocess_scientific_literals() {
        // An adjacent e/E + optional sign + digits is ONE literal, expanded to
        // a plain decimal so exmex keeps its default digits-and-dots pattern.
        for (input, expected) in [
            ("1e-5", "0.00001"),
            ("2E3", "2000"),
            ("1.5e-3", "0.0015"),
            ("1e+2", "100"),
            ("5e0", "5"),
            ("0e9", "0"),
            ("1.e2", "100"),
            ("1e0", "1"),
            ("007e2", "700"),
            ("1.50e-3", "0.0015"),
            ("123.456e-2", "1.23456"),
            ("0.001e3", "1"),
            ("10e-1", "1"),
            ("3e8", "300000000"),
        ] {
            assert_eq!(preprocess(input), expected, "input {input:?}");
        }
        assert_eq!(preprocess("6.626e-34"), format!("0.{}6626", "0".repeat(33)));
    }

    #[test]
    fn preprocess_scientific_adjacency_rules() {
        // Whitespace breaks adjacency; a bare 'e' (no digits) stays Euler's e.
        assert_eq!(preprocess("2 e"), "2*e");
        assert_eq!(preprocess("1e"), "1*e");
        assert_eq!(preprocess("1 e-5"), "1*e-5");
        assert_eq!(preprocess("2e -3"), "2*e-3");
        assert_eq!(preprocess("2e-x"), "2*e-x");
        assert_eq!(preprocess("1e-5e-5"), "0.00001*e-5");
        assert_eq!(preprocess("2e3e4"), "2000*e4");
        assert_eq!(preprocess("e5"), "e5");
    }

    #[test]
    fn preprocess_scientific_malformed_passthrough() {
        // preprocess stays infallible; exmex rejects what it cannot parse.
        assert_eq!(preprocess("1e+"), "1*e+");
        assert_eq!(preprocess("1e-"), "1*e-");
        assert_eq!(preprocess("2e+"), "2*e+");
        assert_eq!(preprocess("1_000e3"), "1*_000e3");
        assert_eq!(preprocess("E5"), "E5");
    }

    #[test]
    fn preprocess_scientific_units_and_precedence() {
        assert_eq!(preprocess("2e-3m"), "0.002*m");
        assert_eq!(preprocess("2e-3 m"), "0.002*m");
        assert_eq!(preprocess("3e8 m / s"), "300000000*m/s");
        assert_eq!(preprocess("1e-5 s"), "0.00001*s");
        assert_eq!(preprocess("2e3^2"), "2000^2");
        assert_eq!(preprocess("1 / 2e3"), "1/2000");
        assert_eq!(preprocess("5 m / 2e-3 s"), "5*m/(0.002*s)");
        assert_eq!(preprocess("2 * 1e3"), "2*1000");
    }

    #[test]
    fn preprocess_scientific_idempotent() {
        for s in [
            "1e-5",
            "2E3",
            "1.5e-3",
            "2e-3m",
            "3e8 m / s",
            "5 m / 2e-3 s",
            ".5e3",
            "1e999",
            "1e-999",
            "2e3^2",
            "1e-5e-5",
        ] {
            let once = preprocess(s);
            assert_eq!(preprocess(&once), once, "not idempotent for {s:?}");
        }
    }

    #[test]
    fn preprocess_scientific_overflow_underflow() {
        // Beyond f64 range both engines agree: inf / 0 (Python float() semantics).
        let inf_form = format!("1{}", "0".repeat(400));
        assert_eq!(preprocess("1e999"), inf_form);
        assert_eq!(preprocess("1e999999999999999999999"), inf_form);
        assert_eq!(preprocess("1e-999"), "0");
        assert_eq!(preprocess("1e-999999999999999999999"), "0");
        assert_eq!(preprocess("0e999999"), "0");
        assert_eq!(preprocess("1e308").len(), 309);
        // Output stays bounded even for absurd exponents.
        assert!(preprocess("1e999999999999999999999").len() <= 401);
        assert!(eval_str("1e999").value.is_infinite());
        assert_eq!(eval_str("1e-999").value, 0.0);
    }

    #[test]
    fn preprocess_leading_dot_literals() {
        // ".5"-style literals are recognized only in prefix position.
        assert_eq!(preprocess(".5"), ".5");
        assert_eq!(preprocess(".5e3"), "500");
        assert_eq!(preprocess("2*.5e3"), "2*500");
        assert_eq!(preprocess("(.5e3)"), "(500)");
        assert_eq!(preprocess(".25e2 m"), "25*m");
        assert_eq!(preprocess("-.5e1"), "-5");
        // After an operand the '.' stays Other — existing behavior preserved.
        assert_eq!(preprocess("x.5"), "x.5");
        assert_eq!(preprocess("2.5.3"), "2.5.3");
        assert_eq!(preprocess("2 .5"), "2.5");
    }

    #[test]
    fn eval_scientific_literals() {
        assert_eq!(eval_str("1e-5").value, 1e-5);
        assert_eq!(eval_str("1E-5").value, 1e-5);
        assert_eq!(eval_str("2E3").value, 2000.0);
        assert_eq!(eval_str("1e+2").value, 100.0);
        assert_eq!(eval_str("6.626e-34").value, 6.626e-34);
        assert_eq!(eval_str(".5e3").value, 500.0);
        let len = eval_str("2e-3 m");
        assert_eq!(len.value, 0.002);
        assert_eq!(len.dim, Dim::LENGTH);
        let vel = eval_str("3e8 m / s");
        assert_eq!(vel.value, 3e8);
        assert_eq!(vel.dim, Dim::LENGTH / Dim::TIME);
    }

    #[test]
    fn eval_scientific_preserves_euler() {
        assert_eq!(eval_str("2 e").value, 2.0 * std::f64::consts::E);
        assert_eq!(eval_str("1e").value, std::f64::consts::E);
        assert_eq!(eval_str("1 e-5").value, std::f64::consts::E - 5.0);
        assert_eq!(eval_str("2e -3").value, 2.0 * std::f64::consts::E - 3.0);
        let r = eval_with("2e-x", &[("x", q(1.0))]);
        assert_eq!(r.value, 2.0 * std::f64::consts::E - 1.0);
    }

    #[test]
    fn eval_scientific_in_calculus() {
        // Scientific literals work as calculus bounds, bodies and guesses.
        let i = eval_str("integ(x^2, x, 0, 1e0)");
        assert!((i.value - 1.0 / 3.0).abs() < 1e-9);
        let j = eval_str("integ(x^2, x, 0, 2e0)");
        assert!((j.value - 8.0 / 3.0).abs() < 1e-9);
        let d = eval_with("deriv(1e-3*x^2, x)", &[("x", q(3.0))]);
        assert!((d.value - 0.006).abs() < 1e-7);
        let r = eval_str("root(x^2 - 4e0, x, 1e0)");
        assert!((r.value - 2.0).abs() < 1e-6);
    }

    #[test]
    fn eval_mathcad_velocity() {
        let v = eval_str("5 m / 2 s");
        assert_eq!(v.value, 2.5);
        assert_eq!(v.dim, Dim::LENGTH / Dim::TIME);
        // Parenthesized denominators give the same answer as before.
        let p = eval_str("5 m / (2 s)");
        assert_eq!(p.value, 2.5);
        assert_eq!(p.dim, Dim::LENGTH / Dim::TIME);
    }

    #[test]
    fn eval_one_over_juxtaposition() {
        let r = eval_str("1 / 2 m");
        assert_eq!(r.value, 0.5);
        assert_eq!(r.dim, Dim([0, -1, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn eval_chained_division() {
        let r = eval_str("10 m / 2 s / 5");
        assert_eq!(r.value, 1.0);
        assert_eq!(r.dim, Dim::LENGTH / Dim::TIME);
        let n = eval_str("100 / 10 / 2");
        assert_eq!(n.value, 5.0);
        assert!(n.dim.is_zero());
    }

    #[test]
    fn eval_powers_bind_tighter_than_juxtaposition() {
        let a = eval_str("2 m^2");
        assert_eq!(a.value, 2.0);
        assert_eq!(a.dim, Dim::LENGTH * Dim::LENGTH);

        let b = eval_str("m^2 s");
        assert_eq!(b.value, 1.0);
        assert_eq!(b.dim, Dim::LENGTH * Dim::LENGTH * Dim::TIME);

        let c = eval_str("2^3 m");
        assert_eq!(c.value, 8.0);
        assert_eq!(c.dim, Dim::LENGTH);
    }

    #[test]
    fn eval_force_dimensions() {
        let f = eval_str("6 kg m / 2 s^2");
        assert_eq!(f.value, 3.0);
        assert_eq!(f.dim, Dim::MASS * Dim::LENGTH / (Dim::TIME * Dim::TIME));
    }

    #[test]
    fn eval_juxtaposition_with_variables() {
        let r = eval_with("2 x / 3 y", &[("x", q(6.0)), ("y", q(2.0))]);
        assert_eq!(r.value, 2.0);
        assert!(r.dim.is_zero());

        let s = eval_with("x^2 y", &[("x", q(3.0)), ("y", q(2.0))]);
        assert_eq!(s.value, 18.0);
    }

    #[test]
    fn eval_parenthesised_groups_juxtapose() {
        let r = eval_with("(a+b) c", &[("a", q(1.0)), ("b", q(2.0)), ("c", q(3.0))]);
        assert_eq!(r.value, 9.0);

        let s = eval_with(
            "2 (a+b) / 3 c",
            &[("a", q(1.0)), ("b", q(2.0)), ("c", q(1.0))],
        );
        assert_eq!(s.value, 2.0);
    }

    #[test]
    fn eval_ms_is_one_unit_m_s_is_two() {
        let ms = eval_str("5 ms");
        assert_eq!(ms.value, 0.005);
        assert_eq!(ms.dim, Dim::TIME);

        let m_s = eval_str("5 m s");
        assert_eq!(m_s.value, 5.0);
        assert_eq!(m_s.dim, Dim::LENGTH * Dim::TIME);
    }

    #[test]
    fn eval_unary_signs_with_juxtaposition() {
        let a = eval_str("-2 m");
        assert_eq!(a.value, -2.0);
        assert_eq!(a.dim, Dim::LENGTH);

        let b = eval_with("2 -x", &[("x", q(5.0))]);
        assert_eq!(b.value, -3.0);

        let c = eval_with("-x y", &[("x", q(2.0)), ("y", q(3.0))]);
        assert_eq!(c.value, -6.0);
    }

    #[test]
    fn eval_explicit_operators_keep_left_to_right() {
        // Explicit '*' and '/' are untouched by the Mathcad rule.
        let r = eval_str("5 * m / 2 * s");
        assert_eq!(r.value, 2.5);
        assert_eq!(r.dim, Dim::LENGTH * Dim::TIME);
    }

    #[test]
    fn expand_calculus_inside_juxtaposition() {
        let res = expand_calculus("2 deriv(x^2, x)", &HashMap::new()).unwrap();
        assert_eq!(res, "2*(0)");
    }

    #[test]
    fn quantity_add_mismatch() {
        let a = Quantity::new(2.0, Dim::LENGTH);
        let b = Quantity::new(3.0, Dim::TIME);
        let sum = a + b;
        assert!(sum.error.is_some());
        assert!(sum.error.unwrap().contains("Dimension mismatch"));
    }

    #[test]
    fn quantity_mul() {
        let a = Quantity::new(2.0, Dim::LENGTH);
        let b = Quantity::new(3.0, Dim::TIME);
        let prod = a * b;
        assert!(prod.error.is_none());
        assert_eq!(prod.value, 6.0);
        assert_eq!(prod.dim, Dim::LENGTH * Dim::TIME);
    }

    #[test]
    fn math_dimensionless() {
        let tan = eval_str("tan(pi / 4)");
        assert!((tan.value - 1.0).abs() < 1e-9);
        assert!(tan.dim.is_zero());

        let ln = eval_str("ln(e)");
        assert!((ln.value - 1.0).abs() < 1e-9);
        assert!(ln.dim.is_zero());
    }

    #[test]
    fn math_preserves_dimensions() {
        let abs = eval_str("abs(-5 m)");
        assert_eq!(abs.value, 5.0);
        assert_eq!(abs.dim, Dim::LENGTH);
    }

    #[test]
    fn math_min_max() {
        let min = eval_str("min(2 m, 3 m)");
        assert_eq!(min.value, 2.0);
        assert_eq!(min.dim, Dim::LENGTH);

        let max = eval_str("max(2 m, 3 m)");
        assert_eq!(max.value, 3.0);
        assert_eq!(max.dim, Dim::LENGTH);
    }

    #[test]
    fn math_min_dimension_mismatch() {
        let min = eval_str("min(2 m, 3 s)");
        assert!(min.error.is_some());
    }

    #[test]
    fn test_expand_calculus_deriv() {
        let res = expand_calculus("deriv(x^2, x)", &HashMap::new()).unwrap();
        assert_eq!(res, "(0)");
    }

    #[test]
    fn test_expand_calculus_integ() {
        let res = expand_calculus("integ(x^2, x, 0, 3)", &HashMap::new()).unwrap();
        assert_eq!(res, "(9)");
    }

    // ---- Step 7: non-finite calculus guard ----

    #[test]
    fn deriv_singular_at_zero_errors() {
        let binds = binds_with(&[("x", q(0.0))]);
        let err =
            expand_calculus("deriv(1/x, x)", &binds).expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
        assert!(!err.contains("Unknown variable"), "got: {err}");
    }

    #[test]
    fn deriv_singular_unbound_errors() {
        // An unbound variable defaults to 0, where 1/x is singular.
        let err = expand_calculus("deriv(1/x, x)", &HashMap::new())
            .expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
        assert!(!err.contains("Unknown variable"), "got: {err}");
    }

    #[test]
    fn integ_across_singularity_errors() {
        let err = expand_calculus("integ(1/x, x, -1, 1)", &binds_with(&[]))
            .expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
        assert!(err.contains("integ"), "got: {err}");
    }

    #[test]
    fn integ_from_zero_errors() {
        let err = expand_calculus("integ(1/x, x, 0, 1)", &binds_with(&[]))
            .expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
    }

    #[test]
    fn deriv_overflow_errors() {
        // exp(1000) overflows f64 to inf; the stencil probe rejects it.
        let binds = binds_with(&[("x", q(1000.0))]);
        let err =
            expand_calculus("deriv(exp(x), x)", &binds).expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
    }

    #[test]
    fn sinc_derivative_at_zero_is_singular() {
        // sin(x)/x has a removable singularity at 0, but the engine evaluates
        // f(0) = 0/0 = NaN, so the stencil guard rejects it. Documented limit:
        // the numeric engine cannot see removable singularities.
        let binds = binds_with(&[("x", q(0.0))]);
        let err =
            expand_calculus("deriv(sin(x)/x, x)", &binds).expect_err("expected a non-finite error");
        assert!(err.contains("non-finite"), "got: {err}");
    }

    #[test]
    fn numerical_derivative_direct_singular_returns_nan() {
        let val = numerical_derivative("1/x", "x", 0.0, &binds_with(&[]));
        assert!(!val.value.is_finite());
    }

    #[test]
    fn numerical_integral_direct_singular_nonfinite() {
        let val = numerical_integral("1/x", "x", -1.0, 1.0, &binds_with(&[]));
        assert!(!val.value.is_finite());
    }

    // ---- Step 8: derived SI units, prefixes, and display conversion ----

    #[test]
    fn derived_unit_values_and_dims() {
        for (name, dim) in [
            ("N", Dim::FORCE),
            ("J", Dim::ENERGY),
            ("W", Dim::POWER),
            ("Pa", Dim::PRESSURE),
            ("Hz", Dim::FREQUENCY),
            ("C", Dim::CHARGE),
            ("V", Dim::VOLTAGE),
            ("ohm", Dim::RESISTANCE),
            ("F", Dim::CAPACITANCE),
            ("H", Dim::INDUCTANCE),
            ("Wb", Dim::FLUX),
            ("T", Dim::FLUX_DENSITY),
            ("S", Dim::CONDUCTANCE),
        ] {
            let unit = eval_str(name);
            assert_eq!(unit.value, 1.0, "unit {name}");
            assert_eq!(unit.dim, dim, "unit {name}");
            assert!(unit.error.is_none(), "unit {name}");
        }
    }

    #[test]
    fn derived_unit_dimension_algebra() {
        // Each identity is 1.0 in the named derived dimension.
        for (expr, dim) in [
            ("V / A", Dim::RESISTANCE),
            ("N m", Dim::ENERGY),
            ("W s", Dim::ENERGY),
            ("Pa m^2", Dim::FORCE),
            ("C / V", Dim::CAPACITANCE),
            ("V s / A", Dim::INDUCTANCE),
            ("Wb / m^2", Dim::FLUX_DENSITY),
            ("1 / ohm", Dim::CONDUCTANCE),
            ("A s", Dim::CHARGE),
            ("J / s", Dim::POWER),
            ("N / m^2", Dim::PRESSURE),
            ("1 / s", Dim::FREQUENCY),
        ] {
            let res = eval_str(expr);
            assert_eq!(res.value, 1.0, "{expr}");
            assert_eq!(res.dim, dim, "{expr}");
        }
    }

    #[test]
    fn prefixed_unit_values() {
        for (name, value, dim) in [
            ("kN", 1e3, Dim::FORCE),
            ("MN", 1e6, Dim::FORCE),
            ("kJ", 1e3, Dim::ENERGY),
            ("MJ", 1e6, Dim::ENERGY),
            ("mW", 1e-3, Dim::POWER),
            ("kW", 1e3, Dim::POWER),
            ("MW", 1e6, Dim::POWER),
            ("hPa", 1e2, Dim::PRESSURE),
            ("kPa", 1e3, Dim::PRESSURE),
            ("MPa", 1e6, Dim::PRESSURE),
            ("kHz", 1e3, Dim::FREQUENCY),
            ("MHz", 1e6, Dim::FREQUENCY),
            ("GHz", 1e9, Dim::FREQUENCY),
            ("uV", 1e-6, Dim::VOLTAGE),
            ("mV", 1e-3, Dim::VOLTAGE),
            ("kV", 1e3, Dim::VOLTAGE),
            ("uA", 1e-6, Dim::CURRENT),
            ("mA", 1e-3, Dim::CURRENT),
            ("kohm", 1e3, Dim::RESISTANCE),
            ("Mohm", 1e6, Dim::RESISTANCE),
            ("mF", 1e-3, Dim::CAPACITANCE),
            ("uF", 1e-6, Dim::CAPACITANCE),
            ("nF", 1e-9, Dim::CAPACITANCE),
            ("pF", 1e-12, Dim::CAPACITANCE),
            ("mH", 1e-3, Dim::INDUCTANCE),
            ("uH", 1e-6, Dim::INDUCTANCE),
            ("nH", 1e-9, Dim::INDUCTANCE),
            ("pH", 1e-12, Dim::INDUCTANCE),
        ] {
            let unit = eval_str(name);
            assert_eq!(unit.value, value, "unit {name}");
            assert_eq!(unit.dim, dim, "unit {name}");
        }
    }

    #[test]
    fn prefix_case_sensitivity() {
        // Mega vs milli are distinct bindings, not a case-insensitive collision.
        assert_eq!(eval_str("MW").value, 1e6);
        assert_eq!(eval_str("mW").value, 1e-3);
        assert_eq!(eval_str("MN").value, 1e6);
        assert_eq!(eval_str("Mohm").value, 1e6);
        assert_eq!(eval_str("kohm").value, 1e3);
        assert_eq!(eval_str("MW").dim, Dim::POWER);
        assert_eq!(eval_str("mW").dim, Dim::POWER);
    }

    #[test]
    fn derived_units_compose_with_numbers() {
        let sum = eval_str("2 kN + 3 N");
        assert_eq!(sum.value, 2003.0);
        assert_eq!(sum.dim, Dim::FORCE);

        let current = eval_str("100 mV / 2 ohm");
        assert!((current.value - 0.05).abs() < 1e-12);
        assert_eq!(current.dim, Dim::CURRENT);
    }

    #[test]
    fn ohm_law_relations() {
        let v = eval_str("2 A * 3 ohm");
        assert_eq!(v.value, 6.0);
        assert_eq!(v.dim, Dim::VOLTAGE);

        let i = eval_str("6 V / 3 ohm");
        assert_eq!(i.value, 2.0);
        assert_eq!(i.dim, Dim::CURRENT);

        let r = eval_str("6 V / 2 A");
        assert_eq!(r.value, 3.0);
        assert_eq!(r.dim, Dim::RESISTANCE);
    }

    #[test]
    fn energy_power_relations() {
        let e = eval_str("100 W * 60 s");
        assert_eq!(e.value, 6000.0);
        assert_eq!(e.dim, Dim::ENERGY);

        let p = eval_str("6000 J / 60 s");
        assert_eq!(p.value, 100.0);
        assert_eq!(p.dim, Dim::POWER);
    }

    #[test]
    fn display_renders_derived_names() {
        for (dim, text) in [
            (Dim::FORCE, " N"),
            (Dim::ENERGY, " J"),
            (Dim::POWER, " W"),
            (Dim::PRESSURE, " Pa"),
            (Dim::CHARGE, " C"),
            (Dim::VOLTAGE, " V"),
            (Dim::RESISTANCE, " ohm"),
            (Dim::CAPACITANCE, " F"),
            (Dim::INDUCTANCE, " H"),
            (Dim::FLUX, " Wb"),
            (Dim::FLUX_DENSITY, " T"),
            (Dim::CONDUCTANCE, " S"),
        ] {
            assert_eq!(dim.to_string(), text);
        }
        assert_eq!(eval_str("3 N").to_string(), "3 N");
        assert_eq!(eval_str("2 kg * 3 m / s^2").to_string(), "6 N");
    }

    #[test]
    fn display_keeps_hz_as_inverse_seconds() {
        // Hz is dimensionally s^-1, which is ambiguous (frequency, decay rate,
        // angular velocity), so it is NOT auto-rendered as Hz.
        assert_eq!(Dim::FREQUENCY.to_string(), " s^-1");
        assert_eq!(eval_str("5 Hz").to_string(), "5 s^-1");
    }

    #[test]
    fn display_base_units_unchanged() {
        assert_eq!(Dim::ZERO.to_string(), "");
        assert_eq!(Dim::LENGTH.to_string(), " m");
        assert_eq!(Dim::MASS.to_string(), " kg");
        assert_eq!((Dim::LENGTH / Dim::TIME).to_string(), " m·s^-1");
    }

    #[test]
    fn display_unmatched_derived_falls_back_to_base() {
        // Impulse (N·s) is not a named derived unit -> base rendering.
        let impulse = Dim::FORCE * Dim::TIME;
        assert_eq!(impulse.to_string(), " kg·m·s^-1");
    }

    #[test]
    fn all_default_binding_names_are_valid_labels() {
        // Every unit/constant name must be a legal user label (shadowing is
        // allowed), so the Rust table and the Python header stay in sync.
        for (name, _) in default_bindings() {
            assert!(
                crate::label::validate_label(name).is_ok(),
                "binding {name} is not a valid label"
            );
        }
    }

    #[test]
    fn default_bindings_have_no_duplicates() {
        use std::collections::HashSet;
        let binds = default_bindings();
        let names: HashSet<&str> = binds.iter().map(|(n, _)| *n).collect();
        assert_eq!(names.len(), binds.len(), "duplicate binding name");
    }

    #[test]
    fn user_label_shadows_derived_unit() {
        // Mathcad allows a user label to shadow a unit; the label wins.
        let r = eval_with("V + 1", &[("V", q(5.0))]);
        assert_eq!(r.value, 6.0);
        assert!(r.dim.is_zero());
    }

    #[test]
    fn derived_units_in_min_max() {
        let mn = eval_str("min(2 N, 3 N)");
        assert_eq!(mn.value, 2.0);
        assert_eq!(mn.dim, Dim::FORCE);

        let mx = eval_str("max(1 kN, 500 N)");
        assert_eq!(mx.value, 1000.0);
        assert_eq!(mx.dim, Dim::FORCE);
    }

    #[test]
    fn derived_unit_dimension_mismatch() {
        let bad = eval_str("2 N + 3 J");
        assert!(bad.error.is_some());
        assert!(bad.error.unwrap().contains("Dimension mismatch"));
    }

    #[test]
    fn sqrt_of_derived_unit_squared() {
        let r = eval_str("sqrt(4 N^2)");
        assert_eq!(r.value, 2.0);
        assert_eq!(r.dim, Dim::FORCE);
    }

    // ---- Step 9: fractional exponents (dimensionless) + variadic min/max ----

    #[test]
    fn fractional_power_dimensionless() {
        assert_eq!(eval_str("4^0.5").value, 2.0);
        assert!((eval_str("2^0.5").value - std::f64::consts::SQRT_2).abs() < 1e-12);
        assert_eq!(eval_str("0^0.5").value, 0.0);
        assert_eq!(eval_str("2.25^0.5").value, 1.5);
        assert!(eval_str("4^0.5").dim.is_zero());
    }

    #[test]
    fn fractional_power_with_binding() {
        let r = eval_with("x^0.5", &[("x", q(9.0))]);
        assert_eq!(r.value, 3.0);
        assert!(r.dim.is_zero());
        // Power still binds tighter than juxtaposition.
        let s = eval_with("2 x^0.5", &[("x", q(4.0))]);
        assert_eq!(s.value, 4.0);
    }

    #[test]
    fn fractional_power_negative_exponent() {
        assert!((eval_str("2^(-0.5)").value - 1.0 / std::f64::consts::SQRT_2).abs() < 1e-12);
        assert_eq!(eval_str("4^(-0.5)").value, 0.5);
    }

    #[test]
    fn fractional_power_cube_root_approx() {
        // 1/3 is not exact in f64, so compare with a tolerance.
        assert!((eval_str("8^(1/3)").value - 2.0).abs() < 1e-9);
    }

    #[test]
    fn fractional_power_matches_sqrt() {
        assert_eq!(eval_str("16^0.5").value, eval_str("sqrt(16)").value);
        assert!((eval_str("2^0.5").value - eval_str("sqrt(2)").value).abs() < 1e-12);
    }

    #[test]
    fn fractional_power_dimensioned_base_errors() {
        for expr in ["4 m^0.5", "(9 m^2)^0.5", "2 kg^0.5"] {
            let r = eval_str(expr);
            assert!(r.error.is_some(), "{expr} should error");
            assert!(
                r.error.unwrap().contains("dimensionless"),
                "{expr} wrong error"
            );
        }
    }

    #[test]
    fn fractional_power_negative_base_errors() {
        for expr in ["(-1)^0.5", "(-8)^(1/3)"] {
            let r = eval_str(expr);
            assert!(r.error.is_some(), "{expr} should error");
            assert!(r.error.unwrap().contains("negative"), "{expr} wrong error");
        }
    }

    #[test]
    fn integer_powers_unchanged() {
        assert_eq!(eval_str("(-2)^3").value, -8.0);
        assert_eq!(eval_str("(-2)^2").value, 4.0);
        let a = eval_str("(3 m)^2");
        assert_eq!(a.value, 9.0);
        assert_eq!(a.dim, Dim::LENGTH * Dim::LENGTH);
        let b = eval_str("2 m^3");
        assert_eq!(b.value, 2.0);
        assert_eq!(b.dim, Dim([0, 3, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn exponent_must_be_dimensionless_unchanged() {
        let r = eval_str("2^(3 m)");
        assert!(r.error.is_some());
        assert!(r.error.unwrap().contains("Exponent must be dimensionless"));
    }

    #[test]
    fn nonfinite_exponent_errors() {
        for expr in ["2^(0/0)", "2^(1/0)"] {
            let r = eval_str(expr);
            assert!(r.error.is_some(), "{expr} should error");
            assert!(r.error.unwrap().contains("finite"), "{expr} wrong error");
        }
    }

    #[test]
    fn preprocess_variadic_min_max() {
        assert_eq!(preprocess("min(a,b,c)"), "min(min(a,b),c)");
        assert_eq!(preprocess("max(a, b, c)"), "max(max(a,b),c)");
        assert_eq!(preprocess("min(a,b,c,d)"), "min(min(min(a,b),c),d)");
        assert_eq!(preprocess("min( a , b , c )"), "min(min(a,b),c)");
        // 1-2 arguments are untouched.
        assert_eq!(preprocess("min(a,b)"), "min(a,b)");
        assert_eq!(preprocess("min(a)"), "min(a)");
        assert_eq!(preprocess("min(2 m, 3 m)"), "min(2*m,3*m)");
        // Nested calls expand recursively.
        assert_eq!(
            preprocess("min(a, max(b,c,d), e)"),
            "min(min(a,max(max(b,c),d)),e)"
        );
    }

    #[test]
    fn preprocess_variadic_idempotent() {
        for s in [
            "min(a,b,c)",
            "min(a,b,c,d)",
            "min(a, max(b,c,d), e)",
            "min(5 m / 2 s, 3 m, 1 m)",
            "2 min(a,b,c)",
            "min(min(a,b),c)",
        ] {
            let once = preprocess(s);
            assert_eq!(preprocess(&once), once, "not idempotent for {s:?}");
        }
    }

    #[test]
    fn preprocess_variadic_with_juxtaposition() {
        assert_eq!(preprocess("2 min(a,b,c)"), "2*min(min(a,b),c)");
        assert_eq!(preprocess("min(a,b,c) m"), "min(min(a,b),c)*m");
        assert_eq!(preprocess("min(a,b,c) / 2 s"), "min(min(a,b),c)/(2*s)");
        // Division-wrapping still applies inside each argument.
        assert_eq!(
            preprocess("min(5 m / 2 s, 3 m, 1 m)"),
            "min(min(5*m/(2*s),3*m),1*m)"
        );
    }

    #[test]
    fn preprocess_variadic_malformed_passthrough() {
        // preprocess never panics on malformed variadic input; exmex rejects it.
        assert_eq!(preprocess("min(a,b,"), "min(min(a,b),");
        assert_eq!(preprocess("max(,)"), "max(,)");
    }

    #[test]
    fn eval_variadic_min_max() {
        assert_eq!(eval_str("min(3, 1, 2)").value, 1.0);
        assert_eq!(eval_str("max(3, 1, 2)").value, 3.0);
        assert_eq!(eval_str("min(5, 2, 8, 1, 9)").value, 1.0);
        assert_eq!(eval_str("max(5, 2, 8, 1, 9)").value, 9.0);
        let mn = eval_str("min(2 m, 3 m, 1 m)");
        assert_eq!(mn.value, 1.0);
        assert_eq!(mn.dim, Dim::LENGTH);
        let mx = eval_str("max(2 m, 3 m, 1 m)");
        assert_eq!(mx.value, 3.0);
        assert_eq!(mx.dim, Dim::LENGTH);
    }

    #[test]
    fn eval_variadic_mismatch_errors() {
        assert!(eval_str("min(2 m, 3 s, 1 m)").error.is_some());
        assert!(eval_str("max(1 m, 2 m, 3 s)").error.is_some());
    }

    #[test]
    fn eval_variadic_with_expressions() {
        assert_eq!(eval_str("min(2+3, 4, 1*2)").value, 2.0);
        assert_eq!(eval_str("max(2^2, 3, 1)").value, 4.0);
        // Fractional powers compose inside variadic calls.
        assert_eq!(eval_str("min(4^0.5, 1, 3)").value, 1.0);
        assert_eq!(eval_str("max(9^0.5, 2, 1)").value, 3.0);
    }

    #[test]
    fn eval_variadic_in_juxtaposition() {
        assert_eq!(eval_str("2 min(3, 1, 2)").value, 2.0);
        let r = eval_str("min(3, 1, 2) m");
        assert_eq!(r.value, 1.0);
        assert_eq!(r.dim, Dim::LENGTH);
    }

    // ---- Step 10: atan2 / mod / factorial / root ----

    #[test]
    fn atan2_values() {
        assert!((eval_str("atan2(1, 1)").value - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert!((eval_str("atan2(1, 0)").value - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((eval_str("atan2(0, -1)").value - std::f64::consts::PI).abs() < 1e-12);
        assert!(
            (eval_str("atan2(-1, -1)").value + 3.0 * std::f64::consts::FRAC_PI_4).abs() < 1e-12
        );
        assert!(eval_str("atan2(1, 1)").dim.is_zero());
    }

    #[test]
    fn atan2_dimensioned_errors() {
        for expr in ["atan2(1 m, 1)", "atan2(1, 1 s)"] {
            let r = eval_str(expr);
            assert!(r.error.is_some(), "{expr}");
            assert!(r.error.unwrap().contains("dimensionless"), "{expr}");
        }
    }

    #[test]
    fn mod_floor_semantics() {
        // Floor modulo (sign of divisor) matches Python / np.mod.
        assert_eq!(eval_str("mod(7, 3)").value, 1.0);
        assert_eq!(eval_str("mod(-7, 3)").value, 2.0);
        assert_eq!(eval_str("mod(7, -3)").value, -2.0);
        assert_eq!(eval_str("mod(-7, -3)").value, -1.0);
        assert_eq!(eval_str("mod(6, 3)").value, 0.0);
        // -0.0 is normalized so it displays as "0", matching np.mod.
        assert_eq!(eval_str("mod(-6, 3)").to_string(), "0");
    }

    #[test]
    fn mod_matching_dims() {
        let r = eval_str("mod(7 m, 3 m)");
        assert_eq!(r.value, 1.0);
        assert_eq!(r.dim, Dim::LENGTH);
        let s = eval_str("mod(10 m, 3 m)");
        assert_eq!(s.value, 1.0);
        assert_eq!(s.dim, Dim::LENGTH);
    }

    #[test]
    fn mod_dimension_mismatch() {
        let r = eval_str("mod(7 m, 3 s)");
        assert!(r.error.is_some());
        assert!(r.error.unwrap().contains("matching"));
    }

    #[test]
    fn mod_zero_divisor() {
        let r = eval_str("mod(5, 0)");
        assert!(r.error.is_some());
        assert!(r.error.unwrap().contains("non-zero"));
    }

    #[test]
    fn factorial_values() {
        assert_eq!(eval_str("factorial(0)").value, 1.0);
        assert_eq!(eval_str("factorial(1)").value, 1.0);
        assert_eq!(eval_str("factorial(5)").value, 120.0);
        assert_eq!(eval_str("factorial(10)").value, 3628800.0);
        assert!((eval_str("factorial(20)").value - 2.43290200817664e18).abs() < 1e6);
        assert!(eval_str("factorial(5)").dim.is_zero());
    }

    #[test]
    fn factorial_170_finite() {
        let f = eval_str("factorial(170)");
        assert!(f.error.is_none());
        assert!(f.value.is_finite());
        assert!(f.value > 0.0);
    }

    #[test]
    fn factorial_errors() {
        for (expr, msg) in [
            ("factorial(-1)", "non-negative"),
            ("factorial(2.5)", "non-negative"),
            ("factorial(171)", "overflow"),
            ("factorial(3 m)", "dimensionless"),
        ] {
            let r = eval_str(expr);
            assert!(r.error.is_some(), "{expr}");
            assert!(r.error.unwrap().contains(msg), "{expr}");
        }
    }

    #[test]
    fn root_converges_quadratic() {
        assert!((eval_str("root(x^2 - 4, x, 1)").value - 2.0).abs() < 1e-6);
        assert!((eval_str("root(x^2 - 2, x, 1)").value - std::f64::consts::SQRT_2).abs() < 1e-6);
        assert!(eval_str("root(x^2 - 4, x, 1)").dim.is_zero());
    }

    #[test]
    fn root_converges_transcendental() {
        assert!((eval_str("root(sin(x), x, 3)").value - std::f64::consts::PI).abs() < 1e-6);
        assert!((eval_str("root(cos(x), x, 1)").value - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn root_guess_is_root() {
        assert!((eval_str("root(x^2 - 4, x, 2)").value - 2.0).abs() < 1e-9);
    }

    #[test]
    fn root_double_root() {
        assert!(eval_str("root(x^2, x, 1)").value.abs() < 1e-6);
    }

    #[test]
    fn root_with_binding() {
        let r = eval_with("root(x^2 - t, x, 1)", &[("t", q(9.0))]);
        assert!((r.value - 3.0).abs() < 1e-6);
    }

    #[test]
    fn root_nonconvergence_error() {
        // x^3 - 2x + 2 from 0 cycles 0 -> 1 -> 0 under Newton: never converges.
        let err = expand_calculus("root(x^3 - 2*x + 2, x, 0)", &binds_with(&[]))
            .expect_err("expected non-convergence");
        assert!(err.contains("converge"), "got: {err}");
        assert!(err.contains("root"), "got: {err}");
    }

    #[test]
    fn root_no_real_root_error() {
        for expr in ["root(x^2 + 1, x, 1)", "root(1/x, x, 1)"] {
            let err = expand_calculus(expr, &binds_with(&[])).expect_err("expected error");
            assert!(err.contains("root"), "got: {err}");
        }
    }

    #[test]
    fn root_wrong_args_and_substitution() {
        let err = expand_calculus("root(x^2 - 4, x)", &binds_with(&[])).expect_err("wrong args");
        assert!(
            err.contains("root requires (expr, var, guess)"),
            "got: {err}"
        );
        let ok = expand_calculus("root(x^2 - 4, x, 1)", &binds_with(&[])).unwrap();
        assert_eq!(ok, "(2)");
    }

    #[test]
    fn new_functions_are_application() {
        // New names must be treated as application, not juxtaposition.
        assert_eq!(preprocess("atan2(y, x)"), "atan2(y,x)");
        assert_eq!(preprocess("mod(a, b)"), "mod(a,b)");
        assert_eq!(preprocess("factorial(n)"), "factorial(n)");
        assert_eq!(preprocess("root(x^2, x, 1)"), "root(x^2,x,1)");
        assert_eq!(preprocess("2 factorial(3)"), "2*factorial(3)");
    }
}
