//! Terraformia.
//!
//! ```text
//! cargo run                       # the placeholder scene
//! cargo run -- --overlay          # with the debug overlay shown (F3 toggles)
//! cargo run -- --world placeholder --system placeholder
//! cargo run -- --exit-after 5     # quit after five seconds (smoke test)
//! ```

use bevy::prelude::*;
use std::path::Path;
use std::process::ExitCode;
use terra_celestial::SystemPreset;
use terra_core::{DVec3, LookAtPose, WorldPreset};
use terra_engine::{EngineConfig, EnginePlugin, PlatformSettings, paths};

const USAGE: &str = "usage: terraformia [--world NAME] [--system NAME] [--overlay] [--no-vsync] [--exit-after SECONDS]";

/// Quit once this much real time has passed.
#[derive(Resource)]
struct ExitAfter(f64);

fn main() -> ExitCode {
    match run() {
        Ok(exit) => match exit {
            AppExit::Success => ExitCode::SUCCESS,
            AppExit::Error(code) => ExitCode::from(code.get()),
        },
        Err(message) => {
            eprintln!("terraformia: {message}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<AppExit, String> {
    let mut world_name = String::from("placeholder");
    let mut system_name = String::from("placeholder");
    let mut overlay = false;
    let mut vsync = true;
    let mut exit_after = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--world" => world_name = args.next().ok_or("--world needs a name")?,
            "--system" => system_name = args.next().ok_or("--system needs a name")?,
            "--overlay" => overlay = true,
            "--no-vsync" => vsync = false,
            "--exit-after" => {
                let value = args
                    .next()
                    .ok_or("--exit-after needs a number of seconds")?;
                let seconds: f64 = value
                    .parse()
                    .ok()
                    .filter(|s: &f64| s.is_finite() && *s >= 0.0)
                    .ok_or_else(|| format!("--exit-after: {value:?} is not a number of seconds"))?;
                exit_after = Some(seconds);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(AppExit::Success);
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }

    let root = paths::workspace_root();
    let world = WorldPreset::from_ron(&read(
        &root.join(format!("assets/worlds/{world_name}.ron")),
    )?)
    .map_err(|e| e.to_string())?;
    let system = SystemPreset::from_ron(&read(
        &root.join(format!("assets/systems/{system_name}.ron")),
    )?)
    .map_err(|e| e.to_string())?;

    let platform = PlatformSettings {
        title: "Terraformia".into(),
        window_size: UVec2::new(1280, 720),
        vsync,
        worker_threads: None,
        asset_root: paths::assets_dir(&root),
    };
    let config = EngineConfig {
        world_name,
        world,
        system_name,
        system,
        render_resolution: None,
        overlay_visible: overlay,
        initial_camera: LookAtPose::new(
            DVec3::new(6.0, 4.0, 6.0),
            DVec3::new(0.0, 0.5, 0.0),
            DVec3::Y,
        ),
    };
    info!("press F3 to toggle the debug overlay");
    let mut app = App::new();
    app.add_plugins(terra_engine::default_plugins(&platform))
        .add_plugins(EnginePlugin { config });
    if let Some(seconds) = exit_after {
        app.insert_resource(ExitAfter(seconds))
            .add_systems(Update, exit_after_timeout);
    }
    Ok(app.run())
}

fn exit_after_timeout(
    limit: Res<ExitAfter>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    if time.elapsed_secs_f64() >= limit.0 {
        exit.write(AppExit::Success);
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}
