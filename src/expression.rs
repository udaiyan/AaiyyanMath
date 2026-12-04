use crate::quantity::{Quantity, QuantityOpsFactory};
use crate::value::Range;
use eframe::egui;
use exmex::{Express, FlatEx};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize)]
pub struct Expression {
    pub label: String,
    pub input: String,
    #[serde(skip)]
    pub result: Option<Quantity>,
    #[serde(skip)]
    pub error: Option<String>,
    #[serde(skip)]
    pub range_result: Option<Range>,
}

impl Expression {
    pub fn new(label: &str, initial_input: &str) -> Self {
        Self {
            label: label.to_owned(),
            input: initial_input.to_owned(),
            result: None,
            error: None,
            range_result: None,
        }
    }

    pub fn evaluate(&mut self, bindings: &HashMap<String, Quantity>) {
        self.result = None;
        self.error = None;
        self.range_result = None;

        if let Err(e) = crate::label::validate_label(self.label.trim()) {
            self.error = Some(format!("Invalid label: {e}"));
            return;
        }

        if self.input.trim().is_empty() {
            return;
        }

        // Range literals (Step 13a) are evaluated before the scalar engine;
        // they never enter exmex. Non-range inputs fall through unchanged.
        if let Some(attempt) = crate::value::parse_range(&self.input, bindings) {
            match attempt {
                Ok(r) => self.range_result = Some(r),
                Err(e) => self.error = Some(e),
            }
            return;
        }

        let processed = match crate::quantity::expand_calculus(&self.input, bindings) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };

        let expr: FlatEx<Quantity, QuantityOpsFactory> =
            match FlatEx::<Quantity, QuantityOpsFactory>::parse(&processed) {
                Ok(e) => e,
                Err(e) => {
                    self.error = Some(format!("Parse error: {}", e));
                    return;
                }
            };

        let mut local_bindings = bindings.clone();
        for (name, q) in crate::quantity::default_bindings() {
            local_bindings.entry(name.to_string()).or_insert(q);
        }

        let var_names = expr.var_names();
        let mut vars = Vec::new();
        for name in var_names {
            if let Some(q) = local_bindings.get(name) {
                vars.push(q.clone());
            } else {
                self.error = Some(format!("Unknown variable '{}'", name));
                return;
            }
        }

