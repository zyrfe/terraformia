//! Where the main camera renders: straight to the window, or to an offscreen
//! image of a fixed size that a second camera shows in the window.

use crate::{CameraRig, EngineConfig, MainCamera};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::IsDefaultUiCamera;

/// The offscreen image the main camera renders to, when
/// [`EngineConfig::render_resolution`] is set.
#[derive(Resource, Clone, Debug)]
pub struct SceneTarget {
    pub image: Handle<Image>,
    pub size: UVec2,
}

/// The camera that shows [`SceneTarget`] in the window and draws the UI over it.
#[derive(Component)]
pub struct PresentCamera;

pub(crate) struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_cameras);
    }
}

fn spawn_cameras(
    mut commands: Commands,
    config: Res<EngineConfig>,
    mut images: ResMut<Assets<Image>>,
) {
    let pose = config.initial_camera;
    let transform = Transform::from_translation(pose.position.as_vec3())
        .looking_at(pose.target.as_vec3(), pose.up.as_vec3());
    let main = commands
        .spawn((
            Name::new("Main camera"),
            Camera3d::default(),
            MainCamera,
            CameraRig { pose },
            transform,
        ))
        .id();

    let Some(size) = config.render_resolution else {
        commands.entity(main).insert(IsDefaultUiCamera);
        return;
    };

    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    // A render target needs no initial pixels and the main world never reads it,
    // so keep no CPU copy (33 MB at 3840x2160).
    image.data = None;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let handle = images.add(image);
    commands
        .entity(main)
        .insert(RenderTarget::Image(handle.clone().into()));
    commands.insert_resource(SceneTarget {
        image: handle.clone(),
        size,
    });

    let present = commands
        .spawn((
            Name::new("Present camera"),
            Camera2d,
            Camera {
                order: 1,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            Msaa::Off,
            IsDefaultUiCamera,
            PresentCamera,
        ))
        .id();
    commands.spawn((
        Name::new("Scene image"),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        ImageNode::new(handle),
        GlobalZIndex(i32::MIN),
        UiTargetCamera(present),
    ));
}
