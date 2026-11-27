//! Engine configuration, and the Bevy default plugins configured for a platform.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};
use std::path::PathBuf;
use terra_celestial::SystemPreset;
use terra_core::{LookAtPose, WorldPreset};

/// What the engine shows, and how. Inserted as a resource by [`crate::EnginePlugin`].
#[derive(Resource, Clone, Debug)]
pub struct EngineConfig {
    pub world_name: String,
    pub world: WorldPreset,
    pub system_name: String,
    pub system: SystemPreset,
    /// `None` renders the main camera straight to the window. `Some(size)` renders
    /// it to an offscreen image of exactly `size` pixels, which is then shown
    /// scaled in the window. The bench uses this so the rendered pixel count does
    /// not depend on the display.
    pub render_resolution: Option<UVec2>,
    /// Whether the debug overlay starts visible. F3 toggles it.
    pub overlay_visible: bool,
    pub initial_camera: LookAtPose,
}

/// Window, threading, and asset settings applied to Bevy's default plugins.
#[derive(Clone, Debug)]
pub struct PlatformSettings {
    pub title: String,
    /// Requested window size. Bevy treats this as physical pixels at creation and
    /// the OS applies its scale factor, so on a Retina display the window opens at
    /// this many points.
    pub window_size: UVec2,
    /// `false` presents without waiting for the display (`AutoNoVsync`), so frame
    /// intervals measure cost rather than the refresh rate.
    pub vsync: bool,
    /// Total threads across Bevy's compute, async-compute, and IO pools. `None`
    /// uses Bevy's default, one per logical core.
    pub worker_threads: Option<usize>,
    pub asset_root: PathBuf,
}

/// Bevy's default plugins, configured from `settings`.
pub fn default_plugins(settings: &PlatformSettings) -> PluginGroupBuilder {
    let task_pool_options = match settings.worker_threads {
        Some(n) => TaskPoolOptions::with_num_threads(n),
        None => TaskPoolOptions::default(),
    };
    DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: settings.title.clone(),
                resolution: WindowResolution::new(settings.window_size.x, settings.window_size.y),
                present_mode: if settings.vsync {
                    PresentMode::AutoVsync
                } else {
                    PresentMode::AutoNoVsync
                },
                ..default()
            }),
            ..default()
        })
        .set(TaskPoolPlugin { task_pool_options })
        .set(AssetPlugin {
            file_path: settings.asset_root.to_string_lossy().into_owned(),
            ..default()
        })
}
