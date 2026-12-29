//! `cargo xtask gate [--fast | --full] [--strict] [--list]`: unified local verification gate.
//!
//! Runs the repository's fast static, structural, release, asset, first-boot, notices, and
//! optional TLA+ checks in parallel (`--fast`, the default), or adds workspace tests, Clippy,
//! and Tauten (`--full`). Prints deterministic per-lane status and elapsed time, dumping
//! captured output only for failed lanes.

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    ffi::OsStr,
    fmt, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: cargo xtask gate [--fast | --full] [--strict] [--list]";
const TAUTEN_TOOLCHAIN: &str = "nightly-2026-09-17";

/// Execution mode for a gate invocation or lane tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Fast,
    Full,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fast => f.write_str("fast"),
            Self::Full => f.write_str("full"),
        }
    }
}

/// Parsed CLI flags for `cargo xtask gate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub mode: Mode,
    pub list: bool,
    pub strict: bool,
}

/// Parse CLI arguments passed after `gate`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut mode: Option<Mode> = None;
    let mut list = false;
    let mut strict = false;

    for arg in args {
        match arg.as_str() {
            "--fast" => {
                if mode == Some(Mode::Full) {
                    return Err(format!("cannot combine --fast and --full\n{USAGE}"));
                }
                mode = Some(Mode::Fast);
            }
            "--full" => {
                if mode == Some(Mode::Fast) {
                    return Err(format!("cannot combine --fast and --full\n{USAGE}"));
                }
                mode = Some(Mode::Full);
            }
            "--list" => list = true,
            "--strict" => strict = true,
            other => return Err(format!("unknown flag `{other}`\n{USAGE}")),
        }
    }

    Ok(Options {
        mode: mode.unwrap_or(Mode::Fast),
        list,
        strict,
    })
}

/// Outcome of a single gate lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaneStatus {
    Pass,
    Fail,
    Skip(String),
}

/// Completed result for one lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneOutcome {
    pub name: String,
    pub mode: Mode,
    pub status: LaneStatus,
    pub elapsed: Duration,
    pub output: String,
}

/// Aggregate counts across all executed lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

/// Metadata required by the parallel lane executor.
pub trait LaneMeta {
    fn name(&self) -> &str;
    fn mode(&self) -> Mode;
}

