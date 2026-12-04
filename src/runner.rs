use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::python::generate_python;
use crate::worksheet::Worksheet;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub struct RunOutcome {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub duration: Duration,
    pub plot_dir: PathBuf,
    /// Spawn failure, timeout, or cancellation (as opposed to a Python traceback).
    pub problem: Option<String>,
}

pub struct PythonRunner {
    rx: Option<Receiver<RunOutcome>>,
    cancel_flag: Option<Arc<AtomicBool>>,
    pub running: bool,
    pub last: Option<RunOutcome>,
    /// How long a run may take before it is killed.
    pub timeout: Duration,
}

impl Default for PythonRunner {
    fn default() -> Self {
        Self {
            rx: None,
            cancel_flag: None,
            running: false,
            last: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

impl PythonRunner {
    /// Snapshot the worksheet to a script and execute it on a background thread.
    /// A non-empty `interpreter` overrides Python auto-detection.
    pub fn start(&mut self, ws: &Worksheet, interpreter: &str) {
        if self.running {
            return;
        }

        // Previous run's files are no longer needed (textures are already loaded).
        if let Some(prev) = &self.last {
            let _ = fs::remove_dir_all(&prev.plot_dir);
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aaiyyanmath_run_{nanos}"));

        if let Err(e) = fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join("script.py"), generate_python(ws)))
        {
            self.last = Some(failed(dir, format!("Cannot write script: {e}")));
            return;
        }
        let script = dir.join("script.py");

        let python = match resolve_interpreter(interpreter) {
            Some(p) => p,
            None => {
                self.last = Some(failed(
                    dir,
                    "Python not found. Install Python 3, then: pip install numpy pint matplotlib"
                        .into(),
                ));
                return;
            }
        };

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.rx = Some(rx);
        self.cancel_flag = Some(cancel.clone());
        self.running = true;
        let timeout = self.timeout;

        thread::spawn(move || {
            let outcome = run_script(&script, &dir, &cancel, timeout, &python);
            let _ = tx.send(outcome);
        });
    }

    pub fn cancel(&self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Poll from the UI thread. Returns true when a new outcome has arrived.
    pub fn poll(&mut self) -> bool {
        if let Some(rx) = &self.rx {
            if let Ok(outcome) = rx.try_recv() {
                self.last = Some(outcome);
                self.running = false;
                self.rx = None;
                self.cancel_flag = None;
                return true;
            }
        }
        false
    }
}

fn failed(dir: PathBuf, msg: String) -> RunOutcome {
    RunOutcome {
        stdout: String::new(),
        stderr: String::new(),
        success: false,
        exit_code: None,
        duration: Duration::ZERO,
        plot_dir: dir,
        problem: Some(msg),
    }
}

fn find_python() -> Option<&'static str> {
    let candidates: &[&str] = if cfg!(windows) {
        &["python", "py"]
    } else {
        &["python3", "python"]
    };
    for c in candidates {
        if let Ok(out) = Command::new(c)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
        {
            if out.status.success() {
                return Some(c);
            }
        }
    }
    None
}

/// A trimmed, non-empty override wins; otherwise auto-detect Python.
fn resolve_interpreter(override_path: &str) -> Option<String> {
    let trimmed = override_path.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }
    find_python().map(|s| s.to_string())
}

/// Suggest an install command when stderr shows a missing Python package.
/// Requires both "ModuleNotFoundError" and a quoted "No module named 'X'"
/// (single or double quotes); reports the top-level package.
pub fn missing_module_hint(stderr: &str) -> Option<String> {
    if !stderr.contains("ModuleNotFoundError") {
        return None;
    }
    const MARKER: &str = "No module named ";
    let after = &stderr[stderr.find(MARKER)? + MARKER.len()..];
    let quote = after.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let close = after[1..].find(quote)?;
    let module = &after[1..1 + close];
    if module.is_empty() {
        return None;
    }
    let top = module.split('.').next().unwrap_or(module);
    Some(format!(
        "Missing Python package '{top}'. Install the worksheet dependencies: pip install numpy pint matplotlib"
    ))
}

fn run_script(
    script: &Path,
    dir: &Path,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
    interpreter: &str,
) -> RunOutcome {
    let start = Instant::now();
    let mut outcome = failed(dir.to_path_buf(), String::new());
    outcome.problem = None;

    let mut child = match Command::new(interpreter)
        .arg("-u") // unbuffered output
        .arg("-X")
        .arg("utf8") // avoid Windows cp1252 encoding errors on pint output
        .arg(script)
        .current_dir(dir) // relative savefig paths land in the run dir
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            outcome.problem = Some(format!("Failed to start {interpreter}: {e}"));
            outcome.duration = start.elapsed();
            return outcome;
        }
    };

    // Drain both pipes on separate threads so a chatty script can't deadlock
    // by filling the OS pipe buffer while we wait.
    let mut stdout_pipe = child.stdout.take().expect("piped stdout");
    let mut stderr_pipe = child.stderr.take().expect("piped stderr");
    let t_out = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let t_err = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if cancel.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    outcome.problem = Some("Cancelled".into());
                    break None;
                }
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    outcome.problem = Some(format!("Timed out after {timeout:?}"));
                    break None;
                }
                thread::sleep(Duration::from_millis(30));
            }
            Err(e) => {
                outcome.problem = Some(format!("Wait failed: {e}"));
                break None;
            }
        }
    };

    outcome.stdout = String::from_utf8_lossy(&t_out.join().unwrap_or_default()).into_owned();
    outcome.stderr = String::from_utf8_lossy(&t_err.join().unwrap_or_default()).into_owned();
    if let Some(status) = status {
        outcome.exit_code = status.code();
        outcome.success = status.success() && outcome.problem.is_none();
    }
    outcome.duration = start.elapsed();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::Expression;
    use crate::region::Region;
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    /// Unique run dir under the OS temp dir — never the repo cwd.
    fn test_dir(tag: &str) -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "aaiyyanmath_runner_test_{}_{}_{}",
            tag,
            std::process::id(),
            seq
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_script(dir: &Path, code: &str) -> PathBuf {
        let script = dir.join("script.py");
        fs::write(&script, code).unwrap();
        script
    }

    fn no_cancel() -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(false))
    }

    fn problem(outcome: &RunOutcome) -> &str {
        outcome.problem.as_deref().unwrap_or("")
    }

    /// The full worksheet pipeline needs the generated script's imports.
    fn has_worksheet_deps(py: &str) -> bool {
        Command::new(py)
            .arg("-c")
            .arg("import numpy, pint, matplotlib")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn wait_for_finish(runner: &mut PythonRunner) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if runner.poll() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("runner did not finish within 60 s");
    }

    // ---- pure / ungated tests ----

    #[test]
    fn default_runner_has_30s_timeout() {
        let runner = PythonRunner::default();
        assert_eq!(runner.timeout, Duration::from_secs(30));
        assert!(!runner.running);
        assert!(runner.last.is_none());
    }

    #[test]
    fn resolve_interpreter_trims_and_prefers_override() {
        assert_eq!(
            resolve_interpreter("  /custom/python  ").as_deref(),
            Some("/custom/python")
        );
        assert_eq!(
            resolve_interpreter("my_python").as_deref(),
            Some("my_python")
        );
    }

    #[test]
    fn resolve_interpreter_blank_falls_back_to_auto() {
        let auto = find_python().map(|s| s.to_string());
        assert_eq!(resolve_interpreter(""), auto);
        assert_eq!(resolve_interpreter("   \t "), auto);
    }

    #[test]
    fn bogus_interpreter_reports_failed_to_start() {
        let dir = test_dir("bogus");
        let script = write_script(&dir, "print('hi')\n");
        let outcome = run_script(
            &script,
            &dir,
            &no_cancel(),
            Duration::from_secs(10),
            "aaiyyanmath_no_such_python_xyz",
        );
        assert!(!outcome.success);
        assert!(
            problem(&outcome).contains("Failed to start"),
            "got: {:?}",
            outcome.problem
        );
        assert!(outcome.stdout.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hint_single_quotes() {
        let hint =
            missing_module_hint("ModuleNotFoundError: No module named 'numpy'").expect("hint");
        assert!(hint.contains("numpy"));
        assert!(hint.contains("pip install numpy pint matplotlib"));
    }

    #[test]
    fn hint_double_quotes() {
        let hint =
            missing_module_hint("ModuleNotFoundError: No module named \"pint\"").expect("hint");
        assert!(hint.contains("pint"));
        assert!(hint.contains("pip install numpy pint matplotlib"));
    }

    #[test]
    fn hint_dotted_module_reports_top_level() {
        let hint = missing_module_hint("ModuleNotFoundError: No module named 'matplotlib.pyplot'")
            .expect("hint");
        assert!(hint.contains("'matplotlib'"));
        assert!(!hint.contains("matplotlib.pyplot"));
    }

    #[test]
    fn hint_full_traceback() {
        let stderr = "Traceback (most recent call last):\n  File \"script.py\", line 3, in <module>\n    import numpy\nModuleNotFoundError: No module named 'numpy'\n";
        let hint = missing_module_hint(stderr).expect("hint");
        assert!(hint.contains("numpy"));
        assert!(hint.contains("pip install numpy pint matplotlib"));
    }

    #[test]
    fn hint_requires_modulenotfounderror() {
        assert!(missing_module_hint("ImportError: No module named 'numpy'").is_none());
        assert!(missing_module_hint("No module named 'numpy'").is_none());
    }

    #[test]
    fn hint_requires_quoted_marker() {
        assert!(missing_module_hint("ModuleNotFoundError: something else").is_none());
        assert!(missing_module_hint("ModuleNotFoundError: No module named numpy").is_none());
    }

    #[test]
    fn hint_empty_module_is_ignored() {
        assert!(missing_module_hint("ModuleNotFoundError: No module named ''").is_none());
    }

    #[test]
    fn hint_unterminated_quote_is_ignored() {
        assert!(missing_module_hint("ModuleNotFoundError: No module named 'numpy").is_none());
    }

    #[test]
    fn hint_empty_and_unrelated_stderr() {
        assert!(missing_module_hint("").is_none());
        assert!(missing_module_hint("SyntaxError: invalid syntax").is_none());
        assert!(missing_module_hint("a = 4\n").is_none());
    }

    // ---- subprocess tests (skip with a note when Python is absent) ----

    #[test]
    fn stdout_and_exit_zero_captured() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        let dir = test_dir("stdout");
        let script = write_script(&dir, "print('hello from python')\n");
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(outcome.success, "problem: {:?}", outcome.problem);
        assert_eq!(outcome.exit_code, Some(0));
        assert!(outcome.stdout.contains("hello from python"));
        assert!(outcome.stderr.is_empty());
        assert!(outcome.problem.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nonzero_exit_and_stderr_captured() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        let dir = test_dir("exit3");
        // NOTE: 'boom\\n' — the doubled backslash is required so the generated
        // Python source contains the escape \n INSIDE its string literal. A
        // single \n here would emit a raw newline and break the Python string.
        let script = write_script(
            &dir,
            "import sys\nsys.stderr.write('boom\\n')\nsys.exit(3)\n",
        );
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(!outcome.success);
        assert_eq!(outcome.exit_code, Some(3));
        assert!(outcome.stderr.contains("boom"));
        assert!(
            outcome.problem.is_none(),
            "a Python traceback is not a runner problem"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_module_stderr_produces_hint() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        let dir = test_dir("missing_mod");
        let script = write_script(&dir, "import aaiyyanmath_definitely_not_installed_xyz\n");
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(!outcome.success);
        assert!(outcome.stderr.contains("ModuleNotFoundError"));
        let hint = missing_module_hint(&outcome.stderr).expect("hint from real stderr");
        assert!(hint.contains("aaiyyanmath_definitely_not_installed_xyz"));
        assert!(hint.contains("pip install numpy pint matplotlib"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_timeout_kills_runaway_script() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        let dir = test_dir("timeout");
        let script = write_script(&dir, "while True:\n    pass\n");
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_millis(300), py);
        assert!(!outcome.success);
        assert!(
            problem(&outcome).contains("Timed out"),
            "got: {:?}",
            outcome.problem
        );
        assert!(outcome.duration < Duration::from_secs(10));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_flag_stops_script() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        let dir = test_dir("cancel");
        let script = write_script(&dir, "import time\nwhile True:\n    time.sleep(0.05)\n");
        let cancel = no_cancel();
        let flag = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let outcome = run_script(&script, &dir, &cancel, Duration::from_secs(30), py);
        assert!(!outcome.success);
        assert!(
            problem(&outcome).contains("Cancelled"),
            "got: {:?}",
            outcome.problem
        );
        assert!(outcome.duration < Duration::from_secs(10));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_poll_pipeline() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }

        let mut ws = Worksheet::new("Pipeline");
        ws.regions = vec![Region::Math(Expression::new("a", "2 + 2"))];
        ws.evaluate_all();

        // Run 1: auto-detection (empty override).
        let mut runner = PythonRunner::default();
        runner.start(&ws, "");
        assert!(runner.running);
        wait_for_finish(&mut runner);
        let last = runner.last.as_ref().expect("outcome");
        assert!(
            last.success,
            "problem: {:?}\nstderr: {}",
            last.problem, last.stderr
        );
        assert!(last.stdout.contains("a = 4"), "stdout: {}", last.stdout);

        // Run 2: explicit interpreter override through the same pipeline.
        runner.start(&ws, py);
        wait_for_finish(&mut runner);
        let last = runner.last.as_ref().expect("outcome");
        assert!(
            last.success,
            "problem: {:?}\nstderr: {}",
            last.problem, last.stderr
        );
        assert!(last.stdout.contains("a = 4"), "stdout: {}", last.stdout);

        let _ = fs::remove_dir_all(&last.plot_dir);
    }

    // ---- Step 7: cross-engine non-finite calculus (gated on worksheet deps) ----

    #[test]
    fn scalar_nonfinite_deriv_fails_cleanly() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("SingularDeriv");
        ws.regions = vec![
            Region::Math(Expression::new("x", "0")),
            Region::Math(Expression::new("d", "deriv(1/x, x)")),
        ];
        let dir = test_dir("nf_deriv");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(!outcome.success, "stdout: {}", outcome.stdout);
        assert!(
            outcome.stderr.contains("non-finite"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("ValueError"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(outcome.problem.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scalar_nonfinite_integ_fails_cleanly() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("SingularInteg");
        ws.regions = vec![Region::Math(Expression::new("i", "integ(1/x, x, -1, 1)"))];
        let dir = test_dir("nf_integ");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(!outcome.success, "stdout: {}", outcome.stdout);
        assert!(
            outcome.stderr.contains("non-finite"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("ValueError"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(outcome.problem.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plot_one_over_x_keeps_non_finite_and_saves_png() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("PlotInf");
        let mut plot = crate::plot::PlotPane::default();
        plot.var = "x".to_owned();
        plot.expr = "1/x".to_owned();
        plot.x_min = -1.0;
        plot.x_max = 1.0;
        plot.samples = 5;
        ws.regions = vec![Region::Plot(plot)];
        let dir = test_dir("plot_inf");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        // Arrays keep inf; matplotlib skips it; the script still exits 0.
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(dir.join("plot_1.png").exists(), "PNG not saved");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plot_singular_deriv_does_not_crash() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("PlotSingularDeriv");
        let mut plot = crate::plot::PlotPane::default();
        plot.var = "x".to_owned();
        plot.expr = "deriv(1/x, x)".to_owned();
        plot.x_min = -1.0;
        plot.x_max = 1.0;
        plot.samples = 5;
        ws.regions = vec![Region::Plot(plot)];
        let dir = test_dir("plot_sderiv");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        // The array path must NOT raise; a finite spike at the pole is rendered.
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(dir.join("plot_1.png").exists(), "PNG not saved");
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- Step 10: cross-engine root / atan2 / mod / factorial (gated) ----

    #[test]
    fn root_converges_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("RootConverge");
        ws.regions = vec![Region::Math(Expression::new("r", "root(x^2 - 4, x, 1)"))];
        ws.evaluate_all();
        // Rust engine agrees.
        let rb = ws.bindings.get("r").expect("rust root binding");
        assert!((rb.value - 2.0).abs() < 1e-6, "rust: {}", rb.value);
        // Python engine agrees.
        let dir = test_dir("root_ok");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(
            outcome.stdout.contains("r = 2"),
            "stdout: {}",
            outcome.stdout
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn root_nonconvergence_fails_cleanly() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("RootNoConv");
        ws.regions = vec![Region::Math(Expression::new(
            "r",
            "root(x^3 - 2*x + 2, x, 0)",
        ))];
        let dir = test_dir("root_noconv");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(!outcome.success, "stdout: {}", outcome.stdout);
        assert!(
            outcome.stderr.contains("converge"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("ValueError"),
            "stderr: {}",
            outcome.stderr
        );
        assert!(outcome.problem.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scalar_functions_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("ScalarFns");
        ws.regions = vec![
            Region::Math(Expression::new("ang", "atan2(1, 1)")),
            Region::Math(Expression::new("rem", "mod(-7, 3)")),
            Region::Math(Expression::new("fact", "factorial(5)")),
        ];
        ws.evaluate_all();
        assert!(
            (ws.bindings.get("ang").unwrap().value - std::f64::consts::FRAC_PI_4).abs() < 1e-12
        );
        assert_eq!(ws.bindings.get("rem").unwrap().value, 2.0);
        assert_eq!(ws.bindings.get("fact").unwrap().value, 120.0);
        let dir = test_dir("scalar_fns");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(
            outcome.stdout.contains("ang = 0.785398"),
            "stdout: {}",
            outcome.stdout
        );
        assert!(
            outcome.stdout.contains("rem = 2"),
            "stdout: {}",
            outcome.stdout
        );
        assert!(
            outcome.stdout.contains("fact = 120"),
            "stdout: {}",
            outcome.stdout
        );
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- Step 11: cross-engine scientific literals + per-sample integ (gated) ----

    #[test]
    fn scientific_literals_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("SciLiterals");
        ws.regions = vec![
            Region::Math(Expression::new("h", "6.626e-34")),
            Region::Math(Expression::new("c", "3e8 m / s")),
            Region::Math(Expression::new("k", "2e-3 m")),
        ];
        ws.evaluate_all();
        assert_eq!(ws.bindings.get("h").unwrap().value, 6.626e-34);
        assert_eq!(ws.bindings.get("c").unwrap().value, 3e8);
        assert_eq!(ws.bindings.get("k").unwrap().value, 0.002);
        let dir = test_dir("sci_lit");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(
            outcome.stdout.contains("h = 6.626e-34"),
            "stdout: {}",
            outcome.stdout
        );
        assert!(
            outcome.stdout.contains("c = 300000000"),
            "stdout: {}",
            outcome.stdout
        );
        assert!(
            outcome.stdout.contains("meter / second"),
            "stdout: {}",
            outcome.stdout
        );
        assert!(
            outcome.stdout.contains("k = 0.002 meter"),
            "stdout: {}",
            outcome.stdout
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn integ_scalar_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("IntegScalar");
        ws.regions = vec![Region::Math(Expression::new("i", "integ(x^2, x, 0, 3)"))];
        ws.evaluate_all();
        let rb = ws.bindings.get("i").expect("rust integ binding");
        assert!((rb.value - 9.0).abs() < 1e-9, "rust: {}", rb.value);
        let dir = test_dir("integ_scalar");
        let script = write_script(&dir, &generate_python(&ws));
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        // Simpson is exact for quadratics up to fp rounding; parse the printed
        // value rather than pinning its exact digits.
        let line = outcome
            .stdout
            .lines()
            .find(|l| l.starts_with("i = "))
            .expect("i line");
        let val: f64 = line[4..].trim().parse().expect("float");
        assert!((val - 9.0).abs() < 1e-9, "python: {val}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn integ_array_bound_matches_rust_per_sample() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        // Rust reference: the plot path expands calculus per sample, i.e. one
        // scalar Simpson integral per linspace point.
        let n = 7usize;
        let mut ws = Worksheet::new("IntegArray");
        let mut plot = crate::plot::PlotPane::default();
        plot.var = "x".to_owned();
        plot.expr = "integ(t^2, t, 0, x)".to_owned();
        plot.x_min = 0.0;
        plot.x_max = 3.0;
        plot.samples = n;
        ws.regions = vec![Region::Plot(plot)];

        let binds: std::collections::HashMap<String, crate::quantity::Quantity> =
            crate::quantity::default_bindings()
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
        let mut expected = Vec::new();
        for i in 0..n {
            let x = 3.0 * i as f64 / (n - 1) as f64;
            let q = crate::quantity::numerical_integral("t^2", "t", 0.0, x, &binds);
            assert!(q.error.is_none());
            expected.push(q.value);
        }

        // Python: run the real generated plot script and print the y array.
        let mut code = generate_python(&ws);
        code.push_str("print('Y', [float(v) for v in y])\n");
        let dir = test_dir("integ_array");
        let script = write_script(&dir, &code);
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(dir.join("plot_1.png").exists(), "PNG not saved");
        let line = outcome
            .stdout
            .lines()
            .find(|l| l.starts_with("Y "))
            .expect("Y line");
        let nums: Vec<f64> = line[2..]
            .trim_matches(['[', ']'])
            .split(',')
            .map(|s| s.trim().parse().expect("float"))
            .collect();
        assert_eq!(nums.len(), n);
        for (i, (got, want)) in nums.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() <= 1e-9 * (1.0 + want.abs()),
                "sample {i}: python {got} rust {want}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- Step 13b: cross-engine range parity (gated) ----

    #[test]
    fn range_assignment_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("RangeAssign");
        ws.regions = vec![Region::Math(Expression::new("i", "0, 0.1..1"))];
        ws.evaluate_all();
        let xs = ws.bindings.get("i").unwrap().as_range().unwrap().points();
        assert_eq!(xs.len(), 11);
        let mut code = generate_python(&ws);
        code.push_str("print('X', [float(v) for v in i])\n");
        let dir = test_dir("range_assign");
        let script = write_script(&dir, &code);
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        let line = outcome
            .stdout
            .lines()
            .find(|l| l.starts_with("X "))
            .expect("X line");
        let nums: Vec<f64> = line[2..]
            .trim_matches(['[', ']'])
            .split(',')
            .map(|s| s.trim().parse().expect("float"))
            .collect();
        assert_eq!(nums.len(), xs.len());
        for (i, (got, want)) in nums.iter().zip(xs.iter()).enumerate() {
            assert!(
                (got - want).abs() <= 1e-9 * (1.0 + want.abs()),
                "sample {i}: python {got} rust {want}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn range_driven_plot_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("RangePlot");
        let mut plot = crate::plot::PlotPane::default();
        plot.var = "i".to_owned();
        plot.expr = "i^2".to_owned();
        ws.regions = vec![
            Region::Math(Expression::new("i", "0, 0.5..2")),
            Region::Plot(plot),
        ];
        ws.evaluate_all();
        let xs = ws.bindings.get("i").unwrap().as_range().unwrap().points();
        let expected_y: Vec<f64> = xs.iter().map(|x| x * x).collect();
        let mut code = generate_python(&ws);
        code.push_str("print('Y', [float(v) for v in y])\n");
        let dir = test_dir("range_plot");
        let script = write_script(&dir, &code);
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        assert!(dir.join("plot_2.png").exists(), "PNG not saved");
        let line = outcome
            .stdout
            .lines()
            .find(|l| l.starts_with("Y "))
            .expect("Y line");
        let nums: Vec<f64> = line[2..]
            .trim_matches(['[', ']'])
            .split(',')
            .map(|s| s.trim().parse().expect("float"))
            .collect();
        assert_eq!(nums.len(), expected_y.len());
        for (i, (got, want)) in nums.iter().zip(expected_y.iter()).enumerate() {
            assert!(
                (got - want).abs() <= 1e-9 * (1.0 + want.abs()),
                "sample {i}: python {got} rust {want}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn range_descending_cross_engine() {
        let Some(py) = find_python() else {
            eprintln!("skipping: Python not found");
            return;
        };
        if !has_worksheet_deps(py) {
            eprintln!("skipping: numpy/pint/matplotlib not installed");
            return;
        }
        let mut ws = Worksheet::new("RangeDesc");
        ws.regions = vec![Region::Math(Expression::new("d", "5..1"))];
        ws.evaluate_all();
        let xs = ws.bindings.get("d").unwrap().as_range().unwrap().points();
        assert_eq!(xs, vec![5.0, 4.0, 3.0, 2.0, 1.0]);
        let mut code = generate_python(&ws);
        code.push_str("print('X', [float(v) for v in d])\n");
        let dir = test_dir("range_desc");
        let script = write_script(&dir, &code);
        let outcome = run_script(&script, &dir, &no_cancel(), Duration::from_secs(30), py);
        assert!(
            outcome.success,
            "problem: {:?}\nstderr: {}",
            outcome.problem, outcome.stderr
        );
        let line = outcome
            .stdout
            .lines()
            .find(|l| l.starts_with("X "))
            .expect("X line");
        let nums: Vec<f64> = line[2..]
            .trim_matches(['[', ']'])
            .split(',')
            .map(|s| s.trim().parse().expect("float"))
            .collect();
        assert_eq!(nums, xs);
        let _ = fs::remove_dir_all(&dir);
    }
}
