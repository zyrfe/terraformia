//! The Bevy side of the bench: plays a scenario's timeline inside the app,
//! records every frame, takes screenshots, and writes the report when the
//! scenario ends.
//!
//! Each frame:
//! 1. `First` ([`FrameSystems::Record`]): the previous frame's interval and main
//!    schedule time are appended to preallocated columns, with the class and step
//!    the timeline gave that frame. Memory and counters are sampled.
//! 2. `PreUpdate`, before input processing: the timeline advances to this frame's
//!    start time, scripted input is injected as if from the OS, a screenshot is
//!    requested if a capture step was reached, and the camera rig is posed.
//! 3. When a screenshot arrives, its observer encodes the PNG synchronously.
//!    Every frame from the request until [`POST_CAPTURE_FRAMES`] after encoding is
//!    classed as capture and excluded from pass/fail.

use crate::budget::{self, Budgets, Measurements, Status};
use crate::contention;
use crate::machine::{Gpu, Machine};
use crate::memory;
use crate::report::{
    CaptureInfo, Compact, ConfigInfo, Contention, CounterStats, FrameColumns, FramesInfo,
    MemoryInfo, ProxyInfo, Report, RunInfo, SCHEMA_VERSION, ScenarioInfo, StepStats, WorkerThreads,
};
use crate::scenario::{
    CaptureSource, Frame, FrameClass, InputAction, Scenario, Timeline, TimelineEvent,
};
use crate::stats::frame_stats;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice, RenderQueue};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool};
use bevy::window::{PrimaryWindow, WindowOccluded, WindowResized};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use terra_engine::counters::names;
use terra_engine::gpu_memory;
use terra_engine::{
    CameraRig, CounterKind, Counters, DebugOverlay, FrameSystems, FrameTiming, MainCamera,
    SceneTarget,
};

/// Frames still excluded after a capture's image is written, so the pipelined
/// renderer and the frame clock settle before measurement resumes.
pub const POST_CAPTURE_FRAMES: u32 = 3;
/// A screenshot that has not arrived after this long fails the run.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(20);
/// Frames per second assumed when preallocating the frame columns.
const PREALLOCATE_FPS: f64 = 4000.0;
/// How often GPU memory and the memory timeline are sampled.
const SLOW_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);

/// Everything a run needs, prepared by the command line before the app starts.
#[derive(Clone)]
pub struct BenchSettings {
    pub scenario_name: String,
    pub scenario_file: PathBuf,
    pub scenario: Scenario,
    pub budgets: Budgets,
    pub budgets_file: PathBuf,
    pub budget_overrides: Vec<String>,
    pub proxy: bool,
    pub worker_cap: Option<usize>,
    pub render_resolution: UVec2,
    pub out_dir: PathBuf,
    pub gpu_ballast_mib: u32,
    pub overlay_at_start: bool,
    pub machine: Machine,
    pub started_utc: String,
    pub process_start: Instant,
    pub command_line: Vec<String>,
    pub git_commit: Option<String>,
    pub git_dirty: Option<bool>,
}

pub struct BenchPlugin {
    pub settings: BenchSettings,
}

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        let settings = self.settings.clone();
        let planned = settings.scenario.planned_seconds();
        let capacity = (planned * PREALLOCATE_FPS).ceil() as usize + 1024;
        app.insert_resource(Bench {
            timeline: Timeline::new(&settings.scenario),
            recorder: Recorder::with_capacity(capacity),
            memory: MemoryTracker::default(),
            counters: Vec::new(),
            run_start: None,
            contention_start: None,
            current: None,
            pending_releases: Vec::new(),
            events: Vec::with_capacity(8),
            capture: CaptureState::Idle,
            captures: Vec::new(),
            occluded: false,
            occluded_frames: 0,
            unfocused_frames: 0,
            overlay_frames: 0,
            window_start: None,
            window_resizes: 0,
            finished: false,
            done: false,
            error: None,
            deadline_seconds: planned * 2.0 + 60.0,
            settings,
        })
        .add_systems(Startup, allocate_gpu_ballast)
        .add_systems(
            First,
            (record_previous_frame, finish_run)
                .chain()
                .in_set(FrameSystems::Record),
        )
        .add_systems(PreUpdate, drive_scenario.before(InputSystems))
        .add_systems(Update, track_window);
    }
}