/// What a lane executes.
#[derive(Debug, Clone)]
enum LaneAction {
    Cargo(Vec<&'static str>),
    Xtask(Vec<&'static str>),
    Script(&'static str, Vec<&'static str>),
    Tool {
        program: &'static str,
        args: Vec<&'static str>,
        missing_reason: &'static str,
    },
    Notices,
    Tla,
    Tauten,
}

/// A declared gate lane.
#[derive(Debug, Clone)]
struct LaneSpec {
    name: &'static str,
    mode: Mode,
    description: &'static str,
    action: LaneAction,
}

impl LaneMeta for LaneSpec {
    fn name(&self) -> &str {
        self.name
    }

    fn mode(&self) -> Mode {
        self.mode
    }
}

/// A discovered TLA+ check (`models/*.cfg` paired with its `.tla` spec).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlaCheck {
    pub name: String,
    pub cfg: PathBuf,
    pub tla: PathBuf,
    pub expect_failure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TlcTool {
    Binary(PathBuf),
    Jar { java: PathBuf, jar: PathBuf },
}

fn lane_specs() -> Vec<LaneSpec> {
    vec![
        LaneSpec {
            name: "fmt",
            mode: Mode::Fast,
            description: "cargo fmt --check",
            action: LaneAction::Cargo(vec!["fmt", "--check"]),
        },
        LaneSpec {
            name: "crate-map",
            mode: Mode::Fast,
            description: "cargo xtask crate-map --check",
            action: LaneAction::Xtask(vec!["crate-map", "--check"]),
        },
        LaneSpec {
            name: "graph",
            mode: Mode::Fast,
            description: "cargo xtask graph",
            action: LaneAction::Xtask(vec!["graph"]),
        },
        LaneSpec {
            name: "graph-self-check",
            mode: Mode::Fast,
            description: "cargo xtask graph --self-check",
            action: LaneAction::Xtask(vec!["graph", "--self-check"]),
        },
        LaneSpec {
            name: "logging",
            mode: Mode::Fast,
            description: "cargo xtask logging --deny",
            action: LaneAction::Xtask(vec!["logging", "--deny"]),
        },
        LaneSpec {
            name: "spawn",
            mode: Mode::Fast,
            description: "cargo xtask spawn --deny",
            action: LaneAction::Xtask(vec!["spawn", "--deny"]),
        },
        LaneSpec {
            name: "refcell",
            mode: Mode::Fast,
            description: "cargo xtask refcell --deny",
            action: LaneAction::Xtask(vec!["refcell", "--deny"]),
        },
        LaneSpec {
            name: "taste-tokens",
            mode: Mode::Fast,
            description: "cargo xtask taste tokens",
            action: LaneAction::Xtask(vec!["taste", "tokens"]),
        },
        LaneSpec {
            name: "icons",
            mode: Mode::Fast,
            description: "cargo xtask icons",
            action: LaneAction::Xtask(vec!["icons"]),
        },
        LaneSpec {
            name: "icons-self-check",
            mode: Mode::Fast,
            description: "cargo xtask icons --self-check",
            action: LaneAction::Xtask(vec!["icons", "--self-check"]),
        },
        LaneSpec {
            name: "claims",
            mode: Mode::Fast,
            description: "cargo xtask claims",
            action: LaneAction::Xtask(vec!["claims"]),
        },
        LaneSpec {
            name: "config-docs",
            mode: Mode::Fast,
            description: "cargo xtask config-docs --check",
            action: LaneAction::Xtask(vec!["config-docs", "--check"]),
        },
        LaneSpec {
            name: "config-defaults",
            mode: Mode::Fast,
            description: "cargo xtask config-defaults --check",
            action: LaneAction::Xtask(vec!["config-defaults", "--check"]),
        },
        LaneSpec {
            name: "release-check",
            mode: Mode::Fast,
            description: "image/check-release.sh",
            action: LaneAction::Script("image/check-release.sh", vec![]),
        },
        LaneSpec {
            name: "access-selftest",
            mode: Mode::Fast,
            description: "image/check-access.sh --selftest",
            action: LaneAction::Script("image/check-access.sh", vec!["--selftest"]),
        },
        LaneSpec {
            name: "lock-tokens",
            mode: Mode::Fast,
            description: "node tools/build-lock-tokens.mjs --check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/build-lock-tokens.mjs", "--check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "mockup-tokens",
            mode: Mode::Fast,
            description: "node tools/build-tokens.mjs --check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/build-tokens.mjs", "--check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "folder-icons",
            mode: Mode::Fast,
            description: "node tools/build-folder-icons.mjs --check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/build-folder-icons.mjs", "--check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "export-assets",
            mode: Mode::Fast,
            description: "node tools/export-assets.mjs --check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/export-assets.mjs", "--check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "icon-theme-self-check",
            mode: Mode::Fast,
            description: "node tools/build-icon-theme.mjs --self-check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/build-icon-theme.mjs", "--self-check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "icon-theme-check",
            mode: Mode::Fast,
            description: "node tools/build-icon-theme.mjs --check",
            action: LaneAction::Tool {
                program: "node",
                args: vec!["tools/build-icon-theme.mjs", "--check"],
                missing_reason: "node not installed",
            },
        },
        LaneSpec {
            name: "first-boot",
            mode: Mode::Fast,
            description: "python3 -m unittest discover -s tools/first-boot",
            action: LaneAction::Tool {
                program: "python3",
                args: vec!["-m", "unittest", "discover", "-s", "tools/first-boot"],
                missing_reason: "python3 not installed",
            },
        },
        LaneSpec {
            name: "notices",
            mode: Mode::Fast,
            description: "image/notices/generate.sh --check",
            action: LaneAction::Notices,
        },
        LaneSpec {
            name: "tla",
            mode: Mode::Fast,
            description: "models/*.cfg (positive and calibrated negative TLC checks)",
            action: LaneAction::Tla,
        },
        LaneSpec {
            name: "workspace-test",
            mode: Mode::Full,
            description: "cargo test --locked --workspace --no-fail-fast",
            action: LaneAction::Cargo(vec!["test", "--locked", "--workspace", "--no-fail-fast"]),
        },
        LaneSpec {
            name: "clippy",
            mode: Mode::Full,
            description: "cargo clippy --locked --workspace --all-targets -- -D warnings",
            action: LaneAction::Cargo(vec![
                "clippy",
                "--locked",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]),
        },
        LaneSpec {
            name: "tauten",
            mode: Mode::Full,
            description: ".github/scripts/tauten-gate.sh",
            action: LaneAction::Tauten,
        },
    ]
}

/// Format the `--list` table showing every lane and its mode (`fast` / `full`).
pub fn format_list() -> String {
    let specs = lane_specs();
    let width = specs.iter().map(|s| s.name.len()).max().unwrap_or(0);
    let mut out = String::new();
    for spec in &specs {
        out.push_str(&format!(
            "{name:<width$}  {mode:<4}  {desc}\n",
            name = spec.name,
            mode = spec.mode,
            desc = spec.description,
        ));
    }
    out
}

/// Discover positive (`*.cfg`) and calibrated negative (`*-negative.cfg`) TLA+ checks in `dir`.
pub fn discover_tla_checks(models_dir: &Path) -> Result<Vec<TlaCheck>, String> {
    if !models_dir.exists() {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(models_dir).map_err(|e| format!("reading {}: {e}", models_dir.display()))?;

    let mut checks = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("reading {}: {e}", models_dir.display()))?;
        let path = entry.path();
        if !path.is_file() || path.extension() != Some(OsStr::new("cfg")) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
            return Err(format!("non-UTF-8 TLA+ config path: {}", path.display()));
        };
        let (base, expect_failure) = match stem.strip_suffix("-negative") {
            Some(base) => (base, true),
            None => (stem, false),
        };
        let tla = models_dir.join(format!("{base}.tla"));
        if !tla.is_file() {
            return Err(format!(
                "missing TLA+ specification {} for config {}",
                tla.display(),
                path.display()
            ));
        }
        checks.push(TlaCheck {
            name: stem.to_owned(),
            cfg: path,
            tla,
            expect_failure,
        });
    }

