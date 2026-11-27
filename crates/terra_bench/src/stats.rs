//! Frame-time statistics.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameStats {
    pub frames: usize,
    pub mean_ms: f64,
    pub min_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub stddev_ms: f64,
    pub mean_fps: f64,
    /// Frames over `stutter_threshold_ms`, the worst-frame budget.
    pub stutters: usize,
    pub stutter_threshold_ms: f64,
}

/// Statistics over frame times in milliseconds. `None` if there are none.
pub fn frame_stats(frames_ms: &[f32], stutter_threshold_ms: f64) -> Option<FrameStats> {
    if frames_ms.is_empty() {
        return None;
    }
    // Frame times are stored as f32. Compare against the threshold at the same
    // precision, so a frame recorded at exactly the budget is not a stutter.
    let threshold = f64::from(stutter_threshold_ms as f32);
    let mut sorted: Vec<f64> = frames_ms.iter().map(|&v| f64::from(v)).collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let mean = sorted.iter().sum::<f64>() / n as f64;
    let variance = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64;
    Some(FrameStats {
        frames: n,
        mean_ms: mean,
        min_ms: sorted[0],
        p50_ms: percentile(&sorted, 50.0),
        p90_ms: percentile(&sorted, 90.0),
        p95_ms: percentile(&sorted, 95.0),
        p99_ms: percentile(&sorted, 99.0),
        max_ms: sorted[n - 1],
        stddev_ms: variance.sqrt(),
        mean_fps: if mean > 0.0 { 1000.0 / mean } else { 0.0 },
        stutters: sorted.iter().filter(|&&v| v > threshold).count(),
        stutter_threshold_ms,
    })
}

/// Nearest-rank percentile of sorted data.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_statistics() {
        let frames: Vec<f32> = (1..=100).map(|v| v as f32).collect();
        let s = frame_stats(&frames, 95.5).unwrap();
        assert_eq!(s.frames, 100);
        assert_eq!(s.mean_ms, 50.5);
        assert_eq!(s.min_ms, 1.0);
        assert_eq!(s.max_ms, 100.0);
        assert_eq!(s.p50_ms, 50.0);
        assert_eq!(s.p95_ms, 95.0);
        assert_eq!(s.p99_ms, 99.0);
        assert_eq!(s.stutters, 5);
        assert!((s.stddev_ms - 28.866).abs() < 1e-3);
    }

    #[test]
    fn single_frame_and_empty() {
        assert!(frame_stats(&[], 33.3).is_none());
        let s = frame_stats(&[4.0], 33.3).unwrap();
        assert_eq!(
            (s.p50_ms, s.p99_ms, s.max_ms, s.stutters),
            (4.0, 4.0, 4.0, 0)
        );
        assert_eq!(s.mean_fps, 250.0);
    }

    #[test]
    fn a_frame_exactly_at_the_threshold_is_not_a_stutter() {
        let s = frame_stats(&[33.3, 33.4], 33.4).unwrap();
        assert_eq!(s.stutters, 0);
    }
}