#[derive(Resource)]
struct Bench {
    settings: BenchSettings,
    timeline: Timeline,
    recorder: Recorder,
    memory: MemoryTracker,
    counters: Vec<CounterAggregate>,
    run_start: Option<Instant>,
    /// Load average and involuntary context switches when the first frame started.
    contention_start: Option<(Option<[f64; 3]>, Option<u64>)>,
    /// The class and step of the frame now running, recorded at the next frame start.
    current: Option<(u16, FrameClass)>,
    pending_releases: Vec<InputAction>,
    events: Vec<TimelineEvent>,
    capture: CaptureState,
    captures: Vec<CaptureInfo>,
    occluded: bool,
    occluded_frames: usize,
    unfocused_frames: usize,
    overlay_frames: usize,
    /// Window size in physical pixels at the first measured frame.
    window_start: Option<UVec2>,
    /// Resize events after the first frame. A resize changes presentation cost.
    window_resizes: usize,
    /// The timeline has ended; the report is written at the next frame start.
    finished: bool,
    done: bool,
    error: Option<String>,
    deadline_seconds: f64,
}

#[derive(Debug, Clone, Copy)]
enum CaptureState {
    Idle,
    Waiting { since: Instant },
    Arrived { frames_left: u32 },
}

/// Frame columns, preallocated so recording never allocates mid-run.
struct Recorder {
    interval_ms: Vec<f32>,
    main_schedule_ms: Vec<f32>,
    step: Vec<u16>,
    class: Vec<u8>,
    grew: bool,
}

impl Recorder {
    fn with_capacity(n: usize) -> Self {
        Self {
            interval_ms: Vec::with_capacity(n),
            main_schedule_ms: Vec::with_capacity(n),
            step: Vec::with_capacity(n),
            class: Vec::with_capacity(n),
            grew: false,
        }
    }

    fn len(&self) -> usize {
        self.interval_ms.len()
    }

    fn push(&mut self, interval_ms: f32, main_ms: f32, step: u16, class: FrameClass) {
        if self.interval_ms.len() == self.interval_ms.capacity() {
            self.grew = true;
        }
        self.interval_ms.push(interval_ms);
        self.main_schedule_ms.push(main_ms);
        self.step.push(step);
        self.class.push(class as u8);
    }

    fn intervals_where(&self, class: FrameClass) -> Vec<f32> {
        self.interval_ms
            .iter()
            .zip(&self.class)
            .filter(|(_, c)| **c == class as u8)
            .map(|(v, _)| *v)
            .collect()
    }
}

#[derive(Default)]
struct MemoryTracker {
    samples: usize,
    sample_cost: Duration,
    last_slow_sample: Option<Instant>,
    gpu_bytes: Option<u64>,
    gpu_method: &'static str,
    gpu_peak: Option<u64>,
    /// Highest budget figure outside capture windows, and the frame it was seen.
    peak: Option<(u64, usize)>,
    lifetime_peak: Option<u64>,
    timeline: Vec<(f64, f64, Option<f64>)>,
}

#[derive(Clone, Copy)]
struct CounterAggregate {
    min: f64,
    max: f64,
    sum: f64,
    n: u64,
}

impl Default for CounterAggregate {
    fn default() -> Self {
        Self {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            sum: 0.0,
            n: 0,
        }
    }
}

#[derive(Resource)]
struct GpuBallast(
    #[allow(dead_code, reason = "held only to keep the allocation alive")] Vec<Buffer>,
);

/// Optional self-test: allocate and clear GPU buffers, so a run can show whether
/// the memory measurement sees GPU allocations on this platform.
fn allocate_gpu_ballast(
    mut commands: Commands,
    bench: Res<Bench>,
    device: Option<Res<RenderDevice>>,
    queue: Option<Res<RenderQueue>>,
) {
    let mib = u64::from(bench.settings.gpu_ballast_mib);
    let (Some(device), Some(queue)) = (device, queue) else {
        return;
    };
    if mib == 0 {
        return;
    }
    const CHUNK_MIB: u64 = 64;
    let mut buffers = Vec::new();
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut remaining = mib;
    while remaining > 0 {
        let size = remaining.min(CHUNK_MIB) << 20;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("bench gpu ballast"),
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.clear_buffer(&buffer, 0, None);
        buffers.push(buffer);
        remaining -= size >> 20;
    }
    queue.submit([encoder.finish()]);
    info!(
        "allocated {mib} MiB of GPU ballast in {} buffers",
        buffers.len()
    );
    commands.insert_resource(GpuBallast(buffers));
}

