//! GPU memory allocated by this process, as far as the backend reports it.
//!
//! What is measurable differs by platform:
//!
//! - **Metal (macOS)**: `MTLDevice.currentAllocatedSize`, the bytes the Metal
//!   device has allocated for this process. On Apple silicon the GPU shares system
//!   memory, and these allocations are also counted in the process's physical
//!   footprint, so they are part of the process total, not in addition to it.
//! - **Vulkan, DX12**: wgpu's HAL counters for buffer, texture, and acceleration
//!   structure memory. These count what wgpu allocated through its allocator, not
//!   driver-internal memory. On a discrete GPU this is VRAM that the process's
//!   resident set does not include.
//! - **Other backends** (GL, WebGPU): nothing; `allocated_bytes` is `None`.

use bevy::render::renderer::RenderDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuMemory {
    pub allocated_bytes: Option<u64>,
    /// How `allocated_bytes` was obtained.
    pub method: &'static str,
}

pub fn query(device: &RenderDevice) -> GpuMemory {
    let device = device.wgpu_device();

    #[cfg(target_vendor = "apple")]
    {
        use objc2_metal::MTLDevice;
        // SAFETY: the HAL device is only borrowed to read a property; no wgpu
        // state is modified and the guard is dropped before returning.
        if let Some(hal) = unsafe { device.as_hal::<wgpu::hal::api::Metal>() } {
            return GpuMemory {
                allocated_bytes: Some(hal.raw_device().currentAllocatedSize() as u64),
                method: "MTLDevice.currentAllocatedSize",
            };
        }
    }

    let hal = device.get_internal_counters().hal;
    let tracked = hal.buffer_memory.read()
        + hal.texture_memory.read()
        + hal.acceleration_structure_memory.read();
    if tracked > 0 {
        GpuMemory {
            allocated_bytes: Some(tracked as u64),
            method: "wgpu HAL counters: buffer + texture + acceleration-structure memory",
        }
    } else {
        GpuMemory {
            allocated_bytes: None,
            method: "not reported by this backend",
        }
    }
}
