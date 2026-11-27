//! The debug overlay: a frame-time graph, a frame-time summary, and every
//! registered counter. F3 toggles it.
//!
//! Cost is kept low: the graph is drawn by one UI material from a 240-float
//! buffer updated each frame, the text is rebuilt four times a second, and nothing
//! runs while the overlay is hidden except the toggle check. The bench starts it
//! hidden and records whether it was shown.

use crate::frame_timing::HISTORY_LEN;
use crate::{Counters, EngineConfig, FrameTiming};
use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::ecs::schedule::SystemCondition;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::time::common_conditions::on_timer;
use std::fmt::Write as _;
use std::time::Duration;

pub const TOGGLE_KEY: KeyCode = KeyCode::F3;

/// Reference lines on the graph: the roadmap's mean and worst frame budgets.
/// Display only; the bench reads its budgets from `bench/budgets/`.
pub const MEAN_FRAME_BUDGET_MS: f32 = 16.7;
pub const WORST_FRAME_BUDGET_MS: f32 = 33.3;

const TEXT_REFRESH: Duration = Duration::from_millis(250);
const GRAPH_SIZE: Vec2 = Vec2::new(360.0, 72.0);
/// Graph range: 0.25 ms to 100 ms on a log scale.
const GRAPH_MIN_MS: f32 = 0.25;
const GRAPH_MAX_MS: f32 = 100.0;

/// Whether the overlay is shown. Write `visible` to show or hide it.
#[derive(Resource, Debug, Clone, Copy)]
pub struct DebugOverlay {
    pub visible: bool,
}

#[derive(Component)]
struct OverlayRoot;

#[derive(Component)]
struct OverlayHeader;

#[derive(Component)]
struct OverlayCounters;

#[derive(Resource)]
struct GraphValues(Handle<ShaderBuffer>);

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct FrameGraphMaterial {
    #[storage(0, read_only)]
    values: Handle<ShaderBuffer>,
    #[uniform(1)]
    config: FrameGraphConfig,
}

#[derive(Clone, Copy, Debug, ShaderType)]
struct FrameGraphConfig {
    min_log2: f32,
    max_log2: f32,
    mean_budget_ms: f32,
    worst_budget_ms: f32,
}

impl UiMaterial for FrameGraphMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://terra_engine/overlay/frame_graph.wesl".into()
    }
}

pub(crate) struct DebugOverlayPlugin;

impl Plugin for DebugOverlayPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "frame_graph.wesl");
        let visible = app
            .world()
            .get_resource::<EngineConfig>()
            .is_some_and(|c| c.overlay_visible);
        app.add_plugins(UiMaterialPlugin::<FrameGraphMaterial>::default())
            .insert_resource(DebugOverlay { visible })
            .add_systems(Startup, spawn_overlay)
            .add_systems(
                Update,
                (
                    toggle_overlay,
                    apply_visibility.run_if(resource_changed::<DebugOverlay>),
                    update_graph.run_if(overlay_visible),
                    update_text.run_if(overlay_visible.and_then(on_timer(TEXT_REFRESH))),
                )
                    .chain(),
            );
    }
}

fn overlay_visible(overlay: Res<DebugOverlay>) -> bool {
    overlay.visible
}

