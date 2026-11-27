//! A registry of named counters that any stage can register and update, such as
//! "patches drawn" or "tasks pending". The debug overlay lists them, and the bench
//! records their minimum, mean, and maximum over a scenario.
//!
//! ```
//! # use bevy::prelude::*;
//! # use terra_engine::{CounterKind, Counters, CountersAppExt};
//! #[derive(Resource)]
//! struct PatchCounters { drawn: terra_engine::CounterId }
//!
//! let mut app = App::new();
//! app.init_resource::<Counters>();
//! let drawn = app.register_counter("patches drawn", "", CounterKind::PerFrame);
//! app.insert_resource(PatchCounters { drawn });
//! // In a system: counters.set(patch_counters.drawn, 1234.0);
//! ```

use bevy::prelude::*;
use std::borrow::Cow;

/// Counter names that more than one crate relies on.
pub mod names {
    /// Entities in the main world.
    pub const ENTITIES: &str = "entities";
    /// GPU memory allocated by this process, in MiB, where the backend reports it.
    pub const GPU_ALLOCATED: &str = "gpu allocated";
    /// Main-thread time spent on streaming and GPU uploads this frame, in ms.
    /// The bench evaluates the `main_thread_streaming_ms` budget from its
    /// per-frame maximum. Registered by the streaming work in S2.2.
    pub const MAIN_THREAD_STREAMING: &str = "main-thread streaming";
}

/// Handle to a registered counter. Cheap to copy and store in a resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CounterId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterKind {
    /// Holds its value until set again, such as "tasks pending".
    Gauge,
    /// Reset to zero at the start of every frame, such as "patches drawn".
    PerFrame,
}

#[derive(Clone, Debug)]
pub struct Counter {
    pub name: Cow<'static, str>,
    /// Display unit, such as "ms" or "MiB". Empty for plain counts.
    pub unit: &'static str,
    pub kind: CounterKind,
    pub value: f64,
}

#[derive(Resource, Default, Debug)]
pub struct Counters {
    counters: Vec<Counter>,
}

impl Counters {
    /// Registers a counter, or returns the existing one with the same name.
    ///
    /// # Panics
    /// If a counter with this name exists with a different kind or unit, since
    /// two stages would then be writing different things under one name.
    pub fn register(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        unit: &'static str,
        kind: CounterKind,
    ) -> CounterId {
        let name = name.into();
        if let Some(id) = self.find(&name) {
            let existing = &self.counters[id.0 as usize];
            assert!(
                existing.kind == kind && existing.unit == unit,
                "counter {name:?} registered twice with different kind or unit"
            );
            return id;
        }
        let id = CounterId(u32::try_from(self.counters.len()).expect("too many counters"));
        self.counters.push(Counter {
            name,
            unit,
            kind,
            value: 0.0,
        });
        id
    }

    pub fn find(&self, name: &str) -> Option<CounterId> {
        self.counters
            .iter()
            .position(|c| c.name == name)
            .map(|i| CounterId(i as u32))
    }

    pub fn set(&mut self, id: CounterId, value: f64) {
        self.counters[id.0 as usize].value = value;
    }

    pub fn add(&mut self, id: CounterId, delta: f64) {
        self.counters[id.0 as usize].value += delta;
    }

    pub fn get(&self, id: CounterId) -> f64 {
        self.counters[id.0 as usize].value
    }

    pub fn counter(&self, id: CounterId) -> &Counter {
        &self.counters[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.counters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counters.is_empty()
    }

    /// Counters in registration order.
    pub fn iter(&self) -> impl Iterator<Item = (CounterId, &Counter)> {
        self.counters
            .iter()
            .enumerate()
            .map(|(i, c)| (CounterId(i as u32), c))
    }

    /// Zeroes every [`CounterKind::PerFrame`] counter.
    pub fn reset_per_frame(&mut self) {
        for counter in &mut self.counters {
            if counter.kind == CounterKind::PerFrame {
                counter.value = 0.0;
            }
        }
    }
}

/// Registering counters while building the app.
pub trait CountersAppExt {
    fn register_counter(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        unit: &'static str,
        kind: CounterKind,
    ) -> CounterId;
}

impl CountersAppExt for App {
    fn register_counter(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        unit: &'static str,
        kind: CounterKind,
    ) -> CounterId {
        self.world_mut()
            .get_resource_or_init::<Counters>()
            .register(name, unit, kind)
    }
}

#[derive(Resource)]
struct EngineCounters {
    entities: CounterId,
    gpu_allocated: CounterId,
}

pub(crate) struct CountersPlugin;

impl Plugin for CountersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Counters>();
        let entities = app.register_counter(names::ENTITIES, "", CounterKind::Gauge);
        let gpu_allocated = app.register_counter(names::GPU_ALLOCATED, "MiB", CounterKind::Gauge);
        app.insert_resource(EngineCounters {
            entities,
            gpu_allocated,
        })
        .add_systems(
            First,
            reset_per_frame_counters.in_set(crate::FrameSystems::Reset),
        )
        .add_systems(
            Last,
            (count_entities, sample_gpu_allocated).run_if(bevy::time::common_conditions::on_timer(
                std::time::Duration::from_millis(500),
            )),
        );
    }
}

fn reset_per_frame_counters(mut counters: ResMut<Counters>) {
    counters.reset_per_frame();
}

/// Sums archetype sizes: proportional to the number of archetypes, not entities.
fn count_entities(
    archetypes: &bevy::ecs::archetype::Archetypes,
    ids: Res<EngineCounters>,
    mut counters: ResMut<Counters>,
) {
    let total: u64 = archetypes.iter().map(|a| a.len() as u64).sum();
    counters.set(ids.entities, total as f64);
}

fn sample_gpu_allocated(
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    ids: Res<EngineCounters>,
    mut counters: ResMut<Counters>,
) {
    if let Some(device) = device
        && let Some(bytes) = crate::gpu_memory::query(&device).allocated_bytes
    {
        counters.set(ids.gpu_allocated, bytes as f64 / (1024.0 * 1024.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_is_idempotent_by_name() {
        let mut c = Counters::default();
        let a = c.register("patches drawn", "", CounterKind::PerFrame);
        let b = c.register(String::from("patches drawn"), "", CounterKind::PerFrame);
        assert_eq!(a, b);
        assert_eq!(c.len(), 1);
        assert_eq!(c.find("patches drawn"), Some(a));
        assert_eq!(c.find("tasks pending"), None);
    }

    #[test]
    #[should_panic(expected = "different kind or unit")]
    fn conflicting_registration_panics() {
        let mut c = Counters::default();
        c.register("tasks pending", "", CounterKind::Gauge);
        c.register("tasks pending", "", CounterKind::PerFrame);
    }

    #[test]
    fn per_frame_counters_reset_and_gauges_hold() {
        let mut c = Counters::default();
        let drawn = c.register("patches drawn", "", CounterKind::PerFrame);
        let pending = c.register("tasks pending", "", CounterKind::Gauge);
        c.set(drawn, 10.0);
        c.add(drawn, 5.0);
        c.set(pending, 3.0);
        assert_eq!(c.get(drawn), 15.0);
        c.reset_per_frame();
        assert_eq!(c.get(drawn), 0.0);
        assert_eq!(c.get(pending), 3.0);
        let names: Vec<_> = c.iter().map(|(_, c)| c.name.as_ref()).collect();
        assert_eq!(names, ["patches drawn", "tasks pending"]);
    }
}
