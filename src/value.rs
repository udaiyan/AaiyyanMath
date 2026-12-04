//! Range values (Step 13). A range is the lazy Mathcad sequence
//! `start, start + step, ...` up to an INCLUSIVE end. It is not materialized
//! into a vector here; vectors/matrices arrive in Steps 14/15.
//!
//! Bindings hold a `Value`: either a scalar `Quantity` or a `Range`. The exmex
//! engine and all numerical calculus keep operating on scalar `Quantity` maps
//! exactly as before — `scalar_projection` feeds them only the scalar bindings,
//! so a range variable used in a scalar expression fails with a clear error
//! (handled in `Worksheet::evaluate_all`) instead of silently coercing.
//!
//! `Value` derefs to `Quantity` so existing scalar call sites (and tests) keep
//! using `.value` / `.dim` unchanged; for a range the deref exposes the start
//! as a representative scalar, which production code never reads (range misuse
//! is rejected during evaluation).
//!
//! Persistence: nothing here is serialized. `Worksheet.bindings` and
//! `Expression.range_result` are `#[serde(skip)]`, and range syntax lives in the
//! already-persisted input strings, so DOC_VERSION stays 1.

use crate::quantity::{Dim, Quantity};
use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;

/// Safety cap so a range can never allocate an unbounded number of points.
pub const MAX_RANGE_POINTS: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub start: f64,
    pub step: f64,
    pub end: f64,
    pub dim: Dim,
    /// Scalar representative (the start) so `Value` can deref to `Quantity`.
    head: Quantity,
}

impl Range {
    pub fn new(start: f64, step: f64, end: f64, dim: Dim) -> Self {
        Self {
            start,
            step,
            end,
            dim,
            head: Quantity::new(start, dim),
        }
    }

    /// Number of points, inclusive end with a small fp epsilon so e.g.
    /// `0, 0.1..1` includes 1.0 despite binary rounding.
    pub fn count(&self) -> usize {
        if self.step == 0.0 {
            return 0;
        }
        let span = (self.end - self.start) / self.step;
        if !span.is_finite() || span < 0.0 {
            return 0;
        }
        (span + 1e-9).floor() as usize + 1
    }

