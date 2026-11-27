//! The JSON report written at the end of every run.
//!
//! Schema version 1. Frame data is stored as parallel columns, one entry per
//! recorded frame, so a 20,000-frame run stays a few hundred kilobytes.

use crate::budget::BudgetResult;
use crate::machine::Machine;
use crate::stats::FrameStats;
use serde::{Serialize, Serializer};

pub const SCHEMA_VERSION: u32 = 1;

/// Serializes its contents on one line, even inside pretty-printed JSON, so long
/// numeric columns do not take one line per value.
#[derive(Debug, Clone)]
pub struct Compact<T>(pub T);

impl<T: Serialize> Serialize for Compact<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde_json::value::to_raw_value(&self.0)
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub schema_version: u32,
    /// `pass`, `fail` (a budget was exceeded), or `error` (the run did not complete).
    pub result: &'static str,
    /// True for baseline-proxy runs and debug builds. Provisional results do not
    /// confirm a budget on baseline hardware.
    pub provisional: bool,
    pub provisional_reasons: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub scenario: ScenarioInfo,
    pub run: RunInfo,
    pub config: ConfigInfo,
    pub machine: Machine,
    pub budgets: Vec<BudgetResult>,
    /// Budgets with no measurement in this run.
    pub unmeasured: Vec<String>,
    pub frames: FramesInfo,
    pub memory: MemoryInfo,
    pub captures: Vec<CaptureInfo>,
    pub counters: Vec<CounterStats>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioInfo {
    pub name: String,
    pub file: String,
    pub description: String,
    pub world: String,
    pub system: String,
    pub planned_seconds: f64,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunInfo {
    pub started_utc: String,
    pub wall_seconds: f64,
    /// Seconds from process start to the first frame.
    pub startup_seconds: f64,
    pub build_profile: &'static str,
    pub crate_version: &'static str,
    pub bevy_version: &'static str,
    pub wgpu_version: &'static str,
    pub git_commit: Option<String>,
    pub git_dirty: Option<bool>,
    pub command_line: Vec<String>,
    /// Competing work on the machine during the run.
    pub contention: Contention,
}

#[derive(Debug, Clone, Serialize)]
pub struct Contention {
    /// One-, five-, and fifteen-minute load averages when the first frame started.
    pub load_average_start: Option<[f64; 3]>,
    pub load_average_end: Option<[f64; 3]>,
    pub logical_cores: usize,
    /// Times this process was preempted between the first frame and the end.
    pub involuntary_context_switches: Option<u64>,
    pub involuntary_context_switches_per_second: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfigInfo {
    pub proxy: ProxyInfo,
    pub render_resolution: (u32, u32),
    pub render_target: &'static str,
    /// Window size in physical pixels at the first measured frame, and at the end.
    pub window_physical_start: Option<(u32, u32)>,
    pub window_physical: Option<(u32, u32)>,
    /// Resize events during the run. The scene renders offscreen at a fixed
    /// size, but presentation cost follows the window.
    pub window_resizes: usize,
    pub window_scale_factor: Option<f32>,
    pub present_mode: String,
    pub msaa_samples: u32,
    pub worker_threads: WorkerThreads,
    pub overlay_visible_at_start: bool,
    /// Measured frames during which the overlay was visible.
    pub overlay_visible_frames: usize,
    pub budgets_file: String,
    pub budget_overrides: Vec<String>,
    pub gpu_ballast_mib: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProxyInfo {
    pub enabled: bool,
    /// What proxy mode changes, as applied in this run.
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkerThreads {
    /// The cap requested, if any.
    pub cap: Option<usize>,
    pub compute: usize,
    pub async_compute: usize,
    pub io: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FramesInfo {
    pub recorded: usize,
    pub warmup: usize,
    pub measured: usize,
    pub excluded_capture: usize,
    /// How the excluded frames were chosen.
    pub exclusion_rule: String,
    /// Over measured frames: the basis for the frame budgets.
    pub measured_stats: Option<FrameStats>,
    pub warmup_stats: Option<FrameStats>,
    pub capture_stats: Option<FrameStats>,
    pub steps: Vec<StepStats>,
    /// Measured frames while the OS reported the window occluded. Rendering of an
    /// occluded window may be throttled, which makes frame times meaningless.
    pub occluded_frames: usize,
    pub unfocused_frames: usize,
    /// Whether the preallocated frame buffer had to grow during the run.
    pub buffer_grew: bool,
    pub columns: FrameColumns,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepStats {
    pub step: usize,
    pub kind: &'static str,
    pub label: String,
    pub frames: usize,
    pub measured: Option<FrameStats>,
}

/// One entry per recorded frame, in order.
#[derive(Debug, Clone, Serialize)]
pub struct FrameColumns {
    /// Frame start to next frame start, ms.
    pub interval_ms: Compact<Vec<f32>>,
    /// Main schedule only (`First` to `Last`), ms. The remainder of the interval
    /// is waiting on the render thread, extraction, and presentation.
    pub main_schedule_ms: Compact<Vec<f32>>,
    /// Index into the scenario's steps.
    pub step: Compact<Vec<u16>>,
    /// 0 warm-up, 1 measured, 2 excluded around a capture.
    pub class: Compact<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryInfo {
    pub method: &'static str,
    pub gpu_coverage: &'static str,
    /// The figure compared with the memory budget: the highest process memory
    /// sampled outside capture windows (plus GPU bytes where the process figure
    /// excludes them).
    pub peak_bytes: Option<u64>,
    pub peak_mib: Option<f64>,
    /// Frame at which `peak_bytes` was sampled.
    pub peak_frame: Option<usize>,
    /// The OS's own lifetime peak. Includes startup before the first frame and
    /// the harness's capture buffers.
    pub lifetime_peak_bytes: Option<u64>,
    pub gpu_method: &'static str,
    pub gpu_peak_bytes: Option<u64>,
    pub samples: usize,
    pub sampled_every_frame: bool,
    pub mean_sample_cost_us: f64,
    /// (seconds since the first frame, process MiB, GPU MiB), about ten per second.
    pub timeline: Compact<Vec<(f64, f64, Option<f64>)>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureInfo {
    pub name: String,
    pub source: crate::scenario::CaptureSource,
    pub file: String,
    pub step: usize,
    pub width: u32,
    pub height: u32,
    /// Frame on which the screenshot was requested.
    pub requested_frame: usize,
    /// Frame on which the image arrived and was encoded.
    pub arrived_frame: usize,
    /// First and last frame excluded from pass/fail for this capture.
    pub excluded_frames: (usize, usize),
    pub encode_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CounterStats {
    pub name: String,
    pub unit: &'static str,
    pub kind: &'static str,
    /// Over measured frames.
    pub min: f64,
    pub mean: f64,
    pub max: f64,
    pub last: f64,
}