    checks.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(checks)
}

/// Evaluate whether a TLC exit status satisfies a positive or calibrated negative check.
pub fn evaluate_tla_exit(check: &TlaCheck, success: bool, output: &str) -> Result<(), String> {
    if check.expect_failure {
        if success {
            let mut msg = format!(
                "--- tla calibrated negative unexpectedly passed (exit 0): {} ---",
                check.name
            );
            if !output.is_empty() {
                msg.push('\n');
                msg.push_str(output);
            }
            Err(msg)
        } else {
            Ok(())
        }
    } else if success {
        Ok(())
    } else {
        let mut msg = format!("--- tla positive failed: {} ---", check.name);
        if !output.is_empty() {
            msg.push('\n');
            msg.push_str(output);
        }
        Err(msg)
    }
}

/// Convert `Skip` into `Fail` when `--strict` is active.
pub fn apply_strict(status: LaneStatus, output: String, strict: bool) -> (LaneStatus, String) {
    if strict && let LaneStatus::Skip(reason) = status {
        let msg = if output.is_empty() {
            format!("strict mode: skipped ({reason})")
        } else {
            format!("strict mode: skipped ({reason})\n{output}")
        };
        return (LaneStatus::Fail, msg);
    }
    (status, output)
}

/// Run a set of lanes concurrently with `std::thread::scope`, preserving input order.
pub fn execute_lanes<T, F>(items: &[T], strict: bool, run_one: F) -> Vec<LaneOutcome>
where
    T: LaneMeta + Sync,
    F: Fn(&T) -> (LaneStatus, String) + Sync,
{
    thread::scope(|scope| {
        let handles: Vec<_> = items
            .iter()
            .map(|item| {
                scope.spawn(|| {
                    let start = Instant::now();
                    let (raw_status, raw_output) = run_one(item);
                    let elapsed = start.elapsed();
                    let (status, output) = apply_strict(raw_status, raw_output, strict);
                    LaneOutcome {
                        name: item.name().to_owned(),
                        mode: item.mode(),
                        status,
                        elapsed,
                        output,
                    }
                })
            })
            .collect();

        handles
            .into_iter()
            .zip(items.iter())
            .map(|(handle, item)| match handle.join() {
                Ok(outcome) => outcome,
                Err(_) => LaneOutcome {
                    name: item.name().to_owned(),
                    mode: item.mode(),
                    status: LaneStatus::Fail,
                    elapsed: Duration::ZERO,
                    output: "lane thread panicked".to_owned(),
                },
            })
            .collect()
    })
}

