//! Scenario files and the timeline that plays them.
//!
//! A scenario is a RON file under `bench/scenarios/`: a world and system preset,
//! an initial camera pose, and a list of steps run in order. Time-based steps run
//! on the wall clock, so a slow machine sees the same camera path in fewer frames,
//! as a player would.
//!
//! The first step other than `Input` must be `Warmup`. Its frames are recorded
//! but excluded from the frame-time budgets; they still count toward peak
//! memory. `Input` steps before it apply on the first frame, so something with a
//! one-time cost, such as the debug overlay, can be shown while warming up.
//!
//! Frames from a `Capture` request until shortly after the image is saved are
//! recorded and excluded from every budget, so the harness's own readback and
//! PNG encoding cannot fail one.

use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::MouseButton;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use terra_core::pose::smoothstep;
use terra_core::{DVec3, LookAtPose};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub description: String,
    /// World preset name: `assets/worlds/<world>.ron`.
    pub world: String,
    /// System preset name: `assets/systems/<system>.ron`.
    pub system: String,
    /// Camera pose at the start of the run.
    pub camera: LookAtPose,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Step {
    /// Holds the camera until both `seconds` and `min_frames` have passed.
    /// Recorded, excluded from the frame-time budgets, counted toward peak
    /// memory. Must be the first step other than `Input`, and appear only once.
    Warmup { seconds: f64, min_frames: u32 },
    /// Holds the camera still.
    Hold { seconds: f64 },
    /// Moves to `pose` with smoothstep easing.
    MoveTo { pose: LookAtPose, seconds: f64 },
    /// Turns the pose rigidly about the line through `center` along `axis`, at a
    /// constant rate. Positive degrees turn anticlockwise looking down the axis.
    Orbit {
        center: DVec3,
        axis: DVec3,
        degrees: f64,
        seconds: f64,
    },
    /// Saves a screenshot named `<name>.png` at the current pose. The camera is
    /// held until the image is written.
    Capture {
        name: String,
        #[serde(default)]
        source: CaptureSource,
    },
    /// Injects input, as if from the user, at this point in the run.
    Input(InputAction),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSource {
    /// The rendered scene at the full render resolution, without overlay or UI.
    #[default]
    Scene,
    /// The window as presented, including the overlay.
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum InputAction {
    /// Press this frame, release the next.
    KeyTap(KeyCode),
    KeyPress(KeyCode),
    KeyRelease(KeyCode),
    MousePress(MouseButton),
    MouseRelease(MouseButton),
    /// Raw mouse motion in physical pixels.
    MouseMotion {
        dx: f32,
        dy: f32,
    },
    /// Scroll in lines.
    Scroll {
        x: f32,
        y: f32,
    },
}

impl Step {
    pub fn kind(&self) -> &'static str {
        match self {
            Step::Warmup { .. } => "warmup",
            Step::Hold { .. } => "hold",
            Step::MoveTo { .. } => "move_to",
            Step::Orbit { .. } => "orbit",
            Step::Capture { .. } => "capture",
            Step::Input(_) => "input",
        }
    }

    /// A short description for reports.
    pub fn label(&self) -> String {
        match self {
            Step::Warmup {
                seconds,
                min_frames,
            } => format!("warmup {seconds} s, at least {min_frames} frames"),
            Step::Hold { seconds } => format!("hold {seconds} s"),
            Step::MoveTo { seconds, .. } => format!("move {seconds} s"),
            Step::Orbit {
                degrees, seconds, ..
            } => format!("orbit {degrees}° in {seconds} s"),
            Step::Capture { name, source } => format!("capture {name} ({source:?})"),
            Step::Input(action) => format!("input {action:?}"),
        }
    }
}

impl Scenario {
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let scenario: Self = ron::from_str(text).map_err(|e| format!("scenario: {e}"))?;
        scenario.validate()?;
        Ok(scenario)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.camera.validate().map_err(|e| format!("camera: {e}"))?;
        let warmup_index = self.steps.iter().position(|s| !matches!(s, Step::Input(_)));
        let warmup_index = match warmup_index.map(|i| (i, &self.steps[i])) {
            Some((i, Step::Warmup { .. })) => i,
            _ => return Err("the first step other than Input must be Warmup".into()),
        };
        let mut names = HashSet::new();
        for (i, step) in self.steps.iter().enumerate() {
            let fail = |msg: &str| Err(format!("step {i} ({}): {msg}", step.kind()));
            let positive = |s: f64| s.is_finite() && s > 0.0;
            match step {
                Step::Warmup { seconds, .. } => {
                    if i != warmup_index {
                        return fail("Warmup is only allowed once, before other timed steps");
                    }
                    if !(seconds.is_finite() && *seconds >= 0.0) {
                        return fail("seconds must be zero or more");
                    }
                }
                Step::Hold { seconds } => {
                    if !positive(*seconds) {
                        return fail("seconds must be positive");
                    }
                }
                Step::MoveTo { pose, seconds } => {
                    if !positive(*seconds) {
                        return fail("seconds must be positive");
                    }
                    if let Err(e) = pose.validate() {
                        return fail(&e);
                    }
                }
                Step::Orbit {
                    center,
                    axis,
                    degrees,
                    seconds,
                } => {
                    if !positive(*seconds) {
                        return fail("seconds must be positive");
                    }
                    if !center.is_finite() || !degrees.is_finite() {
                        return fail("center and degrees must be finite");
                    }
                    if !axis.is_finite() || axis.length_squared() == 0.0 {
                        return fail("axis must be a non-zero vector");
                    }
                }
                Step::Capture { name, .. } => {
                    let valid = !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    if !valid {
                        return fail("capture names use only letters, digits, '_' and '-'");
                    }
                    if !names.insert(name.clone()) {
                        return fail("capture names must be unique");
                    }
                }
                Step::Input(_) => {}
            }
        }
        Ok(())
    }

    /// Scripted seconds, plus an allowance per capture. Used to size the frame
    /// buffer and the run timeout.
    pub fn planned_seconds(&self) -> f64 {
        self.steps
            .iter()
            .map(|step| match step {
                Step::Warmup { seconds, .. }
                | Step::Hold { seconds }
                | Step::MoveTo { seconds, .. }
                | Step::Orbit { seconds, .. } => *seconds,
                Step::Capture { .. } => 1.0,
                Step::Input(_) => 0.0,
            })
            .sum()
    }

    pub fn captures(&self) -> impl Iterator<Item = &str> {
        self.steps.iter().filter_map(|s| match s {
            Step::Capture { name, .. } => Some(name.as_str()),
            _ => None,
        })
    }
}

