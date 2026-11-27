//! A placeholder scene: just enough geometry and light that a screenshot proves
//! rendering works and shows the camera moved. Replaced by the globe in S1.3.

use bevy::prelude::*;

/// Marks the placeholder scene's entities.
#[derive(Component)]
pub struct PlaceholderScene;

pub(crate) struct PlaceholderScenePlugin;

impl Plugin for PlaceholderScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.42, 0.55, 0.72)))
            .insert_resource(GlobalAmbientLight {
                color: Color::WHITE,
                brightness: 400.0,
                ..default()
            })
            .add_systems(Startup, spawn_placeholder_scene);
    }
}

fn spawn_placeholder_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ground = materials.add(StandardMaterial {
        base_color: Color::srgb(0.36, 0.40, 0.33),
        perceptual_roughness: 0.95,
        ..default()
    });
    commands.spawn((
        Name::new("Ground"),
        PlaceholderScene,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(12.0, 12.0))),
        MeshMaterial3d(ground),
    ));

    // Three distinct shapes, so the direction of view is obvious in a screenshot.
    let shapes: [(&str, Mesh, Color, Vec3); 3] = [
        (
            "Cube",
            Cuboid::new(1.0, 1.0, 1.0).into(),
            Color::srgb_u8(124, 144, 255),
            Vec3::new(0.0, 0.5, 0.0),
        ),
        (
            "Sphere",
            Sphere::new(0.45).mesh().uv(48, 24),
            Color::srgb_u8(235, 140, 60),
            Vec3::new(1.6, 0.45, 0.6),
        ),
        (
            "Pillar",
            Cuboid::new(0.4, 2.0, 0.4).into(),
            Color::srgb_u8(230, 230, 225),
            Vec3::new(-1.2, 1.0, -1.4),
        ),
    ];
    for (name, mesh, color, position) in shapes {
        commands.spawn((
            Name::new(name),
            PlaceholderScene,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                perceptual_roughness: 0.6,
                ..default()
            })),
            Transform::from_translation(position),
        ));
    }

    commands.spawn((
        Name::new("Sun"),
        PlaceholderScene,
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 7.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
