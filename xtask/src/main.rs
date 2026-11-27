//! Workspace tasks that need nothing but cargo.
//!
//! `cargo xtask check` (alias `cargo ci`) runs, in order and stopping at the
//! first failure:
//! 1. `cargo fmt --all --check`
//! 2. `cargo clippy --workspace --all-targets -- -D warnings`
//! 3. `cargo test --workspace`
//! 4. the dependency rule: no simulation crate depends on Bevy, wgpu, or winit,
//!    directly or transitively (ROADMAP invariant 2).

use std::process::{Command, ExitCode};
use std::time::Instant;

/// Plain-Rust crates that must never depend on the renderer.
const SIMULATION_CRATES: [&str; 6] = [
    "terra_core",
    "terra_terrain",
    "terra_celestial",
    "terra_climate",
    "terra_liquid",
    "terra_impact",
];

/// Package-name prefixes that mean a rendering or windowing dependency.
const FORBIDDEN_PREFIXES: [&str; 4] = ["bevy", "wgpu", "winit", "naga"];

const USAGE: &str = "usage: cargo xtask check    (alias: cargo ci)";

fn main() -> ExitCode {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let task = std::env::args().nth(1);
    match task.as_deref() {
        Some("check") | None => check(),
        Some(other) => {
            eprintln!("xtask: unknown task {other:?}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn check() -> ExitCode {
    let started = Instant::now();
    let steps: [(&str, &[&str]); 3] = [
        ("format", &["fmt", "--all", "--check"]),
        (
            "clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("test", &["test", "--workspace"]),
    ];
    for (name, args) in steps {
        let t = Instant::now();
        eprintln!("xtask: {name}: cargo {}", args.join(" "));
        let status = cargo().args(args).status();
        match status {
            Ok(s) if s.success() => {
                eprintln!("xtask: {name} passed in {:.1} s", t.elapsed().as_secs_f64());
            }
            Ok(s) => {
                eprintln!("xtask: {name} failed ({s})");
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("xtask: could not run cargo: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    eprintln!("xtask: dependency rule: simulation crates do not depend on rendering");
    for krate in SIMULATION_CRATES {
        let output = cargo()
            .args([
                "tree",
                "--package",
                krate,
                "--edges",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ])
            .output();
        let output = match output {
            Ok(o) if o.status.success() => o,
            Ok(o) => {
                eprintln!(
                    "xtask: cargo tree failed for {krate}: {}",
                    String::from_utf8_lossy(&o.stderr)
                );
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("xtask: could not run cargo tree: {e}");
                return ExitCode::FAILURE;
            }
        };
        let tree = String::from_utf8_lossy(&output.stdout);
        let offending: Vec<&str> = tree
            .lines()
            .filter(|line| FORBIDDEN_PREFIXES.iter().any(|p| line.starts_with(p)))
            .collect();
        if !offending.is_empty() {
            eprintln!(
                "xtask: {krate} depends on rendering crates: {}",
                offending.join(", ")
            );
            return ExitCode::FAILURE;
        }
    }
    eprintln!("xtask: dependency rule passed");
    eprintln!(
        "xtask: all checks passed in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    ExitCode::SUCCESS
}