/// Resolves a scenario argument: a bare name looks in `<root>/bench/scenarios/`,
/// anything with a path separator or a `.ron` extension is taken as a path.
pub fn resolve(root: &Path, arg: &str) -> (String, PathBuf) {
    let as_path = Path::new(arg);
    if arg.contains(std::path::MAIN_SEPARATOR) || as_path.extension().is_some_and(|e| e == "ron") {
        let name = as_path
            .file_stem()
            .map_or_else(|| arg.to_string(), |s| s.to_string_lossy().into_owned());
        (name, as_path.to_path_buf())
    } else {
        (
            arg.to_string(),
            root.join("bench/scenarios").join(format!("{arg}.ron")),
        )
    }
}

/// How the current frame counts toward the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameClass {
    Warmup = 0,
    Measured = 1,
    /// Around a screenshot: recorded, excluded from pass/fail.
    Capture = 2,
}

/// Something the runner must do this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum TimelineEvent {
    Input(InputAction),
    Capture {
        step: usize,
        name: String,
        source: CaptureSource,
    },
}

/// What the timeline says about the current frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Frame {
    Running {
        class: FrameClass,
        step: usize,
        pose: LookAtPose,
    },
    Finished {
        pose: LookAtPose,
    },
}

/// Plays a scenario's steps against the wall clock, one frame at a time.
///
/// Pure: the caller supplies the time, applies the events, and reports when a
/// capture has finished.
#[derive(Debug, Clone)]
pub struct Timeline {
    steps: Vec<Step>,
    index: usize,
    step_start: Option<f64>,
    step_frames: u32,
    step_start_pose: LookAtPose,
    pose: LookAtPose,
    capture_requested: bool,
    capture_done: bool,
}