fn spawn_overlay(
    mut commands: Commands,
    overlay: Res<DebugOverlay>,
    config: Res<EngineConfig>,
    mut materials: ResMut<Assets<FrameGraphMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let values = buffers.add(ShaderBuffer::new(
        vec![0.0f32; HISTORY_LEN],
        RenderAssetUsages::default(),
    ));
    commands.insert_resource(GraphValues(values.clone()));
    let material = materials.add(FrameGraphMaterial {
        values,
        config: FrameGraphConfig {
            min_log2: GRAPH_MIN_MS.log2(),
            max_log2: GRAPH_MAX_MS.log2(),
            mean_budget_ms: MEAN_FRAME_BUDGET_MS,
            worst_budget_ms: WORST_FRAME_BUDGET_MS,
        },
    });

    let font = TextFont::from_font_size(13.0);
    // ASCII only: Bevy's default font is a subset without typographic glyphs.
    let caption = format!(
        "world {}, system {}, F3 hides\ngraph: log scale 0.25 to 100 ms, lines at {MEAN_FRAME_BUDGET_MS} and {WORST_FRAME_BUDGET_MS} ms",
        config.world_name, config.system_name
    );
    commands
        .spawn((
            Name::new("Debug overlay"),
            OverlayRoot,
            Node {
                position_type: PositionType::Absolute,
                top: px(8),
                left: px(8),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                padding: UiRect::all(px(8)),
                display: if overlay.visible {
                    Display::Flex
                } else {
                    Display::None
                },
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.65)),
            GlobalZIndex(i32::MAX - 16),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                OverlayHeader,
                Text::new("frame time ..."),
                font.clone(),
                TextColor(Color::WHITE),
                Pickable::IGNORE,
            ));
            root.spawn((
                Node {
                    width: px(GRAPH_SIZE.x),
                    height: px(GRAPH_SIZE.y),
                    ..default()
                },
                MaterialNode(material),
                Pickable::IGNORE,
            ));
            root.spawn((
                Text::new(caption),
                TextFont::from_font_size(11.0),
                TextColor(Color::srgb(0.7, 0.7, 0.7)),
                Pickable::IGNORE,
            ));
            root.spawn((
                OverlayCounters,
                Text::new(""),
                font,
                TextColor(Color::srgb(0.85, 0.95, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

fn toggle_overlay(keys: Res<ButtonInput<KeyCode>>, mut overlay: ResMut<DebugOverlay>) {
    if keys.just_pressed(TOGGLE_KEY) {
        overlay.visible = !overlay.visible;
    }
}

fn apply_visibility(overlay: Res<DebugOverlay>, mut root: Query<&mut Node, With<OverlayRoot>>) {
    for mut node in &mut root {
        node.display = if overlay.visible {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn update_graph(
    timing: Res<FrameTiming>,
    values: Res<GraphValues>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut scratch: Local<Vec<f32>>,
) {
    scratch.clear();
    scratch.extend(timing.history_ms());
    if let Some(mut buffer) = buffers.get_mut(&values.0) {
        buffer.clear();
        buffer.extend_from_slice(&scratch);
    }
}

fn update_text(
    timing: Res<FrameTiming>,
    counters: Res<Counters>,
    mut header: Query<&mut Text, (With<OverlayHeader>, Without<OverlayCounters>)>,
    mut counter_text: Query<&mut Text, (With<OverlayCounters>, Without<OverlayHeader>)>,
) {
    if let Ok(mut text) = header.single_mut() {
        text.0 = header_line(&timing);
    }
    if let Ok(mut text) = counter_text.single_mut() {
        text.0.clear();
        for (_, counter) in counters.iter() {
            let value = counter.value;
            let shown = if value.fract() == 0.0 && value.abs() < 1e15 {
                format!("{value:.0}")
            } else {
                format!("{value:.2}")
            };
            let _ = writeln!(text.0, "{:<24}{:>12} {}", counter.name, shown, counter.unit);
        }
        if text.0.ends_with('\n') {
            text.0.pop();
        }
    }
}

fn header_line(timing: &FrameTiming) -> String {
    let (mut sum, mut max, mut n) = (0.0f32, 0.0f32, 0u32);
    for ms in timing.history_ms().filter(|ms| *ms > 0.0) {
        sum += ms;
        max = max.max(ms);
        n += 1;
    }
    let last = timing
        .last_interval()
        .map_or(0.0, |d| d.as_secs_f32() * 1000.0);
    if n == 0 {
        return "frame time ...".into();
    }
    let mean = sum / n as f32;
    format!(
        "frame {last:6.2} ms   mean {mean:6.2}   max {max:6.2}   ({:.0} fps, last {n} frames)",
        1000.0 / mean
    )
}
