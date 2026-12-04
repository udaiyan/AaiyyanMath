use crate::expression::Expression;
use crate::plot::PlotPane;
use crate::region::Region;
use crate::value::{scalar_projection, Value};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize)]
pub struct Worksheet {
    pub name: String,
    pub regions: Vec<Region>,
    #[serde(skip)]
    pub bindings: HashMap<String, Value>,
}

impl Worksheet {
    pub fn new(name: &str) -> Self {
        let mut ws = Self {
            name: name.to_string(),
            regions: vec![
                Region::Text(
                    "Welcome to AaiyyanMath.\nThis is a Text Region. You can write notes here."
                        .to_string(),
                ),
                Region::Math(Expression::new("a", "2 + 3 * 4")),
                Region::Math(Expression::new("b", "a * 2 m")),
                Region::Plot(PlotPane::default()),
            ],
            bindings: HashMap::new(),
        };
        ws.evaluate_all();
        ws
    }

    pub fn evaluate_all(&mut self) {
        self.bindings.clear();
        let mut current_bindings: HashMap<String, Value> = HashMap::new();

        for region in &mut self.regions {
            if let Region::Math(expr) = region {
                // The scalar engine only ever sees scalar bindings; ranges are
                // excluded so they cannot silently coerce (Step 13a).
                let scalars = scalar_projection(&current_bindings);
                expr.evaluate(&scalars);

                // A range variable used in a scalar expression surfaces as
                // "Unknown variable" from the engine; rewrite it to a clear,
                // range-specific message.
                let range_err = expr.error.as_ref().and_then(|err| {
                    unknown_var_name(err)
                        .filter(|name| current_bindings.get(name).is_some_and(Value::is_range))
                        .map(|name| {
                            format!(
                                "range variable '{name}' cannot be used in a scalar expression (element-wise operations arrive with vectors)"
                            )
                        })
                });
                if let Some(e) = range_err {
                    expr.error = Some(e);
                }

                let name = expr.label.trim().to_owned();
                if !name.is_empty() && crate::label::is_valid_label(&name) {
                    if let Some(r) = &expr.range_result {
                        current_bindings.insert(name, Value::Range(r.clone()));
                    } else if let Some(q) = &expr.result {
                        current_bindings.insert(name, Value::Scalar(q.clone()));
                    }
                }
            }
        }

        self.bindings = current_bindings;
    }

    pub fn render(&mut self, ui: &mut egui::Ui) {
        let mut any_changed = false;
        let mut remove_idx = None;
        let mut move_up_idx = None;
        let mut move_down_idx = None;

        let len = self.regions.len();
        let plot_bindings = scalar_projection(&self.bindings);

        for (i, region) in self.regions.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.strong(format!("Region {}", i + 1));
                if ui.button("⬆").clicked() && i > 0 {
                    move_up_idx = Some(i);
                }
                if ui.button("⬇").clicked() && i < len - 1 {
                    move_down_idx = Some(i);
                }
                if ui.button("❌ Remove").clicked() {
                    remove_idx = Some(i);
                }
            });

            match region {
                Region::Text(txt) => {
                    ui.add(
                        egui::TextEdit::multiline(txt)
                            .desired_width(f32::INFINITY)
                            .hint_text("Type your notes here..."),
                    );
                }
                Region::Math(expr) => {
                    if expr.render(ui) {
                        any_changed = true;
                    }
                }
                Region::Plot(plot) => {
                    plot.render(ui, &plot_bindings);
                }
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);
        }

        if let Some(idx) = remove_idx {
            self.regions.remove(idx);
            any_changed = true;
        }
        if let Some(idx) = move_up_idx {
            self.regions.swap(idx, idx - 1);
            any_changed = true;
        }
        if let Some(idx) = move_down_idx {
            self.regions.swap(idx, idx + 1);
            any_changed = true;
        }

        ui.horizontal(|ui| {
            if ui.button("➕ Add Math").clicked() {
                let new_label = format!("v{}", len + 1);
                self.regions
                    .push(Region::Math(Expression::new(&new_label, "")));
                any_changed = true;
            }
            if ui.button("➕ Add Text").clicked() {
                self.regions.push(Region::Text(String::new()));
                any_changed = true;
            }
            if ui.button("➕ Add Plot").clicked() {
                self.regions.push(Region::Plot(PlotPane::default()));
            }
        });

        if any_changed {
            self.evaluate_all();
        }

        ui.add_space(10.0);
        ui.separator();
        ui.heading("Bindings");

        if self.bindings.is_empty() {
            ui.weak("(none)");
        } else {
            let mut names: Vec<_> = self.bindings.keys().cloned().collect();
            names.sort();
            for name in names {
                let q = &self.bindings[&name];
                ui.monospace(format!("{} = {}", name, q));
            }
        }
    }
}