impl Timeline {
    pub fn new(scenario: &Scenario) -> Self {
        Self {
            steps: scenario.steps.clone(),
            index: 0,
            step_start: None,
            step_frames: 0,
            step_start_pose: scenario.camera,
            pose: scenario.camera,
            capture_requested: false,
            capture_done: false,
        }
    }

    /// Advances to `now` seconds since the run started and returns this frame's
    /// pose and class. Events to apply this frame are appended to `events`.
    pub fn advance(&mut self, now: f64, events: &mut Vec<TimelineEvent>) -> Frame {
        loop {
            let Some(step) = self.steps.get(self.index).cloned() else {
                return Frame::Finished { pose: self.pose };
            };
            match step {
                Step::Input(action) => {
                    events.push(TimelineEvent::Input(action));
                    self.next_step();
                }
                Step::Capture { name, source } => {
                    if self.capture_done {
                        self.next_step();
                        continue;
                    }
                    if !self.capture_requested {
                        self.capture_requested = true;
                        events.push(TimelineEvent::Capture {
                            step: self.index,
                            name,
                            source,
                        });
                    }
                    return self.running(FrameClass::Capture);
                }
                timed => {
                    let start = *self.step_start.get_or_insert(now);
                    if self.step_frames == 0 {
                        self.step_start_pose = self.pose;
                    }
                    let elapsed = (now - start).max(0.0);
                    let (seconds, min_frames) = match timed {
                        Step::Warmup {
                            seconds,
                            min_frames,
                        } => (seconds, min_frames),
                        Step::Hold { seconds }
                        | Step::MoveTo { seconds, .. }
                        | Step::Orbit { seconds, .. } => (seconds, 0),
                        Step::Capture { .. } | Step::Input(_) => unreachable!(),
                    };
                    if elapsed >= seconds && self.step_frames >= min_frames {
                        self.pose = pose_at(&timed, &self.step_start_pose, 1.0);
                        self.next_step();
                        continue;
                    }
                    let t = if seconds > 0.0 {
                        elapsed / seconds
                    } else {
                        1.0
                    };
                    self.pose = pose_at(&timed, &self.step_start_pose, t);
                    self.step_frames += 1;
                    let class = if matches!(timed, Step::Warmup { .. }) {
                        FrameClass::Warmup
                    } else {
                        FrameClass::Measured
                    };
                    return self.running(class);
                }
            }
        }
    }

    /// Tells the timeline the pending capture is written and its excluded frames
    /// have passed. The next call to [`Self::advance`] moves on.
    pub fn capture_finished(&mut self) {
        if self.capture_requested {
            self.capture_done = true;
        }
    }

    pub fn pose(&self) -> LookAtPose {
        self.pose
    }

    pub fn step_index(&self) -> usize {
        self.index
    }

    fn running(&self, class: FrameClass) -> Frame {
        Frame::Running {
            class,
            step: self.index,
            pose: self.pose,
        }
    }

    fn next_step(&mut self) {
        self.index += 1;
        self.step_start = None;
        self.step_frames = 0;
        self.capture_requested = false;
        self.capture_done = false;
    }
}