fn record_previous_frame(
    mut bench: ResMut<Bench>,
    timing: Res<FrameTiming>,
    counters: Res<Counters>,
    overlay: Res<DebugOverlay>,
    device: Option<Res<RenderDevice>>,
) {
    let Some((step, class)) = bench.current.take() else {
        return;
    };
    let ms = |d: Option<Duration>| d.map_or(0.0, |d| d.as_secs_f32() * 1000.0);
    let frame = bench.recorder.len();
    let interval = ms(timing.last_interval());
    let main = ms(timing.last_main_schedule());
    bench.recorder.push(interval, main, step, class);

    if class == FrameClass::Measured {
        if bench.occluded {
            bench.occluded_frames += 1;
        }
        if overlay.visible {
            bench.overlay_frames += 1;
        }
        if bench.counters.len() < counters.len() {
            bench
                .counters
                .resize(counters.len(), CounterAggregate::default());
        }
        for (i, (_, counter)) in counters.iter().enumerate() {
            let agg = &mut bench.counters[i];
            agg.min = agg.min.min(counter.value);
            agg.max = agg.max.max(counter.value);
            agg.sum += counter.value;
            agg.n += 1;
        }
    }

    // Memory. The frame clock has already been read, so sampling here does not
    // lengthen the interval just recorded; its cost lands in the next one and is
    // reported as `mean_sample_cost_us`.
    let now = Instant::now();
    let slow_due = bench
        .memory
        .last_slow_sample
        .is_none_or(|t| now.duration_since(t) >= SLOW_SAMPLE_INTERVAL);
    if slow_due && let Some(device) = &device {
        let gpu = gpu_memory::query(device);
        bench.memory.gpu_method = gpu.method;
        bench.memory.gpu_bytes = gpu.allocated_bytes;
        if let Some(bytes) = gpu.allocated_bytes {
            bench.memory.gpu_peak = Some(bench.memory.gpu_peak.unwrap_or(0).max(bytes));
        }
    }
    if memory::METHOD.every_frame || slow_due {
        let t0 = Instant::now();
        let sample = memory::sample();
        let cost = t0.elapsed();
        let tracker = &mut bench.memory;
        tracker.samples += 1;
        tracker.sample_cost += cost;
        if let Some(sample) = sample {
            tracker.lifetime_peak = sample.lifetime_peak_bytes;
            let budget_bytes = if memory::METHOD.includes_gpu {
                sample.current_bytes
            } else {
                sample.current_bytes + tracker.gpu_bytes.unwrap_or(0)
            };
            if class != FrameClass::Capture && tracker.peak.is_none_or(|(p, _)| budget_bytes > p) {
                tracker.peak = Some((budget_bytes, frame));
            }
            if slow_due {
                let mib = |b: u64| b as f64 / f64::from(1u32 << 20);
                let t = bench
                    .run_start
                    .map_or(0.0, |s| now.duration_since(s).as_secs_f64());
                let gpu = bench.memory.gpu_bytes.map(mib);
                bench
                    .memory
                    .timeline
                    .push((t, mib(sample.current_bytes), gpu));
            }
        }
    }
    if slow_due {
        bench.memory.last_slow_sample = Some(now);
    }
}