        match expr.eval(&vars) {
            Ok(q) => {
                if let Some(err) = q.error {
                    self.error = Some(format!("Dimension error: {}", err));
                } else {
                    self.result = Some(q);
                }
            }
            Err(e) => {
                self.error = Some(format!("Eval error: {}", e));
            }
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.label("Name:");
            if ui
                .add(egui::TextEdit::singleline(&mut self.label).desired_width(70.0))
                .changed()
            {
                changed = true;
            }
            ui.label(":=");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.input)
                        .desired_width(f32::INFINITY)
                        .hint_text("e.g. 0..10, deriv(x^2, x) or integ(x^2, x, 0, 3)"),
                )
                .changed()
            {
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("=");
            if let Some(r) = &self.range_result {
                ui.monospace(format!("{}", r));
            } else if let Some(q) = &self.result {
                ui.monospace(format!("{}", q));
            } else if let Some(err) = &self.error {
                ui.colored_label(egui::Color32::RED, err);
            } else {
                ui.weak("(empty)");
            }
        });

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantity::{Dim, Quantity};

    fn h(pairs: &[(&str, Quantity)]) -> HashMap<String, Quantity> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn q(v: f64) -> Quantity {
        Quantity::new(v, Dim::ZERO)
    }

    #[test]
    fn simple_arithmetic() {
        let mut e = Expression::new("a", "2 + 3 * 4");
        e.evaluate(&h(&[]));
        assert_eq!(e.result.unwrap().value, 14.0);
        assert!(e.error.is_none());
    }

    #[test]
    fn empty_input_gives_no_result_no_error() {
        let mut e = Expression::new("a", "");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.is_none());
    }

    #[test]
    fn whitespace_only_input_is_treated_as_empty() {
        let mut e = Expression::new("a", "   \t  ");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.is_none());
    }

    #[test]
    fn parse_error_sets_error_not_result() {
        let mut e = Expression::new("a", "2 +");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.as_ref().unwrap().contains("Parse error"));
    }

    #[test]
    fn unknown_variable_sets_eval_error() {
        let mut e = Expression::new("a", "z + 1");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.as_ref().unwrap().contains("Unknown variable"));
    }

    #[test]
    fn bindings_resolve() {
        let mut e = Expression::new("b", "a * 2");
        e.evaluate(&h(&[("a", q(5.0))]));
        assert_eq!(e.result.unwrap().value, 10.0);
        assert!(e.error.is_none());
    }

    #[test]
    fn multiple_bindings_resolve() {
        let mut e = Expression::new("c", "a + b");
        e.evaluate(&h(&[("a", q(3.0)), ("b", q(4.0))]));
        assert_eq!(e.result.unwrap().value, 7.0);
    }

    #[test]
    fn eval_clears_previous_error() {
        let mut e = Expression::new("a", "2 +");
        e.evaluate(&h(&[]));
        assert!(e.error.is_some());
        e.input = "2 + 2".to_owned();
        e.evaluate(&h(&[]));
        assert_eq!(e.result.unwrap().value, 4.0);
        assert!(e.error.is_none());
    }

    #[test]
    fn eval_clears_previous_result() {
        let mut e = Expression::new("a", "1 + 1");
        e.evaluate(&h(&[]));
        assert_eq!(e.result.as_ref().unwrap().value, 2.0);
        e.input = "bad +".to_owned();
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.is_some());
    }

    #[test]
    fn unit_arithmetic() {
        let mut e = Expression::new("v", "5 m / (2 s)");
        e.evaluate(&h(&[]));
        let res = e.result.unwrap();
        assert_eq!(res.value, 2.5);
        assert_eq!(res.dim, Dim::LENGTH / Dim::TIME);
    }

    #[test]
    fn dimension_error() {
        let mut e = Expression::new("bad", "2 + 3 m");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.unwrap().contains("Dimension mismatch"));
    }

    #[test]
    fn sin_function() {
        let mut e = Expression::new("v", "sin(pi / 2)");
        e.evaluate(&h(&[]));
        assert_eq!(e.result.unwrap().value, 1.0);
        assert!(e.error.is_none());
    }

    #[test]
    fn test_derivative_numerical() {
        let mut e = Expression::new("d", "deriv(x^2, x)");
        e.evaluate(&h(&[]));
        assert!((e.result.unwrap().value - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_integral_numerical() {
        let mut e = Expression::new("i", "integ(x^2, x, 0, 3)");
        e.evaluate(&h(&[]));
        assert!((e.result.unwrap().value - 9.0).abs() < 1e-6);
    }

    #[test]
    fn invalid_label_blocks_result_and_sets_error() {
        for label in ["my var", "class", "2x", "a-b", "x'; import os; #", "np"] {
            let mut e = Expression::new(label, "2 + 2");
            e.evaluate(&h(&[]));
            assert!(e.result.is_none(), "label {label:?} produced a result");
            assert!(e.error.as_ref().unwrap().contains("Invalid label"));
        }
    }

    #[test]
    fn fixing_label_clears_error_and_evaluates() {
        let mut e = Expression::new("bad name", "2 + 2");
        e.evaluate(&h(&[]));
        assert!(e.error.is_some());
        e.label = "good_name".to_owned();
        e.evaluate(&h(&[]));
        assert_eq!(e.result.unwrap().value, 4.0);
        assert!(e.error.is_none());
    }

    #[test]
    fn label_is_validated_after_trimming() {
        let mut e = Expression::new("  a  ", "2 + 2");
        e.evaluate(&h(&[]));
        assert!(e.error.is_none());
        assert_eq!(e.result.unwrap().value, 4.0);
    }

    #[test]
    fn invalid_label_errors_even_on_empty_input() {
        let mut e = Expression::new("class", "");
        e.evaluate(&h(&[]));
        assert!(e.error.is_some());
    }

    // ---- Step 7: non-finite calculus surfaces a proper error ----

    #[test]
    fn nonfinite_deriv_shows_error_not_unknown_variable() {
        let mut e = Expression::new("d", "deriv(1/x, x)");
        e.evaluate(&h(&[("x", q(0.0))]));
        assert!(e.result.is_none());
        let err = e.error.as_ref().unwrap();
        assert!(err.contains("non-finite"), "got: {err}");
        assert!(!err.contains("Unknown variable"), "got: {err}");
    }

    #[test]
    fn nonfinite_integ_shows_error() {
        let mut e = Expression::new("i", "integ(1/x, x, -1, 1)");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.as_ref().unwrap().contains("non-finite"));
    }

    #[test]
    fn fixing_singular_input_clears_error() {
        let mut e = Expression::new("d", "deriv(1/x, x)");
        e.evaluate(&h(&[("x", q(0.0))]));
        assert!(e.error.is_some());
        e.input = "deriv(x^2, x)".to_owned();
        e.evaluate(&h(&[("x", q(0.0))]));
        assert!(e.error.is_none());
        assert!((e.result.unwrap().value - 0.0).abs() < 1e-6);
    }

    // ---- Step 13a: range literals ----

    #[test]
    fn range_literal_sets_range_result_not_scalar() {
        let mut e = Expression::new("i", "0..10");
        e.evaluate(&h(&[]));
        assert!(e.result.is_none());
        assert!(e.error.is_none());
        let r = e.range_result.as_ref().unwrap();
        assert_eq!(r.count(), 11);
        assert_eq!(r.points(), (0..=10).map(|v| v as f64).collect::<Vec<_>>());
    }

    #[test]
    fn range_with_explicit_step() {
        let mut e = Expression::new("t", "0, 0.1..1");
        e.evaluate(&h(&[]));
        let r = e.range_result.as_ref().unwrap();
        assert_eq!(r.count(), 11);
        assert!((r.points()[10] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn range_bounds_resolve_bindings() {
        let mut e = Expression::new("i", "0..n");
        e.evaluate(&h(&[("n", q(5.0))]));
        assert_eq!(e.range_result.as_ref().unwrap().count(), 6);
    }

    #[test]
    fn range_errors_are_reported() {
        for (input, msg) in [
            ("0, 0..5", "non-zero"),
            ("0, 2..-5", "does not reach"),
            ("0 m..10 s", "matching dimensions"),
            ("0..", "invalid range bound"),
        ] {
            let mut e = Expression::new("i", input);
            e.evaluate(&h(&[]));
            assert!(e.range_result.is_none(), "{input}");
            assert!(
                e.error.as_ref().unwrap().contains(msg),
                "{input}: {:?}",
                e.error
            );
        }
    }

    #[test]
    fn switching_input_clears_range_result() {
        let mut e = Expression::new("i", "0..10");
        e.evaluate(&h(&[]));
        assert!(e.range_result.is_some());
        e.input = "5".to_owned();
        e.evaluate(&h(&[]));
        assert!(e.range_result.is_none());
        assert_eq!(e.result.unwrap().value, 5.0);
    }
}