/// Summarize pass/fail/skip counts across outcomes.
pub fn summarize(outcomes: &[LaneOutcome]) -> Summary {
    let mut summary = Summary {
        passed: 0,
        failed: 0,
        skipped: 0,
    };
    for outcome in outcomes {
        match outcome.status {
            LaneStatus::Pass => summary.passed += 1,
            LaneStatus::Fail => summary.failed += 1,
            LaneStatus::Skip(_) => summary.skipped += 1,
        }
    }
    summary
}

/// Render the deterministic per-lane table, failure diagnostics, and summary line.
pub fn format_report(outcomes: &[LaneOutcome], mode: Mode, total: Duration) -> String {
    let width = outcomes.iter().map(|o| o.name.len()).max().unwrap_or(0);
    let mut out = String::new();

    for outcome in outcomes {
        let tag = match &outcome.status {
            LaneStatus::Pass => "PASS",
            LaneStatus::Fail => "FAIL",
            LaneStatus::Skip(_) => "SKIP",
        };
        let secs = outcome.elapsed.as_secs_f64();
        match &outcome.status {
            LaneStatus::Skip(reason) => {
                out.push_str(&format!(
                    "[{tag}] {name:<width$}  {secs:6.2}s  (skipped: {reason})\n",
                    name = outcome.name,
                ));
            }
            LaneStatus::Pass | LaneStatus::Fail => {
                out.push_str(&format!(
                    "[{tag}] {name:<width$}  {secs:6.2}s\n",
                    name = outcome.name,
                ));
            }
        }
    }

    for outcome in outcomes {
        if outcome.status == LaneStatus::Fail {
            out.push_str(&format!("\n=== FAIL: {} ===\n", outcome.name));
            if outcome.output.trim().is_empty() {
                out.push_str("(no output captured)\n");
            } else {
                out.push_str(outcome.output.trim_end());
                out.push('\n');
            }
        }
    }

    let summary = summarize(outcomes);
    out.push_str(&format!(
        "\ngate ({mode}): {} passed, {} failed, {} skipped in {:.2}s\n",
        summary.passed,
        summary.failed,
        summary.skipped,
        total.as_secs_f64()
    ));
    out
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let candidate = Path::new(program);
    if candidate.components().count() > 1 {
        return is_executable_file(candidate).then(|| candidate.to_path_buf());
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let full = dir.join(program);
        if is_executable_file(&full) {
            return Some(full);
        }
    }
    None
}

fn detect_tlc() -> Option<TlcTool> {
    if let Some(tlc) = find_on_path("tlc") {
        return Some(TlcTool::Binary(tlc));
    }
    let jar = PathBuf::from(env::var_os("TLA2TOOLS_JAR")?);
    if !jar.is_file() {
        return None;
    }
    let java = find_on_path("java")?;
    Some(TlcTool::Jar { java, jar })
}

fn has_tauten_nightly() -> bool {
    if env::var_os("RUSTUP_TOOLCHAIN").as_deref() == Some(OsStr::new(TAUTEN_TOOLCHAIN)) {
        return true;
    }
    let Some(rustc) = find_on_path("rustc") else {
        return false;
    };
    Command::new(rustc)
        .args([format!("+{TAUTEN_TOOLCHAIN}"), "--version".to_owned()])
        .output()
        .is_ok_and(|out| out.status.success())
}