fn drive_scenario(
    mut commands: Commands,
    mut bench: ResMut<Bench>,
    timing: Res<FrameTiming>,
    target: Option<Res<SceneTarget>>,
    window: Option<Single<Entity, With<PrimaryWindow>>>,
    mut rig: Query<&mut CameraRig, With<MainCamera>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut buttons: MessageWriter<MouseButtonInput>,
    mut motion: MessageWriter<MouseMotion>,
    mut wheel: MessageWriter<MouseWheel>,
) {
    if bench.finished || bench.done {
        return;
    }
    let frame_start = timing.frame_start();
    if bench.run_start.is_none() {
        bench.contention_start = Some((
            contention::load_average(),
            contention::involuntary_context_switches(),
        ));
    }
    let run_start = *bench.run_start.get_or_insert(frame_start);
    let now = frame_start.duration_since(run_start).as_secs_f64();
    let window = window.map(|w| *w);
    let bench = &mut *bench;

    if now > bench.deadline_seconds {
        bench.error = Some(format!(
            "the run exceeded its time limit of {:.0} s",
            bench.deadline_seconds
        ));
        bench.finished = true;
        return;
    }

    // Releases for last frame's taps.
    if let Some(window) = window {
        for action in bench.pending_releases.drain(..) {
            send_input(
                action,
                window,
                &mut keys,
                &mut buttons,
                &mut motion,
                &mut wheel,
            );
        }
    }

    // Capture progress.
    match bench.capture {
        CaptureState::Waiting { since } if since.elapsed() > CAPTURE_TIMEOUT => {
            bench.error = Some(format!(
                "a screenshot did not arrive within {} s",
                CAPTURE_TIMEOUT.as_secs()
            ));
            bench.finished = true;
            return;
        }
        CaptureState::Arrived { frames_left: 0 } => {
            bench.capture = CaptureState::Idle;
            bench.timeline.capture_finished();
        }
        CaptureState::Arrived { frames_left } => {
            bench.capture = CaptureState::Arrived {
                frames_left: frames_left - 1,
            };
        }
        _ => {}
    }

    bench.events.clear();
    let frame = bench.timeline.advance(now, &mut bench.events);
    let pose = match frame {
        Frame::Running { class, step, pose } => {
            bench.current = Some((step as u16, class));
            pose
        }
        Frame::Finished { pose } => {
            bench.finished = true;
            pose
        }
    };
    if let Ok(mut rig) = rig.single_mut()
        && rig.pose != pose
    {
        rig.pose = pose;
    }

    let events = std::mem::take(&mut bench.events);
    for event in &events {
        match event {
            TimelineEvent::Input(action) => {
                let Some(window) = window else { continue };
                send_input(
                    *action,
                    window,
                    &mut keys,
                    &mut buttons,
                    &mut motion,
                    &mut wheel,
                );
                if let InputAction::KeyTap(key) = action {
                    bench.pending_releases.push(InputAction::KeyRelease(*key));
                }
            }
            TimelineEvent::Capture { step, name, source } => {
                let file = bench.settings.out_dir.join(format!("{name}.png"));
                let screenshot = match (source, &target) {
                    (CaptureSource::Scene, Some(target)) => Screenshot::image(target.image.clone()),
                    _ => Screenshot::primary_window(),
                };
                let index = bench.captures.len();
                let frame = bench.recorder.len();
                bench.captures.push(CaptureInfo {
                    name: name.clone(),
                    source: *source,
                    file: file.display().to_string(),
                    step: *step,
                    width: 0,
                    height: 0,
                    requested_frame: frame,
                    arrived_frame: 0,
                    excluded_frames: (frame, frame),
                    encode_ms: 0.0,
                });
                bench.capture = CaptureState::Waiting {
                    since: Instant::now(),
                };
                commands.spawn(screenshot).observe(
                    move |captured: On<ScreenshotCaptured>, mut bench: ResMut<Bench>| {
                        bench.screenshot_arrived(index, &captured.image, &file);
                    },
                );
            }
        }
    }
    bench.events = events;
}

impl Bench {
    fn screenshot_arrived(&mut self, index: usize, image: &Image, file: &std::path::Path) {
        let t0 = Instant::now();
        let saved = image
            .clone()
            .try_into_dynamic()
            .map_err(|e| e.to_string())
            .and_then(|img| img.to_rgb8().save(file).map_err(|e| e.to_string()));
        let encode_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let frame = self.recorder.len();
        if let Some(info) = self.captures.get_mut(index) {
            info.width = image.width();
            info.height = image.height();
            info.arrived_frame = frame;
            info.excluded_frames.1 = frame + POST_CAPTURE_FRAMES as usize;
            info.encode_ms = encode_ms;
        }
        match saved {
            Ok(()) => {
                info!("saved {} in {encode_ms:.0} ms", file.display());
                self.capture = CaptureState::Arrived {
                    frames_left: POST_CAPTURE_FRAMES,
                };
            }
            Err(e) => {
                self.error = Some(format!("could not save {}: {e}", file.display()));
                self.finished = true;
            }
        }
    }
}