/// Extract `X` from an engine error of the exact form `Unknown variable 'X'`.
fn unknown_var_name(err: &str) -> Option<String> {
    let prefix = "Unknown variable '";
    if err.starts_with(prefix) && err.ends_with('\'') {
        Some(err[prefix.len()..err.len() - 1].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantity::Dim;

    fn get_math_mut(ws: &mut Worksheet, index: usize) -> &mut Expression {
        match &mut ws.regions[index] {
            Region::Math(e) => e,
            _ => panic!("Not a math region"),
        }
    }

    #[test]
    fn default_state_binds_a_and_b() {
        let mut ws = Worksheet::new("Test");
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("a").unwrap().value, 14.0);
        assert_eq!(ws.bindings.get("b").unwrap().value, 28.0);
        assert_eq!(ws.bindings.get("b").unwrap().dim, Dim::LENGTH);
    }

    #[test]
    fn expression_chain_updates() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 1).input = "5 m".to_owned();
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("a").unwrap().value, 5.0);
        assert_eq!(ws.bindings.get("b").unwrap().value, 10.0);
        assert_eq!(ws.bindings.get("b").unwrap().dim, Dim::LENGTH * Dim::LENGTH);
    }

    #[test]
    fn failure_in_pane1_breaks_pane2() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 1).input = "2 +".to_owned();
        ws.evaluate_all();
        assert!(!ws.bindings.contains_key("a"));
        assert!(!ws.bindings.contains_key("b"));
        if let Region::Math(e) = &ws.regions[2] {
            assert!(e.error.is_some());
        }
    }

    #[test]
    fn empty_label_skips_binding() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 1).label = String::new();
        ws.evaluate_all();
        assert!(!ws.bindings.contains_key("a"));
        assert!(get_math_mut(&mut ws, 1).result.is_some());
        if let Region::Math(e) = &ws.regions[2] {
            assert!(e.error.is_some());
        }
    }

    #[test]
    fn stale_bindings_cleared_between_runs() {
        let mut ws = Worksheet::new("Test");
        ws.evaluate_all();
        assert!(ws.bindings.contains_key("a"));
        get_math_mut(&mut ws, 1).input = "bad +".to_owned();
        ws.evaluate_all();
        assert!(!ws.bindings.contains_key("a"));
    }

    #[test]
    fn later_pane_with_same_name_overwrites() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 2).label = "a".to_owned();
        get_math_mut(&mut ws, 2).input = "100".to_owned();
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("a").unwrap().value, 100.0);
        assert!(!ws.bindings.contains_key("b"));
    }

    #[test]
    fn can_add_and_remove_regions() {
        let mut ws = Worksheet::new("Test");
        let initial_len = ws.regions.len();

        ws.regions.push(Region::Math(Expression::new("c", "b * 2")));
        ws.evaluate_all();
        assert_eq!(ws.regions.len(), initial_len + 1);
        assert_eq!(ws.bindings.get("c").unwrap().value, 56.0);

        ws.regions.remove(0);
        ws.evaluate_all();
        assert_eq!(ws.regions.len(), initial_len);
    }

    #[test]
    fn invalid_label_is_not_bound_and_breaks_downstream() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 1).label = "bad name".to_owned();
        ws.evaluate_all();
        assert!(!ws.bindings.contains_key("bad name"));
        assert!(!ws.bindings.contains_key("a"));
        if let Region::Math(e) = &ws.regions[2] {
            assert!(e.error.as_ref().unwrap().contains("Unknown variable"));
        }
    }

    #[test]
    fn invalid_label_does_not_poison_other_bindings() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![
            Region::Math(Expression::new("ok", "7")),
            Region::Math(Expression::new("class", "8")),
            Region::Math(Expression::new("c", "ok * 2")),
        ];
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("ok").unwrap().value, 7.0);
        assert_eq!(ws.bindings.get("c").unwrap().value, 14.0);
        assert!(!ws.bindings.contains_key("class"));
    }

    #[test]
    fn trimmed_label_binds_under_trimmed_name() {
        let mut ws = Worksheet::new("Test");
        get_math_mut(&mut ws, 1).label = "  a  ".to_owned();
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("a").unwrap().value, 14.0);
        assert_eq!(ws.bindings.get("b").unwrap().value, 28.0);
    }

    // ---- Step 7: a non-finite calculus region breaks the chain below it ----

    #[test]
    fn nonfinite_calculus_breaks_chain() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![
            Region::Math(Expression::new("x", "0")),
            Region::Math(Expression::new("d", "deriv(1/x, x)")),
            Region::Math(Expression::new("e", "d * 2")),
        ];
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("x").unwrap().value, 0.0);
        assert!(!ws.bindings.contains_key("d"));
        assert!(!ws.bindings.contains_key("e"));
        assert!(get_math_mut(&mut ws, 1)
            .error
            .as_ref()
            .unwrap()
            .contains("non-finite"));
        assert!(get_math_mut(&mut ws, 2)
            .error
            .as_ref()
            .unwrap()
            .contains("Unknown variable"));
    }

    // ---- Step 13a: range bindings ----

    #[test]
    fn range_variable_binds_as_range() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![Region::Math(Expression::new("i", "0..10"))];
        ws.evaluate_all();
        let v = ws.bindings.get("i").unwrap();
        assert!(v.is_range());
        assert!(v.as_scalar().is_none());
        assert_eq!(v.as_range().unwrap().count(), 11);
    }

    #[test]
    fn range_in_scalar_expression_gives_clear_error() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![
            Region::Math(Expression::new("i", "0..10")),
            Region::Math(Expression::new("b", "i + 1")),
        ];
        ws.evaluate_all();
        assert!(!ws.bindings.contains_key("b"));
        if let Region::Math(e) = &ws.regions[1] {
            let err = e.error.as_ref().unwrap();
            assert!(err.contains("range variable 'i'"), "got: {err}");
        }
    }

    #[test]
    fn scalar_bindings_still_work_alongside_ranges() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![
            Region::Math(Expression::new("n", "5")),
            Region::Math(Expression::new("i", "0..n")),
            Region::Math(Expression::new("a", "2 + 3")),
        ];
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("a").unwrap().value, 5.0);
        assert_eq!(ws.bindings.get("i").unwrap().as_range().unwrap().count(), 6);
    }

    #[test]
    fn range_display_is_compact() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![Region::Math(Expression::new("i", "0..10"))];
        ws.evaluate_all();
        assert_eq!(
            ws.bindings.get("i").unwrap().to_string(),
            "0..10 (11 values)"
        );
    }

    #[test]
    fn range_input_round_trips_through_serde() {
        let mut ws = Worksheet::new("Test");
        ws.regions = vec![Region::Math(Expression::new("i", "0, 0.5..2"))];
        let json = serde_json::to_string(&ws).unwrap();
        let mut loaded: Worksheet = serde_json::from_str(&json).unwrap();
        loaded.evaluate_all();
        assert_eq!(
            loaded
                .bindings
                .get("i")
                .unwrap()
                .as_range()
                .unwrap()
                .count(),
            5
        );
    }
}