    /// Materialize the point magnitudes. Used by range-driven plot sampling
    /// (plot.rs) and mirrored by the Python `_range` helper.
    pub fn points(&self) -> Vec<f64> {
        (0..self.count())
            .map(|i| self.start + i as f64 * self.step)
            .collect()
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let implicit_step = self.step == 1.0 || (self.step == -1.0 && self.end < self.start);
        if implicit_step {
            write!(
                f,
                "{}..{}{} ({} values)",
                self.start,
                self.end,
                self.dim,
                self.count()
            )
        } else {
            write!(
                f,
                "{}, {}..{}{} ({} values)",
                self.start,
                self.start + self.step,
                self.end,
                self.dim,
                self.count()
            )
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Scalar(Quantity),
    Range(Range),
}

impl Value {
    pub fn as_scalar(&self) -> Option<&Quantity> {
        match self {
            Value::Scalar(q) => Some(q),
            Value::Range(_) => None,
        }
    }

    pub fn as_range(&self) -> Option<&Range> {
        match self {
            Value::Range(r) => Some(r),
            Value::Scalar(_) => None,
        }
    }

    pub fn is_range(&self) -> bool {
        matches!(self, Value::Range(_))
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Scalar(q) => write!(f, "{}", q),
            Value::Range(r) => write!(f, "{}", r),
        }
    }
}

impl Deref for Value {
    type Target = Quantity;
    fn deref(&self) -> &Quantity {
        match self {
            Value::Scalar(q) => q,
            Value::Range(r) => &r.head,
        }
    }
}

/// The scalar-only view of a binding map, for the exmex engine and calculus.
/// Range bindings are deliberately excluded so they cannot coerce to scalars.
pub fn scalar_projection(bindings: &HashMap<String, Value>) -> HashMap<String, Quantity> {
    bindings
        .iter()
        .filter_map(|(k, v)| v.as_scalar().map(|q| (k.clone(), q.clone())))
        .collect()
}

/// Find the range operator `..` at paren depth 0. Returns its byte index.
fn find_range_op(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'.' if depth == 0 && i + 1 < bytes.len() && bytes[i + 1] == b'.' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Split range syntax into its trimmed `left` (`start` or `start, second`) and
/// `right` (`end`) parts, without evaluating them. Shared by the evaluator
/// (`parse_range`) and the Python codegen so both see the same syntax.
pub fn range_parts(input: &str) -> Option<(String, String)> {
    let idx = find_range_op(input)?;
    Some((
        input[..idx].trim().to_string(),
        input[idx + 2..].trim().to_string(),
    ))
}

/// Detect and evaluate range syntax `start..end` or `start, second..end`.
/// Returns `None` when the input is not range syntax (so the normal scalar
/// path runs); `Some(Err(..))` for malformed ranges; `Some(Ok(range))` on success.
pub fn parse_range(
    input: &str,
    bindings: &HashMap<String, Quantity>,
) -> Option<Result<Range, String>> {
    let (left, right) = range_parts(input)?;
    Some(build_range(&left, &right, bindings))
}

fn build_range(
    left: &str,
    right: &str,
    bindings: &HashMap<String, Quantity>,
) -> Result<Range, String> {
    let mut local = bindings.clone();
    for (name, q) in crate::quantity::default_bindings() {
        local.entry(name.to_string()).or_insert(q);
    }
    let eval = |s: &str| -> Result<Quantity, String> {
        let q = crate::quantity::evaluate_single_expr(s, &local)
            .ok_or_else(|| format!("invalid range bound '{s}'"))?;
        if let Some(e) = &q.error {
            return Err(format!("invalid range bound '{s}': {e}"));
        }
        if !q.value.is_finite() {
            return Err(format!("range bound '{s}' is non-finite"));
        }
        Ok(q)
    };

    let parts = crate::quantity::split_top_level(left, ',');
    if parts.len() > 2 {
        return Err("range syntax is start..end or start, second..end".to_string());
    }
    let a = eval(parts[0].trim())?;
    let c = eval(right)?;
    if a.dim != c.dim {
        return Err("range bounds must have matching dimensions".to_string());
    }
    let step = if parts.len() == 2 {
        let b = eval(parts[1].trim())?;
        if b.dim != a.dim {
            return Err("range bounds must have matching dimensions".to_string());
        }
        let s = b.value - a.value;
        if s == 0.0 {
            return Err("range step must be non-zero".to_string());
        }
        if c.value != a.value && ((c.value - a.value) > 0.0) != (s > 0.0) {
            return Err("range step does not reach the end".to_string());
        }
        s
    } else if c.value >= a.value {
        1.0
    } else {
        -1.0
    };
    let range = Range::new(a.value, step, c.value, a.dim);
    if range.count() > MAX_RANGE_POINTS {
        return Err(format!(
            "range has too many points (max {MAX_RANGE_POINTS})"
        ));
    }
    Ok(range)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantity::default_bindings;

    fn binds() -> HashMap<String, Quantity> {
        default_bindings()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    fn ok_range(input: &str) -> Range {
        parse_range(input, &binds())
            .expect("should be range syntax")
            .expect("should parse")
    }

    #[test]
    fn non_range_inputs_return_none() {
        for s in [
            "2 + 3",
            "sin(x)",
            "1.5",
            "5 m / 2 s",
            "",
            "deriv(x^2, x)",
            "1.2.3",
        ] {
            assert!(parse_range(s, &binds()).is_none(), "{s}");
        }
    }

    #[test]
    fn inclusive_end_and_counts() {
        for (input, count, last) in [
            ("0..10", 11, 10.0),
            ("0..0", 1, 0.0),
            ("5..1", 5, 1.0),
            ("3..-3", 7, -3.0),
            ("0, 0.1..1", 11, 1.0),
            ("0, 0.3..1", 4, 0.9),
            ("0, 2..10", 6, 10.0),
            ("0, -2..-6", 4, -6.0),
            ("1, 1.5..3", 5, 3.0),
        ] {
            let r = ok_range(input);
            assert_eq!(r.count(), count, "{input}");
            assert!((r.points().last().unwrap() - last).abs() < 1e-9, "{input}");
        }
    }

    #[test]
    fn dimensioned_ranges() {
        let r = ok_range("0 m..10 m");
        assert_eq!(r.dim, Dim::LENGTH);
        assert_eq!(r.count(), 11);
        let s = ok_range("0 s, 0.5 s..2 s");
        assert_eq!(s.dim, Dim::TIME);
        assert_eq!(s.count(), 5);
    }

    #[test]
    fn error_cases() {
        for (input, msg) in [
            ("0, 0..5", "non-zero"),
            ("0, 2..-5", "does not reach"),
            ("0, -1..5", "does not reach"),
            ("0 m..10 s", "matching dimensions"),
            ("0 m, 1 s..10 m", "matching dimensions"),
            ("0..1/0", "non-finite"),
            ("..5", "invalid range bound"),
            ("0..", "invalid range bound"),
            ("0, 1, 2..10", "start..end or start, second..end"),
        ] {
            let err = parse_range(input, &binds())
                .expect("range syntax")
                .expect_err("should fail");
            assert!(err.contains(msg), "{input}: {err}");
        }
    }

    #[test]
    fn too_many_points_errors() {
        let err = parse_range("0..2000000", &binds())
            .unwrap()
            .expect_err("cap");
        assert!(err.contains("too many points"));
        assert!(parse_range("0..999999", &binds()).unwrap().is_ok());
        assert!(parse_range("0..1000000", &binds()).unwrap().is_err());
    }

    #[test]
    fn display_forms() {
        assert_eq!(ok_range("0..10").to_string(), "0..10 (11 values)");
        assert_eq!(ok_range("5..1").to_string(), "5..1 (5 values)");
        assert_eq!(ok_range("0, 0.5..2").to_string(), "0, 0.5..2 (5 values)");
        assert_eq!(ok_range("0 m..2 m").to_string(), "0..2 m (3 values)");
    }

    #[test]
    fn value_deref_and_accessors() {
        let s = Value::Scalar(Quantity::new(5.0, Dim::LENGTH));
        assert_eq!(s.value, 5.0);
        assert_eq!(s.dim, Dim::LENGTH);
        assert!(s.as_scalar().is_some());
        assert!(!s.is_range());
        let r = Value::Range(ok_range("0..10"));
        assert!(r.is_range());
        assert!(r.as_scalar().is_none());
        assert_eq!(r.as_range().unwrap().count(), 11);
    }

    #[test]
    fn projection_keeps_only_scalars() {
        let mut m: HashMap<String, Value> = HashMap::new();
        m.insert("a".into(), Value::Scalar(Quantity::new(2.0, Dim::ZERO)));
        m.insert("i".into(), Value::Range(ok_range("0..10")));
        let p = scalar_projection(&m);
        assert_eq!(p.len(), 1);
        assert_eq!(p.get("a").unwrap().value, 2.0);
        assert!(!p.contains_key("i"));
    }

    #[test]
    fn range_op_inside_parens_is_not_a_range() {
        assert!(parse_range("min(0..10, 2)", &binds()).is_none());
    }

    #[test]
    fn bounds_use_bindings_and_defaults() {
        assert_eq!(ok_range("0..2^3").count(), 9);
        assert_eq!(ok_range("0..pi").count(), 4);
        let mut b = binds();
        b.insert("n".into(), Quantity::new(4.0, Dim::ZERO));
        let r = parse_range("1..n", &b).unwrap().unwrap();
        assert_eq!(r.count(), 4);
    }

    #[test]
    fn range_parts_splits_without_evaluating() {
        assert_eq!(
            range_parts("0, 0.5..2"),
            Some(("0, 0.5".to_string(), "2".to_string()))
        );
        assert_eq!(
            range_parts("0..n"),
            Some(("0".to_string(), "n".to_string()))
        );
        assert_eq!(range_parts("2 + 3"), None);
    }
}