fn send_input(
    action: InputAction,
    window: Entity,
    keys: &mut MessageWriter<KeyboardInput>,
    buttons: &mut MessageWriter<MouseButtonInput>,
    motion: &mut MessageWriter<MouseMotion>,
    wheel: &mut MessageWriter<MouseWheel>,
) {
    let key = |key_code, state| KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window,
    };
    match action {
        InputAction::KeyTap(code) | InputAction::KeyPress(code) => {
            keys.write(key(code, ButtonState::Pressed));
        }
        InputAction::KeyRelease(code) => {
            keys.write(key(code, ButtonState::Released));
        }
        InputAction::MousePress(button) => {
            buttons.write(MouseButtonInput {
                button,
                state: ButtonState::Pressed,
                window,
            });
        }
        InputAction::MouseRelease(button) => {
            buttons.write(MouseButtonInput {
                button,
                state: ButtonState::Released,
                window,
            });
        }
        InputAction::MouseMotion { dx, dy } => {
            motion.write(MouseMotion {
                delta: Vec2::new(dx, dy),
            });
        }
        InputAction::Scroll { x, y } => {
            wheel.write(MouseWheel {
                unit: MouseScrollUnit::Line,
                x,
                y,
                window,
                phase: TouchPhase::Moved,
            });
        }
    }
}

fn track_window(
    mut bench: ResMut<Bench>,
    mut occluded: MessageReader<WindowOccluded>,
    mut resized: MessageReader<WindowResized>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
) {
    for event in occluded.read() {
        bench.occluded = event.occluded;
    }
    // Resizes while the window is created and settles during warm-up are not
    // counted: tracking starts at the first measured frame.
    let resizes = resized.read().count();
    let Some(window) = window else { return };
    let measured = matches!(bench.current, Some((_, FrameClass::Measured)));
    if bench.window_start.is_some() {
        bench.window_resizes += resizes;
    } else if measured {
        bench.window_start = Some(window.physical_size());
    }
    if !window.focused && measured {
        bench.unfocused_frames += 1;
    }
}

fn finish_run(
    mut bench: ResMut<Bench>,
    counters: Res<Counters>,
    adapter: Option<Res<RenderAdapterInfo>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    msaa: Query<&Msaa, With<MainCamera>>,
) {
    if !bench.finished || bench.done {
        return;
    }
    bench.done = true;
    let window = window.map(|w| {
        (
            w.physical_size(),
            w.scale_factor(),
            format!("{:?}", w.present_mode),
        )
    });
    let msaa = msaa.single().map_or(1, Msaa::samples);
    let gpu = adapter.map(|a| Gpu {
        name: a.name.clone(),
        backend: format!("{:?}", a.backend),
        device_type: format!("{:?}", a.device_type),
        vendor_id: a.vendor,
        device_id: a.device,
        driver: a.driver.clone(),
        driver_info: a.driver_info.clone(),
    });
    let report = bench.build_report(&counters, gpu, window, msaa);
    let code = match report.result {
        "pass" => 0,
        "fail" => 1,
        _ => 2,
    };
    let path = bench.settings.out_dir.join("report.json");
    let code = match write_report(&report, &path) {
        Ok(()) => {
            print_summary(&report, &path);
            code
        }
        Err(e) => {
            error!("could not write {}: {e}", path.display());
            2
        }
    };
    // Exit here instead of through Bevy's teardown. On macOS, Bevy 0.20 can
    // deadlock on exit: the render thread drops the last reference to the winit
    // window, which must be released on the main thread, while the main thread
    // waits for the render thread (seen in `World::clear_all` dropping
    // `RenderAppChannels`). The report and screenshots are already on disk.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(code);
}