/// The pose a timed step gives at fraction `t` of its duration.
fn pose_at(step: &Step, start: &LookAtPose, t: f64) -> LookAtPose {
    let t = t.clamp(0.0, 1.0);
    match step {
        Step::MoveTo { pose, .. } => start.lerp(pose, smoothstep(t)),
        Step::Orbit {
            center,
            axis,
            degrees,
            ..
        } => start.orbited(*center, *axis, degrees.to_radians() * t),
        _ => *start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIVIAL: &str = r#"
        Scenario(
            description: "test",
            world: "placeholder",
            system: "placeholder",
            camera: (position: (4.0, 2.0, 0.0), target: (0.0, 0.0, 0.0)),
            steps: [
                Warmup(seconds: 1.0, min_frames: 3),
                Input(KeyTap(F3)),
                Orbit(center: (0.0, 0.0, 0.0), axis: (0.0, 1.0, 0.0), degrees: 90.0, seconds: 2.0),
                Capture(name: "end"),
                MoveTo(pose: (position: (1.0, 1.0, 1.0), target: (0.0, 0.0, 0.0)), seconds: 1.0),
                Capture(name: "window", source: window),
            ],
        )
    "#;

    fn scenario() -> Scenario {
        Scenario::from_ron(TRIVIAL).unwrap()
    }

    fn running(frame: Frame) -> (FrameClass, usize, LookAtPose) {
        match frame {
            Frame::Running { class, step, pose } => (class, step, pose),
            Frame::Finished { .. } => panic!("finished early"),
        }
    }

    #[test]
    fn parses_and_plans() {
        let s = scenario();
        assert_eq!(s.steps.len(), 6);
        assert_eq!(s.planned_seconds(), 1.0 + 2.0 + 1.0 + 1.0 + 1.0);
        assert_eq!(s.captures().collect::<Vec<_>>(), ["end", "window"]);
    }

    #[test]
    fn validation_rules() {
        let with_steps = |steps: &str| {
            format!(
                "Scenario(description: \"\", world: \"w\", system: \"s\", camera: (position: (1.0, 0.0, 0.0), target: (0.0, 0.0, 0.0)), steps: [{steps}])"
            )
        };
        let ok = |steps: &str| Scenario::from_ron(&with_steps(steps)).is_ok();
        assert!(ok("Warmup(seconds: 0.0, min_frames: 0)"));
        assert!(!ok(""), "needs a warmup");
        assert!(!ok("Hold(seconds: 1.0)"), "warmup first");
        assert!(ok(
            "Input(KeyTap(F3)), Warmup(seconds: 1.0, min_frames: 0), Input(KeyTap(F3))"
        ));
        assert!(!ok(
            "Input(KeyTap(F3)), Hold(seconds: 1.0), Warmup(seconds: 1.0, min_frames: 0)"
        ));
        assert!(!ok(
            "Warmup(seconds: 1.0, min_frames: 0), Warmup(seconds: 1.0, min_frames: 0)"
        ));
        assert!(!ok(
            "Warmup(seconds: 1.0, min_frames: 0), Hold(seconds: 0.0)"
        ));
        assert!(!ok(
            "Warmup(seconds: 1.0, min_frames: 0), Capture(name: \"a\"), Capture(name: \"a\")"
        ));
        assert!(!ok(
            "Warmup(seconds: 1.0, min_frames: 0), Capture(name: \"../x\")"
        ));
        assert!(!ok(
            "Warmup(seconds: 1.0, min_frames: 0), Orbit(center: (0.0, 0.0, 0.0), axis: (0.0, 0.0, 0.0), degrees: 1.0, seconds: 1.0)"
        ));
        assert!(
            Scenario::from_ron(&with_steps("Warmup(seconds: 1.0, min_frames: 0, extra: 1)"))
                .is_err()
        );
    }

    #[test]
    fn warmup_needs_both_time_and_frames() {
        let mut tl = Timeline::new(&scenario());
        let mut ev = Vec::new();
        // Three frames are required even though time has run out after the first.
        for (i, now) in [0.0, 5.0, 5.1].into_iter().enumerate() {
            let (class, step, _) = running(tl.advance(now, &mut ev));
            assert_eq!((class, step), (FrameClass::Warmup, 0), "frame {i}");
        }
        assert!(ev.is_empty());
        // Fourth frame: warm-up done, the input fires, the orbit starts at this time.
        let (class, step, pose) = running(tl.advance(5.2, &mut ev));
        assert_eq!((class, step), (FrameClass::Measured, 2));
        assert_eq!(ev, [TimelineEvent::Input(InputAction::KeyTap(KeyCode::F3))]);
        assert_eq!(pose.position, DVec3::new(4.0, 2.0, 0.0));
    }

    #[test]
    fn input_before_warmup_fires_on_the_first_frame() {
        let mut s = scenario();
        s.steps
            .insert(0, Step::Input(InputAction::KeyTap(KeyCode::F3)));
        s.validate().unwrap();
        let mut tl = Timeline::new(&s);
        let mut ev = Vec::new();
        let (class, step, _) = running(tl.advance(0.0, &mut ev));
        assert_eq!((class, step), (FrameClass::Warmup, 1));
        assert_eq!(ev, [TimelineEvent::Input(InputAction::KeyTap(KeyCode::F3))]);
    }

    #[test]
    fn orbit_follows_wall_clock_then_capture_holds() {
        let mut tl = Timeline::new(&scenario());
        let mut ev = Vec::new();
        for now in [0.0, 0.5, 1.0] {
            tl.advance(now, &mut ev);
        }
        tl.advance(1.0, &mut ev); // orbit starts at t = 1.0
        ev.clear();
        let (_, _, pose) = running(tl.advance(2.0, &mut ev)); // halfway: 45°
        let expected = DVec3::new(4.0, 2.0, 0.0);
        let angle = 45f64.to_radians();
        let rotated = DVec3::new(expected.x * angle.cos(), 2.0, -expected.x * angle.sin());
        assert!((pose.position - rotated).length() < 1e-9);

        // Past the end: the pose snaps to the full 90° and the capture is requested.
        let (class, step, pose) = running(tl.advance(3.5, &mut ev));
        assert_eq!((class, step), (FrameClass::Capture, 3));
        assert!((pose.position - DVec3::new(0.0, 2.0, -4.0)).length() < 1e-9);
        assert_eq!(
            ev,
            [TimelineEvent::Capture {
                step: 3,
                name: "end".into(),
                source: CaptureSource::Scene
            }]
        );

        // Held, and requested only once, until the runner says it is finished.
        ev.clear();
        for now in [4.0, 9.0] {
            let (class, _, held) = running(tl.advance(now, &mut ev));
            assert_eq!(class, FrameClass::Capture);
            assert_eq!(held, pose);
        }
        assert!(ev.is_empty());
        tl.capture_finished();
        let (class, step, _) = running(tl.advance(9.0, &mut ev));
        assert_eq!(
            (class, step),
            (FrameClass::Measured, 4),
            "move starts at 9.0"
        );
    }

    #[test]
    fn runs_to_completion() {
        let mut tl = Timeline::new(&scenario());
        let mut ev = Vec::new();
        let mut now = 0.0;
        let mut captures = 0;
        for _ in 0..10_000 {
            now += 0.01;
            ev.clear();
            match tl.advance(now, &mut ev) {
                Frame::Finished { pose } => {
                    assert_eq!(pose.position, DVec3::new(1.0, 1.0, 1.0));
                    assert_eq!(captures, 2);
                    return;
                }
                Frame::Running { .. } => {
                    for e in &ev {
                        if matches!(e, TimelineEvent::Capture { .. }) {
                            captures += 1;
                        }
                    }
                    if matches!(tl.steps.get(tl.step_index()), Some(Step::Capture { .. })) {
                        tl.capture_finished();
                    }
                }
            }
        }
        panic!("timeline did not finish");
    }

    #[test]
    fn resolve_names_and_paths() {
        let root = Path::new("/w");
        assert_eq!(
            resolve(root, "trivial"),
            (
                "trivial".into(),
                PathBuf::from("/w/bench/scenarios/trivial.ron")
            )
        );
        assert_eq!(
            resolve(root, "x/y/zoom.ron"),
            ("zoom".into(), PathBuf::from("x/y/zoom.ron"))
        );
    }

    #[test]
    fn shipped_scenarios_are_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/scenarios");
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ron") {
                let text = std::fs::read_to_string(&path).unwrap();
                let s =
                    Scenario::from_ron(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                for (kind, name) in [("worlds", &s.world), ("systems", &s.system)] {
                    let preset = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../assets")
                        .join(kind)
                        .join(format!("{name}.ron"));
                    assert!(
                        preset.is_file(),
                        "{}: missing {}",
                        path.display(),
                        preset.display()
                    );
                }
                count += 1;
            }
        }
        assert!(count > 0);
    }
}
