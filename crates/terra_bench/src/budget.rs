//! Budgets: the roadmap's "Targets and budgets" table as data, and the comparison
//! of a run's measurements against it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Every budget in the roadmap. All limits are upper bounds except the
/// resolution, which is the minimum rendered pixel count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    pub resolution: (u32, u32),
    pub mean_frame_ms: f64,
    /// Worst frame after warm-up. Any frame over this is a stutter.
    pub worst_frame_ms: f64,
    pub main_thread_streaming_ms: f64,
    /// Process memory, including GPU allocations, in MiB (1 GB budget = 1024 MiB).
    pub peak_memory_mib: f64,
    pub zoom_hemisphere_to_50m_s: f64,
    pub full_detail_after_stop_s: f64,
    pub edit_to_visible_ms: f64,
    pub load_to_interactive_s: f64,
}

/// The upper-bound budgets, in report order, with units.
pub const LIMITS: [(&str, &str); 8] = [
    ("mean_frame_ms", "ms"),
    ("worst_frame_ms", "ms"),
    ("main_thread_streaming_ms", "ms"),
    ("peak_memory_mib", "MiB"),
    ("zoom_hemisphere_to_50m_s", "s"),
    ("full_detail_after_stop_s", "s"),
    ("edit_to_visible_ms", "ms"),
    ("load_to_interactive_s", "s"),
];

impl Budgets {
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let budgets: Self = ron::from_str(text).map_err(|e| format!("budgets: {e}"))?;
        budgets.validate()?;
        Ok(budgets)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.resolution.0 == 0 || self.resolution.1 == 0 {
            return Err("budget resolution must be non-zero".into());
        }
        for (name, _) in LIMITS {
            let value = self.limit(name).expect("known budget");
            if !(value.is_finite() && value > 0.0) {
                return Err(format!(
                    "budget {name} must be a positive number, got {value}"
                ));
            }
        }
        Ok(())
    }

    pub fn limit(&self, name: &str) -> Option<f64> {
        Some(match name {
            "mean_frame_ms" => self.mean_frame_ms,
            "worst_frame_ms" => self.worst_frame_ms,
            "main_thread_streaming_ms" => self.main_thread_streaming_ms,
            "peak_memory_mib" => self.peak_memory_mib,
            "zoom_hemisphere_to_50m_s" => self.zoom_hemisphere_to_50m_s,
            "full_detail_after_stop_s" => self.full_detail_after_stop_s,
            "edit_to_visible_ms" => self.edit_to_visible_ms,
            "load_to_interactive_s" => self.load_to_interactive_s,
            _ => return None,
        })
    }

    fn limit_mut(&mut self, name: &str) -> Option<&mut f64> {
        Some(match name {
            "mean_frame_ms" => &mut self.mean_frame_ms,
            "worst_frame_ms" => &mut self.worst_frame_ms,
            "main_thread_streaming_ms" => &mut self.main_thread_streaming_ms,
            "peak_memory_mib" => &mut self.peak_memory_mib,
            "zoom_hemisphere_to_50m_s" => &mut self.zoom_hemisphere_to_50m_s,
            "full_detail_after_stop_s" => &mut self.full_detail_after_stop_s,
            "edit_to_visible_ms" => &mut self.edit_to_visible_ms,
            "load_to_interactive_s" => &mut self.load_to_interactive_s,
            _ => return None,
        })
    }

    /// Applies `name=value`, as given to `--budget`.
    pub fn apply_override(&mut self, spec: &str) -> Result<(), String> {
        let (name, value) = spec
            .split_once('=')
            .ok_or_else(|| format!("--budget expects NAME=VALUE, got {spec:?}"))?;
        let (name, value) = (name.trim(), value.trim());
        if name == "resolution" {
            let (w, h) = parse_resolution(value)?;
            self.resolution = (w, h);
            return self.validate();
        }
        let value: f64 = value
            .parse()
            .map_err(|_| format!("budget {name}: {value:?} is not a number"))?;
        let names = || LIMITS.map(|(n, _)| n).join(", ");
        let slot = self
            .limit_mut(name)
            .ok_or_else(|| format!("unknown budget {name:?}; known: resolution, {}", names()))?;
        *slot = value;
        self.validate()
    }
}

