//! Golden-file codegen snapshots (Step 12) — a regression safety net, NOT a
//! behavior change. Each representative worksheet is fed to `generate_python`
//! and the exact script is compared against a committed `tests/golden/*.py`.
//! Any future codegen change therefore surfaces as a reviewable diff before it
//! can silently alter generated output (important before the range / vector /
//! matrix structural work in Steps 13-15).
//!
//! Line endings are normalized on BOTH sides (CRLF and lone CR become LF) so a
//! Windows checkout with `core.autocrlf` cannot cause a false mismatch.
//!
//! Normal `cargo test` is strictly READ-ONLY. A golden that has not been
//! captured yet is skipped with a note (same philosophy as the gated runner
//! tests). The ONLY time this harness writes into the repo is the explicit,
//! ignored capture test: `cargo test regen_goldens -- --ignored --nocapture`.
//! After capturing, review `tests/golden/*.py`, run `cargo test` again to
//! confirm the snapshots pass, and commit them. To accept an INTENTIONAL codegen
//! change later, re-run the capture command and commit the updated diff.

use crate::expression::Expression;
use crate::plot::PlotPane;
use crate::python::generate_python;
use crate::region::Region;
use crate::worksheet::Worksheet;

const NAMES: &[&str] = &[
    "units_scientific",
    "calculus_scalar",
    "variadic_functions",
    "root_and_plots",
    "text_invalid_unnamed",
    "ranges_plots",
];

fn math_region(label: &str, input: &str) -> Region {
    Region::Math(Expression::new(label, input))
}

fn plot_region(var: &str, expr: &str, x_min: f64, x_max: f64, samples: usize) -> Region {
    let mut p = PlotPane::default();
    p.var = var.to_owned();
    p.expr = expr.to_owned();
    p.x_min = x_min;
    p.x_max = x_max;
    p.samples = samples;
    Region::Plot(p)
}

fn ws(name: &str, regions: Vec<Region>) -> Worksheet {
    let mut w = Worksheet::new(name);
    w.regions = regions;
    w
}

fn build(name: &str) -> Worksheet {
    match name {
        "units_scientific" => ws(
            "Units",
            vec![
                math_region("v", "5 m / 2 s"),
                math_region("r", "6 V / 2 A"),
                math_region("energy", "100 W * 60 s"),
                math_region("force", "2 kN + 3 N"),
                math_region("h", "6.626e-34"),
                math_region("c", "3e8 m / s"),
                math_region("gap", "2e-3 m"),
                math_region("freq", "1 / 2 s"),
            ],
        ),
        "calculus_scalar" => ws(
            "Calculus",
            vec![
                math_region("x", "3"),
                math_region("d", "deriv(x^2, x)"),
                math_region("ds", "deriv(sin(x), x)"),
                math_region("i", "integ(x^2, x, 0, 3)"),
                math_region("ic", "integ(cos(x), x, 0, 1)"),
                math_region("nested", "2 deriv(x^2, x)"),
            ],
        ),
        "variadic_functions" => ws(
            "Variadic",
            vec![
                math_region("m1", "min(3, 1, 2)"),
                math_region("m2", "max(2 m, 3 m, 1 m)"),
                math_region("m3", "min(5, max(2,3,4), 1)"),
                math_region("ang", "atan2(1, 1)"),
                math_region("rem", "mod(-7, 3)"),
                math_region("fact", "factorial(5)"),
                math_region("sq", "2^0.5"),
                math_region("cube", "8^(1/3)"),
            ],
        ),
        "root_and_plots" => ws(
            "RootPlots",
            vec![
                math_region("sol", "root(x^2 - 4, x, 1)"),
                plot_region("x", "sin(x)", 0.0, 10.0, 50),
                plot_region("x", "integ(t^2, t, 0, x)", 0.0, 3.0, 7),
                plot_region("t", "root(x^2 - t, x, 1)", 0.0, 9.0, 5),
                plot_region("x", "deriv(1/x, x)", -1.0, 1.0, 5),
            ],
        ),
        "text_invalid_unnamed" => ws(
            "TextInvalid",
            vec![
                Region::Text("Hello World".to_string()),
                Region::Text("line one\nline two".to_string()),
                math_region("my var", "2 + 2"),
                math_region("class", "1"),
                math_region("np", "1"),
                math_region("", "3 + 4"),
                math_region("ok", "5 m"),
                math_region("empty", ""),
                plot_region("x y", "x^2", 0.0, 1.0, 3),
                plot_region("x", "", 0.0, 1.0, 3),
            ],
        ),
        "ranges_plots" => ws(
            "Ranges",
            vec![
                math_region("i", "0..10"),
                math_region("t", "0, 0.1..1"),
                math_region("d", "5..1"),
                math_region("len", "0 m..2 m"),
                plot_region("i", "i^2", 0.0, 10.0, 50),
                plot_region("t", "sin(t)", 0.0, 1.0, 20),
            ],
        ),
        _ => panic!("unknown golden case: {name}"),
    }
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn golden_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(format!("{name}.py"))
}