fn combine_output(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = stdout.trim_end();
    let stderr = stderr.trim_end();
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.to_owned(),
        (true, false) => stderr.to_owned(),
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

fn run_command(mut cmd: Command, label: &str) -> (LaneStatus, String) {
    match cmd.output() {
        Ok(output) => {
            let text = combine_output(&output);
            if output.status.success() {
                (LaneStatus::Pass, text)
            } else {
                let text = if text.is_empty() {
                    format!("{label}: exited with {}", output.status)
                } else {
                    text
                };
                (LaneStatus::Fail, text)
            }
        }
        Err(err) => (
            LaneStatus::Fail,
            format!("failed to start `{label}`: {err}"),
        ),
    }
}

struct RunnerContext {
    root: PathBuf,
    cargo_exe: PathBuf,
    xtask_exe: PathBuf,
}

fn run_tla_lane(root: &Path) -> (LaneStatus, String) {
    let Some(tool) = detect_tlc() else {
        return (
            LaneStatus::Skip("tlc not installed".to_owned()),
            String::new(),
        );
    };
    let checks = match discover_tla_checks(&root.join("models")) {
        Ok(checks) => checks,
        Err(err) => return (LaneStatus::Fail, err),
    };
    if checks.is_empty() {
        return (LaneStatus::Pass, String::new());
    }

    let pid = std::process::id();
    let failures: Vec<String> = thread::scope(|scope| {
        let handles: Vec<_> = checks
            .iter()
            .enumerate()
            .map(|(idx, check)| {
                let tool_ref = &tool;
                scope.spawn(move || {
                    let metadir = env::temp_dir().join(format!("alder-xtask-tlc-{pid}-{idx}"));
                    let mut cmd = match tool_ref {
                        TlcTool::Binary(tlc) => Command::new(tlc),
                        TlcTool::Jar { java, jar } => {
                            let mut c = Command::new(java);
                            c.arg("-XX:+UseParallelGC")
                                .arg("-cp")
                                .arg(jar)
                                .arg("tlc2.TLC");
                            c
                        }
                    };
                    cmd.arg("-workers")
                        .arg("1")
                        .arg("-metadir")
                        .arg(&metadir)
                        .arg("-cleanup")
                        .arg("-config")
                        .arg(&check.cfg)
                        .arg(&check.tla)
                        .current_dir(root);

                    let outcome = match cmd.output() {
                        Ok(output) => {
                            let text = combine_output(&output);
                            evaluate_tla_exit(check, output.status.success(), &text)
                        }
                        Err(err) => Err(format!("failed to start TLC for {}: {err}", check.name)),
                    };
                    let _ = fs::remove_dir_all(&metadir);
                    outcome
                })
            })
            .collect();

        handles
            .into_iter()
            .zip(checks.iter())
            .filter_map(|(handle, check)| match handle.join() {
                Ok(Ok(())) => None,
                Ok(Err(msg)) => Some(msg),
                Err(_) => Some(format!("TLA+ thread panicked for {}", check.name)),
            })
            .collect()
    });

    if failures.is_empty() {
        (LaneStatus::Pass, String::new())
    } else {
        (LaneStatus::Fail, failures.join("\n\n"))
    }
}

fn run_tauten_lane(root: &Path) -> (LaneStatus, String) {
    let script = root.join(".github/scripts/tauten-gate.sh");
    let tauten_bin = env::var_os("CARGO_TAUTEN")
        .map(PathBuf::from)
        .filter(|p| is_executable_file(p))
        .or_else(|| find_on_path("cargo-tauten"));

    if let Some(bin) = tauten_bin {
        let mut cmd = Command::new(&script);
        cmd.arg(bin).current_dir(root);
        return run_command(cmd, ".github/scripts/tauten-gate.sh");
    }

    if has_tauten_nightly() {
        let mut cmd = Command::new(&script);
        cmd.current_dir(root);
        return run_command(cmd, ".github/scripts/tauten-gate.sh");
    }

    (
        LaneStatus::Skip(format!("cargo-tauten / {TAUTEN_TOOLCHAIN} not installed")),
        String::new(),
    )
}

fn run_spec(spec: &LaneSpec, ctx: &RunnerContext) -> (LaneStatus, String) {
    match &spec.action {
        LaneAction::Cargo(args) => {
            let mut cmd = Command::new(&ctx.cargo_exe);
            cmd.args(args).current_dir(&ctx.root);
            run_command(cmd, spec.description)
        }
        LaneAction::Xtask(args) => {
            let mut cmd = Command::new(&ctx.xtask_exe);
            cmd.args(args).current_dir(&ctx.root);
            run_command(cmd, spec.description)
        }
        LaneAction::Script(rel, args) => {
            let mut cmd = Command::new(ctx.root.join(rel));
            cmd.args(args).current_dir(&ctx.root);
            run_command(cmd, spec.description)
        }
        LaneAction::Tool {
            program,
            args,
            missing_reason,
        } => {
            let Some(exe) = find_on_path(program) else {
                return (
                    LaneStatus::Skip((*missing_reason).to_owned()),
                    String::new(),
                );
            };
            let mut cmd = Command::new(exe);
            cmd.args(args).current_dir(&ctx.root);
            run_command(cmd, spec.description)
        }
        LaneAction::Notices => {
            if find_on_path("cargo-about").is_none() {
                return (
                    LaneStatus::Skip("cargo-about not installed".to_owned()),
                    String::new(),
                );
            }
            let mut cmd = Command::new(ctx.root.join("image/notices/generate.sh"));
            cmd.arg("--check").current_dir(&ctx.root);
            run_command(cmd, spec.description)
        }
        LaneAction::Tla => run_tla_lane(&ctx.root),
        LaneAction::Tauten => run_tauten_lane(&ctx.root),
    }
}

fn run_full_lanes(full_specs: &[LaneSpec], ctx: &RunnerContext, strict: bool) -> Vec<LaneOutcome> {
    type IndexedSpec<'a> = (usize, &'a LaneSpec);
    // Run cargo lanes that share `target/` sequentially (`workspace-test`, `clippy`) while
    // running `tauten` (which uses isolated `target/tauten-v2`) concurrently alongside them.
    let (cargo_specs, tauten_specs): (Vec<IndexedSpec<'_>>, Vec<IndexedSpec<'_>>) = full_specs
        .iter()
        .enumerate()
        .partition(|(_, spec)| !matches!(spec.action, LaneAction::Tauten));

    let run_group = |group: &[IndexedSpec<'_>]| -> Vec<(usize, LaneOutcome)> {
        group
            .iter()
            .map(|(idx, spec)| {
                let start = Instant::now();
                let (raw_status, raw_output) = run_spec(spec, ctx);
                let elapsed = start.elapsed();
                let (status, output) = apply_strict(raw_status, raw_output, strict);
                (
                    *idx,
                    LaneOutcome {
                        name: spec.name.to_owned(),
                        mode: spec.mode,
                        status,
                        elapsed,
                        output,
                    },
                )
            })
            .collect()
    };

    let mut indexed: Vec<(usize, LaneOutcome)> = thread::scope(|scope| {
        let cargo_handle = scope.spawn(|| run_group(&cargo_specs));
        let tauten_handle = scope.spawn(|| run_group(&tauten_specs));

        let mut out = Vec::with_capacity(full_specs.len());
        match cargo_handle.join() {
            Ok(mut res) => out.append(&mut res),
            Err(_) => {
                for (idx, spec) in &cargo_specs {
                    out.push((
                        *idx,
                        LaneOutcome {
                            name: spec.name.to_owned(),
                            mode: spec.mode,
                            status: LaneStatus::Fail,
                            elapsed: Duration::ZERO,
                            output: "lane thread panicked".to_owned(),
                        },
                    ));
                }
            }
        }
        match tauten_handle.join() {
            Ok(mut res) => out.append(&mut res),
            Err(_) => {
                for (idx, spec) in &tauten_specs {
                    out.push((
                        *idx,
                        LaneOutcome {
                            name: spec.name.to_owned(),
                            mode: spec.mode,
                            status: LaneStatus::Fail,
                            elapsed: Duration::ZERO,
                            output: "lane thread panicked".to_owned(),
                        },
                    ));
                }
            }
        }
        out
    });

    indexed.sort_by_key(|(idx, _)| *idx);
    indexed.into_iter().map(|(_, outcome)| outcome).collect()
}

