//! Signs that other work on the machine competed with the run.
//!
//! A development machine is rarely idle. Frame times measured while other
//! processes saturate the CPU include that contention, and a stutter may be the
//! scheduler, not the engine. The report records the load average and how often
//! the bench process was preempted, and marks a busy run provisional.

/// One-, five-, and fifteen-minute load averages.
#[cfg(unix)]
pub fn load_average() -> Option<[f64; 3]> {
    let mut loads = [0.0f64; 3];
    // SAFETY: `loads` has room for the three values requested.
    let n = unsafe { libc::getloadavg(loads.as_mut_ptr(), 3) };
    (n == 3).then_some(loads)
}

#[cfg(not(unix))]
pub fn load_average() -> Option<[f64; 3]> {
    None
}

/// Involuntary context switches of this process so far: times the OS took a
/// thread off a CPU before it chose to yield.
#[cfg(unix)]
pub fn involuntary_context_switches() -> Option<u64> {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid, writable rusage.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    (rc == 0).then(|| usage.ru_nivcsw.max(0) as u64)
}

#[cfg(not(unix))]
pub fn involuntary_context_switches() -> Option<u64> {
    None
}

/// Whether a one-minute load average means the machine was oversubscribed.
pub fn busy(load_1min: f64, logical_cores: usize) -> bool {
    load_1min > logical_cores as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_available_on_unix() {
        if cfg!(unix) {
            let loads = load_average().unwrap();
            assert!(loads.iter().all(|l| l.is_finite() && *l >= 0.0));
            assert!(involuntary_context_switches().is_some());
        }
    }

    #[test]
    fn busy_means_more_runnable_work_than_cores() {
        assert!(!busy(9.9, 10));
        assert!(!busy(10.0, 10));
        assert!(busy(132.0, 10));
    }
}