fn check_golden(name: &str, worksheet: &Worksheet) {
    let actual = normalize(&generate_python(worksheet));
    let path = golden_path(name);
    let expected = match std::fs::read_to_string(&path) {
        Ok(s) => normalize(&s),
        Err(_) => {
            eprintln!(
                "skipping golden {name}: not captured yet — run `cargo test regen_goldens -- --ignored --nocapture` to create tests/golden/{name}.py"
            );
            return;
        }
    };
    assert_eq!(
        actual, expected,
        "codegen drift for {name}: review tests/golden/{name}.py; if intentional, regenerate with `cargo test regen_goldens -- --ignored --nocapture` and commit the updated golden"
    );
}

#[test]
fn golden_units_scientific() {
    check_golden("units_scientific", &build("units_scientific"));
}

#[test]
fn golden_calculus_scalar() {
    check_golden("calculus_scalar", &build("calculus_scalar"));
}

#[test]
fn golden_variadic_functions() {
    check_golden("variadic_functions", &build("variadic_functions"));
}

#[test]
fn golden_root_and_plots() {
    check_golden("root_and_plots", &build("root_and_plots"));
}

#[test]
fn golden_text_invalid_unnamed() {
    check_golden("text_invalid_unnamed", &build("text_invalid_unnamed"));
}

#[test]
fn golden_ranges_plots() {
    check_golden("ranges_plots", &build("ranges_plots"));
}

#[test]
fn empty_worksheet_generates_only_the_header() {
    // Worksheet::new seeds welcome/default regions, so clear them to get a
    // genuinely empty worksheet.
    let mut w = Worksheet::new("Empty");
    w.regions.clear();
    let code = generate_python(&w);
    assert!(code.contains("import numpy as np"));
    assert!(code.contains("matplotlib.use(\"Agg\")"));
    assert!(!code.contains("# Math Region"));
    assert!(!code.contains("# Plot Region"));
    assert!(!code.contains("# Skipped"));
    assert!(!code.contains("plt.savefig"));
}

#[test]
fn codegen_is_deterministic() {
    for &name in NAMES {
        let w = build(name);
        assert_eq!(
            generate_python(&w),
            generate_python(&w),
            "nondeterministic codegen for {name}"
        );
    }
}

#[test]
fn normalize_collapses_line_endings() {
    assert_eq!(normalize("a\r\nb\rc\n"), "a\nb\nc\n");
    assert_eq!(normalize("plain\n"), "plain\n");
}

/// Explicit, opt-in capture of every golden. Ignored by default so a normal
/// `cargo test` never writes into the repo. Run:
///   cargo test regen_goldens -- --ignored --nocapture
#[test]
#[ignore = "capture goldens; run explicitly with --ignored"]
fn regen_goldens() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden");
    std::fs::create_dir_all(&dir).unwrap();
    for &name in NAMES {
        let code = normalize(&generate_python(&build(name)));
        let path = dir.join(format!("{name}.py"));
        std::fs::write(&path, code).unwrap();
        eprintln!("wrote {}", path.display());
    }
}
