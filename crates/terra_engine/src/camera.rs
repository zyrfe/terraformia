//! The main camera and the rig that positions it from a 64-bit pose.

use bevy::prelude::*;
use bevy::transform::TransformSystems;
use terra_core::LookAtPose;

/// Marks the camera that renders the world.
#[derive(Component)]
pub struct MainCamera;

/// The main camera's pose in 64-bit. Scripts and controls write this; the engine
/// derives the camera's `Transform` from it.
#[derive(Component, Clone, Copy, Debug)]
pub struct CameraRig {
    pub pose: LookAtPose,
}

pub(crate) struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            apply_camera_rig.before(TransformSystems::Propagate),
        );
    }
}

/// S0 has no planet frame: the placeholder scene sits at the render-frame origin
/// and spans a few metres, so the pose converts straight to 32-bit. S1.3 replaces
/// this with camera-relative rendering, where the camera stays at the origin and
/// 64-bit anchors are offset by the camera position (ROADMAP invariant 3).
fn apply_camera_rig(mut cameras: Query<(&CameraRig, &mut Transform), Changed<CameraRig>>) {
    for (rig, mut transform) in &mut cameras {
        let pose = rig.pose;
        *transform = Transform::from_translation(pose.position.as_vec3())
            .looking_at(pose.target.as_vec3(), pose.up.as_vec3());
    }
}
