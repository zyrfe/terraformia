//! `terra_bench`: run a bench scenario and check it against the budgets.
//!
//! ```text
//! cargo scenario trivial                         # release build, default budgets
//! cargo scenario trivial --proxy                 # baseline-proxy mode
//! cargo scenario trivial --budget mean_frame_ms=0.05   # deliberately failing
//! cargo run --release -p terra_bench -- list     # list scenarios
//! ```
//!
//! Exit status: 0 every budget passed, 1 a budget was exceeded, 2 the run could
//! not be completed.

use bevy::prelude::*;
use bevy::winit::WinitSettings;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use terra_bench::budget::{self, Budgets};
use terra_bench::machine::Machine;
use terra_bench::runner::{BenchPlugin, BenchSettings};
use terra_bench::scenario::{self, Scenario};
use terra_bench::timestamp::Utc;
use terra_celestial::SystemPreset;
use terra_core::WorldPreset;
use terra_engine::{EngineConfig, EnginePlugin, PlatformSettings, paths};

/// Worker threads in baseline-proxy mode (ROADMAP, "Targets and budgets").
const PROXY_WORKER_THREADS: usize = 4;
/// Window size requested for bench runs. The scene renders offscreen at the
/// budget resolution regardless; this is only how it is shown.
const BENCH_WINDOW: UVec2 = UVec2::new(960, 540);

#[derive(Parser)]
#[command(
    name = "terra_bench",
    about = "Run a bench scenario and check it against the budgets."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a scenario and write a report.
    Run(RunArgs),
    /// List the scenarios in bench/scenarios.
    List,
}

#[derive(clap::Args)]
struct RunArgs {
    /// Scenario name (bench/scenarios/<name>.ron) or a path to a .ron file.
    scenario: String,
    /// Baseline-proxy mode: worker threads capped at 4, render target at four
    /// times the budget resolution's pixel count, memory budget asserted. Results
    /// are labelled provisional.
    #[arg(long)]
    proxy: bool,
    /// Budget file. Default: bench/budgets/default.ron.
    #[arg(long)]
    budgets: Option<PathBuf>,
    /// Override one budget, such as `--budget mean_frame_ms=0.5` or
    /// `--budget resolution=1280x720`. Repeatable.
    #[arg(long = "budget", value_name = "NAME=VALUE")]
    budget_overrides: Vec<String>,
    /// Render resolution as WIDTHxHEIGHT. Default: the budget resolution, or
    /// twice its width and height with --proxy.
    #[arg(long)]
    resolution: Option<String>,
    /// Cap on total worker threads. Default: Bevy's, or 4 with --proxy.
    #[arg(long)]
    threads: Option<usize>,
    /// Show the debug overlay from the start. It costs frame time, and the report
    /// marks the run provisional.
    #[arg(long)]
    overlay: bool,
    /// Output directory. Default: bench/results/<scenario>/<UTC time>[-proxy].
    #[arg(long)]
    out: Option<PathBuf>,
    /// Allocate this many MiB of GPU buffers at startup, to check whether the
    /// memory measurement sees GPU allocations on this platform.
    #[arg(long, default_value_t = 0)]
    gpu_ballast_mib: u32,
    /// Allow a debug build. Its numbers are meaningless; the report says so.
    #[arg(long)]
    allow_debug: bool,
}

fn main() -> ExitCode {
    let process_start = Instant::now();
    let cli = Cli::parse();
    let root = paths::workspace_root();
    let result = match cli.command {
        Command::List => list(&root),
        Command::Run(args) => run(&root, args, process_start),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("terra_bench: {message}");
            ExitCode::from(2)
        }
    }
}

fn list(root: &Path) -> Result<ExitCode, String> {
    let dir = root.join("bench/scenarios");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ron"))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let description = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Scenario::from_ron(&text))
            .map_or_else(|e| format!("(invalid: {e})"), |s| s.description);
        println!("{name:<16} {description}");
    }
    Ok(ExitCode::SUCCESS)
}

