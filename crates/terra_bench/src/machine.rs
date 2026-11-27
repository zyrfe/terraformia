//! A description of the machine a run happened on, for the report.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Machine {
    pub cpu: String,
    pub arch: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    /// Apple silicon performance and efficiency cores (`hw.perflevel0/1`).
    pub performance_cores: Option<u32>,
    pub efficiency_cores: Option<u32>,
    pub ram_bytes: u64,
    pub os: String,
    pub kernel: Option<String>,
    /// Hardware model identifier, such as `MacBookPro18,2`.
    pub model: Option<String>,
    /// Filled in once the renderer has chosen an adapter.
    pub gpu: Option<Gpu>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gpu {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver: String,
    pub driver_info: String,
}

impl Machine {
    pub fn describe() -> Self {
        use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        );
        let cpu = system
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|b| !b.is_empty())
            .or_else(|| sysctl_string("machdep.cpu.brand_string"))
            .unwrap_or_else(|| "unknown".into());
        let os = System::long_os_version()
            .or_else(System::name)
            .unwrap_or_else(|| std::env::consts::OS.into());
        Self {
            cpu,
            arch: System::cpu_arch(),
            physical_cores: System::physical_core_count(),
            logical_cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            performance_cores: sysctl_u32("hw.perflevel0.physicalcpu"),
            efficiency_cores: sysctl_u32("hw.perflevel1.physicalcpu"),
            ram_bytes: system.total_memory(),
            os,
            kernel: System::kernel_version(),
            model: sysctl_string("hw.model"),
            gpu: None,
        }
    }

    /// One line for the console.
    pub fn summary(&self) -> String {
        let cores = match (self.performance_cores, self.efficiency_cores) {
            (Some(p), Some(e)) => format!("{} cores ({p}P+{e}E)", p + e),
            _ => format!(
                "{} cores",
                self.physical_cores.unwrap_or(self.logical_cores)
            ),
        };
        let gpu = self.gpu.as_ref().map_or_else(
            || "GPU unknown".into(),
            |g| format!("{} ({})", g.name, g.backend),
        );
        format!(
            "{}, {cores}, {:.0} GiB, {}, {gpu}",
            self.cpu,
            self.ram_bytes as f64 / f64::from(1u32 << 30),
            self.os
        )
    }
}

#[cfg(target_os = "macos")]
fn sysctl_raw(name: &str) -> Option<Vec<u8>> {
    let cname = std::ffi::CString::new(name).ok()?;
    let mut len: libc::size_t = 0;
    // SAFETY: a null output buffer asks only for the value's length.
    let rc = unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    // SAFETY: `buf` has room for `len` bytes, the length the kernel just reported.
    let rc = unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0).then(|| {
        buf.truncate(len);
        buf
    })
}

#[cfg(target_os = "macos")]
fn sysctl_string(name: &str) -> Option<String> {
    let bytes = sysctl_raw(name)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(target_os = "macos")]
fn sysctl_u32(name: &str) -> Option<u32> {
    let bytes = sysctl_raw(name)?;
    Some(u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?))
}

#[cfg(not(target_os = "macos"))]
fn sysctl_string(_: &str) -> Option<String> {
    None
}

#[cfg(not(target_os = "macos"))]
fn sysctl_u32(_: &str) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_this_machine() {
        let m = Machine::describe();
        assert!(m.logical_cores >= 1);
        assert!(m.ram_bytes > 0);
        assert_ne!(m.cpu, "unknown");
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert!(
                m.performance_cores.is_some(),
                "Apple silicon reports core types"
            );
            assert!(m.model.is_some());
        }
    }
}
