//! The frame clock: one wall-clock timestamp at the start of every frame.
//!
//! The interval between two consecutive frame starts is the frame time. With
//! pipelined rendering, a main-world update overlaps the previous frame's render,
//! and the loop blocks on the render thread and on swapchain back-pressure, so in
//! steady state this interval is the real throughput cost of a frame: CPU, render
//! thread, and GPU, whichever binds. It only means cost when presentation does not
//! wait for vsync (see [`crate::PlatformSettings::vsync`]).
//!
//! The overlay graph and the bench both read this resource, so they agree.

use bevy::prelude::*;
use bevy::time::TimeSystems;
use std::time::{Duration, Instant};

/// Number of recent frame intervals kept for the overlay graph.
pub const HISTORY_LEN: usize = 240;

/// Ordering of the engine's per-frame bookkeeping in [`First`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSystems {
    /// Takes the frame-start timestamp.
    Begin,
    /// Reads the finished previous frame: interval, counters. The bench records here.
    Record,
    /// Resets per-frame counters for the new frame.
    Reset,
}

#[derive(Resource, Debug)]
pub struct FrameTiming {
    frame: u64,
    frame_start: Instant,
    started: bool,
    last_interval: Option<Duration>,
    last_main_schedule: Option<Duration>,
    history_ms: [f32; HISTORY_LEN],
    history_head: usize,
}

impl Default for FrameTiming {
    fn default() -> Self {
        Self {
            frame: 0,
            frame_start: Instant::now(),
            started: false,
            last_interval: None,
            last_main_schedule: None,
            history_ms: [0.0; HISTORY_LEN],
            history_head: 0,
        }
    }
}

impl FrameTiming {
    /// Index of the current frame, counting from 0.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// Wall-clock start of the current frame.
    pub fn frame_start(&self) -> Instant {
        self.frame_start
    }

    /// Interval from the previous frame's start to this frame's start: the
    /// previous frame's time. `None` on the first frame.
    pub fn last_interval(&self) -> Option<Duration> {
        self.last_interval
    }

    /// How long the previous frame's main schedule ran, from the start of
    /// [`First`] to the end of [`Last`]. The rest of the interval is spent waiting
    /// for the render thread, extraction, and presentation.
    pub fn last_main_schedule(&self) -> Option<Duration> {
        self.last_main_schedule
    }

    /// The last [`HISTORY_LEN`] intervals in milliseconds, oldest first. Slots
    /// before the first frames are zero.
    pub fn history_ms(&self) -> impl Iterator<Item = f32> + '_ {
        let (newer, older) = self.history_ms.split_at(self.history_head);
        older.iter().chain(newer.iter()).copied()
    }

    fn begin(&mut self, now: Instant) {
        if self.started {
            let interval = now.saturating_duration_since(self.frame_start);
            self.last_interval = Some(interval);
            self.history_ms[self.history_head] = interval.as_secs_f32() * 1000.0;
            self.history_head = (self.history_head + 1) % HISTORY_LEN;
            self.frame += 1;
        }
        self.started = true;
        self.frame_start = now;
    }

    fn end_main_schedule(&mut self, now: Instant) {
        self.last_main_schedule = Some(now.saturating_duration_since(self.frame_start));
    }
}

pub(crate) struct FrameTimingPlugin;

impl Plugin for FrameTimingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameTiming>()
            .configure_sets(
                First,
                (
                    FrameSystems::Begin,
                    FrameSystems::Record,
                    FrameSystems::Reset,
                )
                    .chain()
                    .before(TimeSystems),
            )
            .add_systems(First, begin_frame.in_set(FrameSystems::Begin))
            .add_systems(Last, end_main_schedule);
    }
}

fn begin_frame(mut timing: ResMut<FrameTiming>) {
    timing.begin(Instant::now());
}

fn end_main_schedule(mut timing: ResMut<FrameTiming>) {
    timing.end_main_schedule(Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_and_history_are_in_order() {
        let mut t = FrameTiming::default();
        let start = Instant::now();
        t.begin(start);
        assert_eq!(t.last_interval(), None);
        assert_eq!(t.frame(), 0);
        for i in 1..=(HISTORY_LEN as u64 + 3) {
            t.begin(start + Duration::from_millis(i * (i + 1) / 2));
        }
        assert_eq!(t.frame(), HISTORY_LEN as u64 + 3);
        // The newest interval is the last frame's: i milliseconds for frame i.
        assert_eq!(
            t.last_interval(),
            Some(Duration::from_millis(HISTORY_LEN as u64 + 3))
        );
        let history: Vec<f32> = t.history_ms().collect();
        assert_eq!(history.len(), HISTORY_LEN);
        assert!(history.windows(2).all(|w| w[0] < w[1]), "oldest first");
        assert_eq!(*history.last().unwrap(), (HISTORY_LEN + 3) as f32);
    }
}