/// Parses `WIDTHxHEIGHT`.
pub fn parse_resolution(text: &str) -> Result<(u32, u32), String> {
    let (w, h) = text
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("resolution must be WIDTHxHEIGHT, got {text:?}"))?;
    let parse = |s: &str| {
        s.trim()
            .parse::<u32>()
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("resolution must be WIDTHxHEIGHT, got {text:?}"))
    };
    Ok((parse(w)?, parse(h)?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    /// Nothing in this scenario or stage produces the measurement yet.
    NotMeasured,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BudgetResult {
    pub name: String,
    pub unit: &'static str,
    /// `at_most` for every budget except the resolution, which is `at_least`.
    pub bound: &'static str,
    pub limit: f64,
    pub measured: Option<f64>,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What the run measured, by budget name.
pub type Measurements = BTreeMap<&'static str, f64>;

/// Compares `measured` with `budgets`.
///
/// `rendered` is the render-target size actually used. When `require_memory` is
/// set (baseline-proxy mode asserts the memory budget), an unmeasured memory peak
/// fails instead of being skipped.
pub fn evaluate(
    budgets: &Budgets,
    measured: &Measurements,
    rendered: (u32, u32),
    require_memory: bool,
) -> Vec<BudgetResult> {
    let mut results = Vec::with_capacity(LIMITS.len() + 1);
    let required = u64::from(budgets.resolution.0) * u64::from(budgets.resolution.1);
    let got = u64::from(rendered.0) * u64::from(rendered.1);
    results.push(BudgetResult {
        name: "resolution_pixels".into(),
        unit: "pixels",
        bound: "at_least",
        limit: required as f64,
        measured: Some(got as f64),
        status: if got >= required {
            Status::Pass
        } else {
            Status::Fail
        },
        note: Some(format!(
            "rendered {}x{}, budget {}x{}",
            rendered.0, rendered.1, budgets.resolution.0, budgets.resolution.1
        )),
    });
    for (name, unit) in LIMITS {
        let limit = budgets.limit(name).expect("known budget");
        let value = measured.get(name).copied();
        let (status, note) = match value {
            Some(v) if v <= limit => (Status::Pass, None),
            Some(_) => (Status::Fail, None),
            None if require_memory && name == "peak_memory_mib" => (
                Status::Fail,
                Some("baseline-proxy mode asserts the memory budget, but memory could not be measured on this platform".into()),
            ),
            None => (Status::NotMeasured, None),
        };
        results.push(BudgetResult {
            name: name.into(),
            unit,
            bound: "at_most",
            limit,
            measured: value,
            status,
            note,
        });
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_budgets() -> Budgets {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/budgets/default.ron"
        ))
        .unwrap();
        Budgets::from_ron(&text).unwrap()
    }

    #[test]
    fn default_file_matches_the_roadmap_table() {
        let b = default_budgets();
        assert_eq!(b.resolution, (1920, 1080));
        assert_eq!(b.mean_frame_ms, 16.7);
        assert_eq!(b.worst_frame_ms, 33.3);
        assert_eq!(b.main_thread_streaming_ms, 2.0);
        assert_eq!(b.peak_memory_mib, 4096.0);
        assert_eq!(b.zoom_hemisphere_to_50m_s, 6.0);
        assert_eq!(b.full_detail_after_stop_s, 1.0);
        assert_eq!(b.edit_to_visible_ms, 100.0);
        assert_eq!(b.load_to_interactive_s, 5.0);
    }

    #[test]
    fn overrides() {
        let mut b = default_budgets();
        b.apply_override("mean_frame_ms=0.5").unwrap();
        assert_eq!(b.mean_frame_ms, 0.5);
        b.apply_override(" peak_memory_mib = 100 ").unwrap();
        assert_eq!(b.peak_memory_mib, 100.0);
        b.apply_override("resolution=1280x720").unwrap();
        assert_eq!(b.resolution, (1280, 720));
        assert!(b.apply_override("mean_frame_ms").is_err());
        assert!(b.apply_override("nope=1").is_err());
        assert!(b.apply_override("mean_frame_ms=abc").is_err());
        assert!(b.apply_override("mean_frame_ms=-1").is_err());
        assert!(b.apply_override("resolution=0x5").is_err());
    }

    #[test]
    fn evaluation() {
        let b = default_budgets();
        let mut m = Measurements::new();
        m.insert("mean_frame_ms", 10.0);
        m.insert("worst_frame_ms", 40.0);
        let r = evaluate(&b, &m, (1920, 1080), false);
        let status = |name: &str| r.iter().find(|x| x.name == name).unwrap().status;
        assert_eq!(status("resolution_pixels"), Status::Pass);
        assert_eq!(status("mean_frame_ms"), Status::Pass);
        assert_eq!(status("worst_frame_ms"), Status::Fail);
        assert_eq!(status("peak_memory_mib"), Status::NotMeasured);
        assert_eq!(status("edit_to_visible_ms"), Status::NotMeasured);

        let r = evaluate(&b, &m, (1280, 720), true);
        let status = |name: &str| r.iter().find(|x| x.name == name).unwrap().status;
        assert_eq!(status("resolution_pixels"), Status::Fail);
        assert_eq!(
            status("peak_memory_mib"),
            Status::Fail,
            "proxy asserts memory"
        );
    }

    #[test]
    fn limit_equal_to_measurement_passes() {
        let b = default_budgets();
        let mut m = Measurements::new();
        m.insert("mean_frame_ms", 16.7);
        let r = evaluate(&b, &m, (1920, 1080), false);
        assert_eq!(r[1].status, Status::Pass);
    }
}