fn run(root: &Path, args: RunArgs, process_start: Instant) -> Result<ExitCode, String> {
    if cfg!(debug_assertions) && !args.allow_debug {
        return Err(
            "bench runs must be release builds; use `cargo scenario <name>` (or pass --allow-debug)"
                .into(),
        );
    }

    let (scenario_name, scenario_file) = scenario::resolve(root, &args.scenario);
    let scenario = read(&scenario_file).and_then(|t| Scenario::from_ron(&t))?;
    let world = read(&root.join(format!("assets/worlds/{}.ron", scenario.world)))
        .and_then(|t| WorldPreset::from_ron(&t).map_err(|e| e.to_string()))?;
    let system = read(&root.join(format!("assets/systems/{}.ron", scenario.system)))
        .and_then(|t| SystemPreset::from_ron(&t).map_err(|e| e.to_string()))?;

    let budgets_file = args
        .budgets
        .clone()
        .unwrap_or_else(|| root.join("bench/budgets/default.ron"));
    let mut budgets = read(&budgets_file).and_then(|t| Budgets::from_ron(&t))?;
    for spec in &args.budget_overrides {
        budgets.apply_override(spec)?;
    }

    let render_resolution = match &args.resolution {
        Some(text) => budget::parse_resolution(text)?,
        None if args.proxy => (budgets.resolution.0 * 2, budgets.resolution.1 * 2),
        None => budgets.resolution,
    };
    let render_resolution = UVec2::new(render_resolution.0, render_resolution.1);
    let worker_cap = args.threads.or(args.proxy.then_some(PROXY_WORKER_THREADS));
    if worker_cap == Some(0) {
        return Err("--threads must be at least 1".into());
    }

    let started = Utc::now();
    let out_dir = args.out.clone().unwrap_or_else(|| {
        let suffix = if args.proxy { "-proxy" } else { "" };
        root.join("bench/results")
            .join(&scenario_name)
            .join(format!("{}{suffix}", started.compact()))
    });
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let (git_commit, git_dirty) = git_state(root);
    let settings = BenchSettings {
        scenario_name: scenario_name.clone(),
        scenario_file,
        scenario: scenario.clone(),
        budgets,
        budgets_file,
        budget_overrides: args.budget_overrides.clone(),
        proxy: args.proxy,
        worker_cap,
        render_resolution,
        out_dir,
        gpu_ballast_mib: args.gpu_ballast_mib,
        overlay_at_start: args.overlay,
        machine: Machine::describe(),
        started_utc: started.iso8601(),
        process_start,
        command_line: std::env::args().collect(),
        git_commit,
        git_dirty,
    };

    let platform = PlatformSettings {
        title: format!(
            "terra_bench: {scenario_name}{}",
            if args.proxy { " (proxy)" } else { "" }
        ),
        window_size: BENCH_WINDOW,
        vsync: false,
        worker_threads: worker_cap,
        asset_root: paths::assets_dir(root),
    };
    let engine = EngineConfig {
        world_name: scenario.world.clone(),
        world,
        system_name: scenario.system.clone(),
        system,
        render_resolution: Some(render_resolution),
        overlay_visible: args.overlay,
        initial_camera: scenario.camera,
    };

    let exit = App::new()
        .add_plugins(terra_engine::default_plugins(&platform))
        // Keep updating when the window is not focused, as it usually is not when
        // started from a terminal.
        .insert_resource(WinitSettings::continuous())
        .add_plugins(EnginePlugin { config: engine })
        .add_plugins(BenchPlugin { settings })
        .run();
    Ok(match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    })
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The commit and whether the tree has uncommitted changes, if git is available.
fn git_state(root: &Path) -> (Option<String>, Option<bool>) {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let commit = git(&["rev-parse", "HEAD"]);
    let dirty = git(&["status", "--porcelain"]).map(|s| !s.is_empty());
    (commit, dirty)
}