impl Bench {
    fn build_report(
        &self,
        counters: &Counters,
        gpu: Option<Gpu>,
        window: Option<(UVec2, f32, String)>,
        msaa: u32,
    ) -> Report {
        let s = &self.settings;
        let rec = &self.recorder;
        let worst = s.budgets.worst_frame_ms;
        let measured = rec.intervals_where(FrameClass::Measured);
        let measured_stats = frame_stats(&measured, worst);

        // Per-step statistics.
        let mut steps = Vec::new();
        for (i, step) in s.scenario.steps.iter().enumerate() {
            let frames = rec.step.iter().filter(|&&st| st as usize == i).count();
            let step_measured: Vec<f32> = rec
                .interval_ms
                .iter()
                .zip(&rec.step)
                .zip(&rec.class)
                .filter(|((_, st), c)| **st as usize == i && **c == FrameClass::Measured as u8)
                .map(|((v, _), _)| *v)
                .collect();
            steps.push(StepStats {
                step: i,
                kind: step.kind(),
                label: step.label(),
                frames,
                measured: frame_stats(&step_measured, worst),
            });
        }

        // Counters over measured frames.
        let counter_stats: Vec<CounterStats> = counters
            .iter()
            .enumerate()
            .map(|(i, (_, c))| {
                let agg = self.counters.get(i).copied().unwrap_or_default();
                let seen = agg.n > 0;
                CounterStats {
                    name: c.name.to_string(),
                    unit: c.unit,
                    kind: match c.kind {
                        CounterKind::Gauge => "gauge",
                        CounterKind::PerFrame => "per_frame",
                    },
                    min: if seen { agg.min } else { 0.0 },
                    mean: if seen { agg.sum / agg.n as f64 } else { 0.0 },
                    max: if seen { agg.max } else { 0.0 },
                    last: c.value,
                }
            })
            .collect();

        // Measurements for the budgets.
        let mib = |b: u64| b as f64 / f64::from(1u32 << 20);
        let mut m = Measurements::new();
        if let Some(stats) = &measured_stats {
            m.insert("mean_frame_ms", stats.mean_ms);
            m.insert("worst_frame_ms", stats.max_ms);
        }
        if let Some((peak, _)) = self.memory.peak {
            m.insert("peak_memory_mib", mib(peak));
        }
        if let Some(c) = counter_stats
            .iter()
            .find(|c| c.name == names::MAIN_THREAD_STREAMING)
            .filter(|c| c.kind == "per_frame")
        {
            m.insert("main_thread_streaming_ms", c.max);
        }
        let rendered = (s.render_resolution.x, s.render_resolution.y);
        let budgets = budget::evaluate(&s.budgets, &m, rendered, s.proxy);
        let unmeasured: Vec<String> = budgets
            .iter()
            .filter(|b| b.status == Status::NotMeasured)
            .map(|b| b.name.clone())
            .collect();

        let mut error = self.error.clone();
        if error.is_none() && measured.is_empty() {
            error = Some("no measured frames were recorded".into());
        }
        let result = if error.is_some() {
            "error"
        } else if budgets.iter().any(|b| b.status == Status::Fail) {
            "fail"
        } else {
            "pass"
        };

        let mut provisional_reasons = Vec::new();
        if s.proxy {
            provisional_reasons.push(
                "baseline-proxy mode on development hardware, not a baseline machine".to_string(),
            );
        }
        if cfg!(debug_assertions) {
            provisional_reasons.push("debug build".into());
        }
        if self.occluded_frames > 0 {
            provisional_reasons.push(format!(
                "the window was occluded for {} measured frames",
                self.occluded_frames
            ));
        }
        let logical_cores = s.machine.logical_cores;
        let (load_start, switches_start) = self.contention_start.unwrap_or((None, None));
        let load_end = contention::load_average();
        let switches = switches_start
            .zip(contention::involuntary_context_switches())
            .map(|(a, b)| b.saturating_sub(a));
        let busy_load = [load_start, load_end]
            .into_iter()
            .flatten()
            .map(|l| l[0])
            .fold(None, |max: Option<f64>, l| {
                Some(max.map_or(l, |m| m.max(l)))
            });
        if let Some(load) = busy_load.filter(|l| contention::busy(*l, logical_cores)) {
            provisional_reasons.push(format!(
                "the machine was busy: 1-minute load average {load:.0} on {logical_cores} logical cores, so frame times include contention from other processes"
            ));
        }
        let window_end = window.as_ref().map(|w| w.0);
        if self.window_resizes > 0
            || (self.window_start.is_some() && self.window_start != window_end)
        {
            let size = |s: Option<UVec2>| {
                s.map_or_else(|| "unknown".into(), |s| format!("{}x{}", s.x, s.y))
            };
            provisional_reasons.push(format!(
                "the window was resized during the run, from {} to {} physical pixels, which changes presentation cost",
                size(self.window_start),
                size(window_end)
            ));
        }
        if self.overlay_frames > 0 {
            provisional_reasons.push(format!(
                "the debug overlay was visible for {} measured frames",
                self.overlay_frames
            ));
        }

        let wall_seconds = self
            .run_start
            .map_or(0.0, |start| start.elapsed().as_secs_f64());
        let startup_seconds = self.run_start.map_or(0.0, |start| {
            start.duration_since(s.process_start).as_secs_f64()
        });
        let threads = |n: Option<usize>| n.unwrap_or(0);
        let compute = threads(ComputeTaskPool::try_get().map(|p| p.thread_num()));
        let async_compute = threads(AsyncComputeTaskPool::try_get().map(|p| p.thread_num()));
        let io = threads(IoTaskPool::try_get().map(|p| p.thread_num()));
        let mut machine = s.machine.clone();
        machine.gpu = gpu;
        let count = |class: FrameClass| rec.class.iter().filter(|&&c| c == class as u8).count();
        let round = |v: &f32| (v * 1000.0).round() / 1000.0;

        Report {
            schema_version: SCHEMA_VERSION,
            result,
            provisional: !provisional_reasons.is_empty(),
            provisional_reasons,
            error,
            scenario: ScenarioInfo {
                name: s.scenario_name.clone(),
                file: s.scenario_file.display().to_string(),
                description: s.scenario.description.clone(),
                world: s.scenario.world.clone(),
                system: s.scenario.system.clone(),
                planned_seconds: s.scenario.planned_seconds(),
                steps: s.scenario.steps.iter().map(|st| st.label()).collect(),
            },
            run: RunInfo {
                started_utc: s.started_utc.clone(),
                wall_seconds,
                startup_seconds,
                build_profile: if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                },
                crate_version: env!("CARGO_PKG_VERSION"),
                bevy_version: terra_engine::version::BEVY_VERSION,
                wgpu_version: terra_engine::version::WGPU_VERSION,
                git_commit: s.git_commit.clone(),
                git_dirty: s.git_dirty,
                command_line: s.command_line.clone(),
                contention: Contention {
                    load_average_start: load_start,
                    load_average_end: load_end,
                    logical_cores,
                    involuntary_context_switches: switches,
                    involuntary_context_switches_per_second: switches
                        .filter(|_| wall_seconds > 0.0)
                        .map(|n| n as f64 / wall_seconds),
                },
            },
            config: ConfigInfo {
                proxy: ProxyInfo {
                    enabled: s.proxy,
                    description: if s.proxy {
                        format!(
                            "worker threads capped at {}, render target {}x{} ({}x the pixels of the {}x{} budget resolution), memory budget asserted",
                            s.worker_cap.unwrap_or(0),
                            rendered.0,
                            rendered.1,
                            (u64::from(rendered.0) * u64::from(rendered.1)) as f64
                                / (u64::from(s.budgets.resolution.0)
                                    * u64::from(s.budgets.resolution.1))
                                    as f64,
                            s.budgets.resolution.0,
                            s.budgets.resolution.1
                        )
                    } else {
                        "off".into()
                    },
                },
                render_resolution: rendered,
                render_target: "offscreen image, shown scaled in the window",
                window_physical_start: self.window_start.map(|w| (w.x, w.y)),
                window_physical: window.as_ref().map(|w| (w.0.x, w.0.y)),
                window_resizes: self.window_resizes,
                window_scale_factor: window.as_ref().map(|w| w.1),
                present_mode: window.map_or_else(|| "unknown".into(), |w| w.2),
                msaa_samples: msaa,
                worker_threads: WorkerThreads {
                    cap: s.worker_cap,
                    compute,
                    async_compute,
                    io,
                    total: compute + async_compute + io,
                },
                overlay_visible_at_start: s.overlay_at_start,
                overlay_visible_frames: self.overlay_frames,
                budgets_file: s.budgets_file.display().to_string(),
                budget_overrides: s.budget_overrides.clone(),
                gpu_ballast_mib: s.gpu_ballast_mib,
            },
            machine,
            budgets,
            unmeasured,
            frames: FramesInfo {
                recorded: rec.len(),
                warmup: count(FrameClass::Warmup),
                measured: count(FrameClass::Measured),
                excluded_capture: count(FrameClass::Capture),
                exclusion_rule: format!(
                    "All frames are recorded. Warm-up frames are excluded from the frame-time budgets but count toward peak memory. Capture frames are excluded from both. A capture excludes every frame from the one that requests the screenshot through {POST_CAPTURE_FRAMES} frames after the PNG is written; the PNG is encoded synchronously on the main thread inside that window."
                ),
                measured_stats,
                warmup_stats: frame_stats(&rec.intervals_where(FrameClass::Warmup), worst),
                capture_stats: frame_stats(&rec.intervals_where(FrameClass::Capture), worst),
                steps,
                occluded_frames: self.occluded_frames,
                unfocused_frames: self.unfocused_frames,
                buffer_grew: rec.grew,
                columns: FrameColumns {
                    interval_ms: Compact(rec.interval_ms.iter().map(round).collect()),
                    main_schedule_ms: Compact(rec.main_schedule_ms.iter().map(round).collect()),
                    step: Compact(rec.step.clone()),
                    class: Compact(rec.class.clone()),
                },
            },
            memory: MemoryInfo {
                method: memory::METHOD.name,
                gpu_coverage: memory::METHOD.gpu_coverage,
                peak_bytes: self.memory.peak.map(|p| p.0),
                peak_mib: self.memory.peak.map(|p| mib(p.0)),
                peak_frame: self.memory.peak.map(|p| p.1),
                lifetime_peak_bytes: self.memory.lifetime_peak,
                gpu_method: self.memory.gpu_method,
                gpu_peak_bytes: self.memory.gpu_peak,
                samples: self.memory.samples,
                sampled_every_frame: memory::METHOD.every_frame,
                mean_sample_cost_us: if self.memory.samples > 0 {
                    self.memory.sample_cost.as_secs_f64() * 1e6 / self.memory.samples as f64
                } else {
                    0.0
                },
                timeline: Compact(self.memory.timeline.clone()),
            },
            captures: self.captures.clone(),
            counters: counter_stats,
        }
    }
}

