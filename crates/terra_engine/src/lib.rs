//! Bevy plugins for Terraformia: the thin layer between the simulation crates and
//! the renderer.
//!
//! S0 provides the frame clock, the counter registry, the debug overlay, the
//! camera rig, render-target setup, and a placeholder test scene. Logic belongs in
//! the simulation crates; keep this crate thin (ROADMAP, "How to work a package").

pub mod camera;
pub mod config;
pub mod counters;
pub mod frame_timing;
pub mod gpu_memory;
pub mod overlay;
pub mod paths;
pub mod scene;
pub mod version;
pub mod view;

use bevy::prelude::*;

pub use camera::{CameraRig, MainCamera};
pub use config::{EngineConfig, PlatformSettings, default_plugins};
pub use counters::{CounterId, CounterKind, Counters, CountersAppExt};
pub use frame_timing::{FrameSystems, FrameTiming};
pub use overlay::DebugOverlay;
pub use view::SceneTarget;

// The engine wires every simulation crate into Bevy. These are declared now so the
// dependency graph has its intended shape; remove a line once the crate is used.
use terra_climate as _;
use terra_impact as _;
use terra_liquid as _;
use terra_terrain as _;

/// Everything the engine adds on top of Bevy's default plugins.
pub struct EnginePlugin {
    pub config: EngineConfig,
}

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.config.clone()).add_plugins((
            frame_timing::FrameTimingPlugin,
            counters::CountersPlugin,
            camera::CameraPlugin,
            view::ViewPlugin,
            scene::PlaceholderScenePlugin,
            overlay::DebugOverlayPlugin,
        ));
    }
}