/// Entry point for `cargo xtask gate`.
pub fn run(flags: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let opts = parse_args(flags).map_err(std::io::Error::other)?;
    if opts.list {
        print!("{}", format_list());
        return Ok(());
    }

    let specs = lane_specs();
    debug_assert_eq!(
        specs.iter().map(|s| s.name).collect::<BTreeSet<_>>().len(),
        specs.len()
    );

    let ctx = RunnerContext {
        root: root.to_path_buf(),
        cargo_exe: env::var_os("CARGO")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("cargo")),
        xtask_exe: env::current_exe()?,
    };

    let total_start = Instant::now();
    let fast_specs: Vec<LaneSpec> = specs
        .iter()
        .filter(|s| s.mode == Mode::Fast)
        .cloned()
        .collect();
    let mut outcomes = execute_lanes(&fast_specs, opts.strict, |spec| run_spec(spec, &ctx));

    if opts.mode == Mode::Full {
        let full_specs: Vec<LaneSpec> = specs
            .iter()
            .filter(|s| s.mode == Mode::Full)
            .cloned()
            .collect();
        outcomes.extend(run_full_lanes(&full_specs, &ctx, opts.strict));
    }

    let total = total_start.elapsed();
    print!("{}", format_report(&outcomes, opts.mode, total));

    let summary = summarize(&outcomes);
    if summary.failed > 0 {
        return Err(format!("{} gate lane(s) failed", summary.failed).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct StubLane {
        name: &'static str,
        mode: Mode,
        kind: u8,
    }

    impl LaneMeta for StubLane {
        fn name(&self) -> &str {
            self.name
        }

        fn mode(&self) -> Mode {
            self.mode
        }
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parse_args_defaults_and_flags() {
        assert_eq!(
            parse_args(&s(&[])),
            Ok(Options {
                mode: Mode::Fast,
                list: false,
                strict: false,
            })
        );
        assert_eq!(
            parse_args(&s(&["--fast"])),
            Ok(Options {
                mode: Mode::Fast,
                list: false,
                strict: false,
            })
        );
        assert_eq!(
            parse_args(&s(&["--full"])),
            Ok(Options {
                mode: Mode::Full,
                list: false,
                strict: false,
            })
        );
        assert_eq!(
            parse_args(&s(&["--list"])),
            Ok(Options {
                mode: Mode::Fast,
                list: true,
                strict: false,
            })
        );
        assert_eq!(
            parse_args(&s(&["--full", "--strict"])),
            Ok(Options {
                mode: Mode::Full,
                list: false,
                strict: true,
            })
        );
    }

    #[test]
    fn parse_args_rejects_conflicts_and_unknown_flags() {
        assert!(parse_args(&s(&["--fast", "--full"])).is_err());
        assert!(parse_args(&s(&["--full", "--fast"])).is_err());
        assert!(parse_args(&s(&["--unknown"])).is_err());
    }

    #[test]
    fn list_contains_all_fast_and_full_lanes_without_duplicates() {
        let specs = lane_specs();
        let names: BTreeSet<&str> = specs.iter().map(|spec| spec.name).collect();
        assert_eq!(names.len(), specs.len(), "lane names must be unique");

        let rendered = format_list();
        for required_fast in [
            "fmt",
            "crate-map",
            "graph",
            "graph-self-check",
            "logging",
            "spawn",
            "refcell",
            "taste-tokens",
            "icons",
            "icons-self-check",
            "claims",
            "config-docs",
            "config-defaults",
            "release-check",
            "access-selftest",
            "folder-icons",
            "export-assets",
            "icon-theme-self-check",
            "icon-theme-check",
            "first-boot",
            "notices",
            "tla",
        ] {
            assert!(
                rendered
                    .lines()
                    .any(|line| line.starts_with(required_fast) && line.contains("  fast  ")),
                "missing fast lane `{required_fast}` in --list output:\n{rendered}"
            );
        }
        for required_full in ["workspace-test", "clippy", "tauten"] {
            assert!(
                rendered
                    .lines()
                    .any(|line| line.starts_with(required_full) && line.contains("  full  ")),
                "missing full lane `{required_full}` in --list output:\n{rendered}"
            );
        }
    }

    #[test]
    fn discover_tla_checks_splits_positive_and_negative_configs() -> Result<(), Box<dyn Error>> {
        let root =
            env::temp_dir().join(format!("alder-xtask-gate-tla-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        fs::write(root.join("alpha.tla"), "---- MODULE alpha ----\n====\n")?;
        fs::write(root.join("alpha.cfg"), "SPECIFICATION Spec\n")?;
        fs::write(root.join("alpha-negative.cfg"), "SPECIFICATION BadSpec\n")?;
        fs::write(root.join("beta.tla"), "---- MODULE beta ----\n====\n")?;
        fs::write(root.join("beta.cfg"), "SPECIFICATION Spec\n")?;
        fs::write(root.join("README.md"), "# docs\n")?;

        let checks = discover_tla_checks(&root).map_err(std::io::Error::other)?;
        let _ = fs::remove_dir_all(&root);

        assert_eq!(checks.len(), 3);
        assert_eq!(checks[0].name, "alpha");
        assert!(!checks[0].expect_failure);
        assert!(checks[0].tla.ends_with("alpha.tla"));

        assert_eq!(checks[1].name, "alpha-negative");
        assert!(checks[1].expect_failure);
        assert!(checks[1].tla.ends_with("alpha.tla"));

        assert_eq!(checks[2].name, "beta");
        assert!(!checks[2].expect_failure);
        assert!(checks[2].tla.ends_with("beta.tla"));
        Ok(())
    }

    #[test]
    fn discover_tla_checks_errors_on_orphan_cfg() -> Result<(), Box<dyn Error>> {
        let root = env::temp_dir().join(format!(
            "alder-xtask-gate-tla-orphan-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        fs::write(root.join("missing-negative.cfg"), "SPECIFICATION Spec\n")?;

        let err = discover_tla_checks(&root);
        let _ = fs::remove_dir_all(&root);
        assert!(err.is_err());
        Ok(())
    }

    #[test]
    fn discover_tla_checks_finds_workspace_models() -> Result<(), Box<dyn Error>> {
        let workspace_models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
        let checks = discover_tla_checks(&workspace_models).map_err(std::io::Error::other)?;
        let positives = checks.iter().filter(|c| !c.expect_failure).count();
        let negatives = checks.iter().filter(|c| c.expect_failure).count();
        assert!(
            positives >= 4,
            "expected at least 4 positive models, got {positives}"
        );
        assert!(
            negatives >= 4,
            "expected at least 4 negative models, got {negatives}"
        );
        assert_eq!(positives, negatives);
        Ok(())
    }

    #[test]
    fn evaluate_tla_exit_enforces_positive_and_negative_contracts() {
        let pos = TlaCheck {
            name: "proto".to_owned(),
            cfg: PathBuf::from("models/proto.cfg"),
            tla: PathBuf::from("models/proto.tla"),
            expect_failure: false,
        };
        let neg = TlaCheck {
            name: "proto-negative".to_owned(),
            cfg: PathBuf::from("models/proto-negative.cfg"),
            tla: PathBuf::from("models/proto.tla"),
            expect_failure: true,
        };

        assert!(evaluate_tla_exit(&pos, true, "ok").is_ok());
        assert!(evaluate_tla_exit(&pos, false, "invariant violated").is_err());
        assert!(evaluate_tla_exit(&neg, false, "counterexample").is_ok());
        assert!(evaluate_tla_exit(&neg, true, "no error").is_err());
    }

    #[test]
    fn parallel_runner_aggregates_pass_fail_skip_and_strict_mode() {
        let lanes = vec![
            StubLane {
                name: "alpha",
                mode: Mode::Fast,
                kind: 0,
            },
            StubLane {
                name: "beta",
                mode: Mode::Fast,
                kind: 1,
            },
            StubLane {
                name: "gamma",
                mode: Mode::Fast,
                kind: 2,
            },
        ];

        let calls = AtomicUsize::new(0);
        let outcomes = execute_lanes(&lanes, false, |lane| {
            calls.fetch_add(1, Ordering::Relaxed);
            match lane.kind {
                0 => (LaneStatus::Pass, "alpha ok".to_owned()),
                1 => (LaneStatus::Fail, "beta exploded".to_owned()),
                _ => (LaneStatus::Skip("tool missing".to_owned()), String::new()),
            }
        });

        assert_eq!(calls.load(Ordering::Relaxed), 3);
        let names: Vec<&str> = outcomes.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "beta", "gamma"]);
        assert_eq!(
            summarize(&outcomes),
            Summary {
                passed: 1,
                failed: 1,
                skipped: 1,
            }
        );

        let report = format_report(&outcomes, Mode::Fast, Duration::from_millis(250));
        assert!(report.contains("[PASS] alpha"));
        assert!(report.contains("[FAIL] beta"));
        assert!(report.contains("[SKIP] gamma"));
        assert!(report.contains("(skipped: tool missing)"));
        assert!(report.contains("=== FAIL: beta ==="));
        assert!(report.contains("beta exploded"));
        assert!(
            !report.contains("alpha ok"),
            "passing output must not be dumped"
        );
        assert!(report.contains("gate (fast): 1 passed, 1 failed, 1 skipped"));

        let strict_outcomes = execute_lanes(&lanes, true, |lane| match lane.kind {
            0 => (LaneStatus::Pass, String::new()),
            1 => (LaneStatus::Fail, "beta exploded".to_owned()),
            _ => (LaneStatus::Skip("tool missing".to_owned()), String::new()),
        });
        assert_eq!(
            summarize(&strict_outcomes),
            Summary {
                passed: 1,
                failed: 2,
                skipped: 0,
            }
        );
        let strict_report = format_report(&strict_outcomes, Mode::Fast, Duration::from_millis(100));
        assert!(strict_report.contains("=== FAIL: gamma ==="));
        assert!(strict_report.contains("strict mode: skipped (tool missing)"));
    }
}