fn write_report(report: &Report, path: &std::path::Path) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut writer = std::io::BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, report)?;
    std::io::Write::flush(&mut writer)
}

fn print_summary(report: &Report, path: &std::path::Path) {
    let verdict = report.result.to_uppercase();
    let provisional = if report.provisional {
        format!(" (provisional: {})", report.provisional_reasons.join("; "))
    } else {
        String::new()
    };
    println!();
    println!(
        "terra_bench {}: {verdict}{provisional}",
        report.scenario.name
    );
    if let Some(error) = &report.error {
        println!("  error     {error}");
    }
    println!("  machine   {}", report.machine.summary());
    let c = &report.config;
    println!(
        "  render    {}x{} offscreen, window {}, {}, MSAA {}x, {} worker threads ({} compute, {} async, {} io)",
        c.render_resolution.0,
        c.render_resolution.1,
        c.window_physical
            .map_or_else(|| "unknown".into(), |w| format!("{}x{}", w.0, w.1)),
        c.present_mode,
        c.msaa_samples,
        c.worker_threads.total,
        c.worker_threads.compute,
        c.worker_threads.async_compute,
        c.worker_threads.io,
    );
    let f = &report.frames;
    println!(
        "  frames    {} measured, {} warm-up, {} excluded around {} captures",
        f.measured,
        f.warmup,
        f.excluded_capture,
        report.captures.len()
    );
    if let Some(s) = &f.measured_stats {
        println!(
            "            mean {:.2} ms ({:.0} fps), p50 {:.2}, p99 {:.2}, worst {:.2} ms, {} stutters",
            s.mean_ms, s.mean_fps, s.p50_ms, s.p99_ms, s.max_ms, s.stutters
        );
    }
    let load = &report.run.contention;
    let fmt_load = |l: Option<[f64; 3]>| l.map_or_else(|| "n/a".into(), |l| format!("{:.1}", l[0]));
    println!(
        "  load      1-min load average {} at start, {} at end, on {} logical cores; {} involuntary context switches/s",
        fmt_load(load.load_average_start),
        fmt_load(load.load_average_end),
        load.logical_cores,
        load.involuntary_context_switches_per_second
            .map_or_else(|| "n/a".into(), |v| format!("{v:.0}")),
    );
    let mem = &report.memory;
    if let Some(peak) = mem.peak_mib {
        println!(
            "  memory    peak {peak:.0} MiB outside captures; OS lifetime peak {}; GPU peak {}",
            mem.lifetime_peak_bytes.map_or_else(
                || "n/a".into(),
                |b| format!("{:.0} MiB", b as f64 / 1048576.0)
            ),
            mem.gpu_peak_bytes.map_or_else(
                || "n/a".into(),
                |b| format!("{:.0} MiB", b as f64 / 1048576.0)
            ),
        );
    }
    println!("  budget                         limit       measured  status");
    for b in &report.budgets {
        let measured = b.measured.map_or_else(|| "-".into(), |v| format!("{v:.2}"));
        let bound = if b.bound == "at_least" { ">=" } else { "<=" };
        println!(
            "  {:<28} {bound}{:>10.2} {:>14}  {:?}",
            b.name, b.limit, measured, b.status
        );
    }
    for capture in &report.captures {
        println!("  capture   {}", capture.file);
    }
    println!("  report    {}", path.display());
}
