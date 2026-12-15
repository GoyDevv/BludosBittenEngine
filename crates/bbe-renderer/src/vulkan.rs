use crate::quirks::DeviceQuirks;
use ash::vk;

pub struct PipelineCacheKey {
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver_version: u32,
    pub cache_uuid: [u8; vk::UUID_SIZE],
    pub shader_hash: u64,
}

impl PipelineCacheKey {
    pub fn to_filename(&self) -> String {
        format!(
            "bbe_pso_{:04x}_{:04x}_{:08x}_{:016x}.bin",
            self.vendor_id, self.device_id, self.driver_version, self.shader_hash
        )
    }
}

pub fn select_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    prefer_16bit_shadow: bool,
) -> vk::Format {
    let candidates: &[vk::Format] = if prefer_16bit_shadow {
        &[
            vk::Format::D16_UNORM,
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
        ]
    } else {
        &[
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D16_UNORM,
        ]
    };

    for &fmt in candidates {
        let props = unsafe { instance.get_physical_device_format_properties(physical_device, fmt) };
        if props
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
        {
            return fmt;
        }
    }
    vk::Format::D16_UNORM
}

pub fn select_hdr_color_format(quirks: &DeviceQuirks) -> vk::Format {
    if quirks.use_r11g11b10f_hdr {
        vk::Format::B10G11R11_UFLOAT_PACK32
    } else {
        vk::Format::R16G16B16A16_SFLOAT
    }
}

pub fn pick_pre_transform(caps: &vk::SurfaceCapabilitiesKHR) -> vk::SurfaceTransformFlagsKHR {
    if caps
        .supported_transforms
        .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
    {
        caps.current_transform
    } else {
        caps.current_transform
    }
}
