//! Process memory, measured the way each platform allows.
//!
//! The budget is "process memory, including GPU allocations". How much of that a
//! process can see about itself depends on the platform:
//!
//! - **macOS**: the physical footprint (`ri_phys_footprint` from
//!   `proc_pid_rusage`), the figure Activity Monitor shows as Memory. On Apple
//!   silicon the GPU uses system memory, and Metal allocations are charged to the
//!   process footprint, so this one number covers CPU and GPU memory. The kernel
//!   also tracks the lifetime peak. Sampling costs about a microsecond, so it is
//!   done every frame.
//! - **Linux**: resident set size from `/proc/self/status` (`VmRSS`, and `VmHWM`
//!   for the peak). VRAM on a discrete GPU is not included. Sampled ten times a
//!   second.
//! - **Other platforms, including Windows**: the process memory `sysinfo` reports
//!   (the working set on Windows), sampled ten times a second. Dedicated VRAM is
//!   not included. Not yet run on Windows.
//!
//! On platforms where the process figure excludes the GPU, the bench adds the GPU
//! bytes wgpu reports (see `terra_engine::gpu_memory`) and labels the sum
//! approximate.

/// One reading of this process's memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemory {
    pub current_bytes: u64,
    /// Highest value since the process started, if the OS tracks it.
    pub lifetime_peak_bytes: Option<u64>,
}

/// What this platform's process figure is.
pub struct Method {
    pub name: &'static str,
    /// Whether GPU allocations are already counted in the process figure.
    pub includes_gpu: bool,
    /// How GPU memory relates to the process figure, in plain words.
    pub gpu_coverage: &'static str,
    /// Whether sampling is cheap enough to do every frame.
    pub every_frame: bool,
}

#[cfg(target_os = "macos")]
pub const METHOD: Method = Method {
    name: "macOS physical footprint (proc_pid_rusage ri_phys_footprint)",
    includes_gpu: true,
    gpu_coverage: "Included. Apple silicon has unified memory and Metal allocations are charged to the process footprint. The GPU figure (MTLDevice.currentAllocatedSize) is reported alongside as a subset, not added.",
    every_frame: true,
};

#[cfg(target_os = "linux")]
pub const METHOD: Method = Method {
    name: "Linux resident set size (/proc/self/status VmRSS, VmHWM)",
    includes_gpu: false,
    gpu_coverage: "Not included in the resident set. The peak adds wgpu's tracked GPU allocations, which omit driver-internal memory, so it is approximate.",
    every_frame: false,
};

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub const METHOD: Method = Method {
    name: "sysinfo process memory (working set on Windows)",
    includes_gpu: false,
    gpu_coverage: "Not included in the working set. The peak adds wgpu's tracked GPU allocations, which omit driver-internal memory, so it is approximate. Unverified on this platform.",
    every_frame: false,
};

#[cfg(target_os = "macos")]
pub fn sample() -> Option<ProcessMemory> {
    let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a correctly sized, writable rusage_info_v4, matching the
    // RUSAGE_INFO_V4 flavor requested.
    let rc = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            (&mut info as *mut libc::rusage_info_v4).cast(),
        )
    };
    (rc == 0).then_some(ProcessMemory {
        current_bytes: info.ri_phys_footprint,
        lifetime_peak_bytes: Some(info.ri_lifetime_max_phys_footprint),
    })
}

#[cfg(target_os = "linux")]
pub fn sample() -> Option<ProcessMemory> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let field = |key: &str| {
        status.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?;
            let kib: u64 = rest.trim().trim_end_matches("kB").trim().parse().ok()?;
            Some(kib * 1024)
        })
    };
    Some(ProcessMemory {
        current_bytes: field("VmRSS:")?,
        lifetime_peak_bytes: field("VmHWM:"),
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn sample() -> Option<ProcessMemory> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = sysinfo::get_current_pid().ok()?;
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let process = system.process(pid)?;
    Some(ProcessMemory {
        current_bytes: process.memory(),
        lifetime_peak_bytes: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_works() {
        let m = sample().expect("process memory is measurable on the development platforms");
        assert!(m.current_bytes > 0);
        // The kernel updates the lifetime peak separately from the current
        // balance, so while another thread is allocating, one reading can show a
        // peak slightly below the current value. Only check that it is reported.
        if let Some(peak) = m.lifetime_peak_bytes {
            assert!(peak > 0);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn footprint_sees_a_large_allocation() {
        let before = sample().unwrap().current_bytes;
        let block = vec![1u8; 256 << 20];
        std::hint::black_box(&block);
        let after = sample().unwrap().current_bytes;
        drop(block);
        assert!(
            after >= before + (200 << 20),
            "footprint rose by {} bytes",
            after as i64 - before as i64
        );
    }
}
