#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum DeviceTier {
    Universal,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct DeviceQuirks {
    pub tier: DeviceTier,
    pub avoid_subpass_post_process: bool,
    pub disable_msaa: bool,
    pub disable_extended_dynamic_state: bool,
    pub isolate_compute_cmd_buffers: bool,
    pub use_r11g11b10f_hdr: bool,
}

impl DeviceQuirks {
    pub const VENDOR_ARM: u32 = 0x13B5;
    pub const VENDOR_QUALCOMM: u32 = 0x5143;
    pub const VENDOR_POWERVR: u32 = 0x1010;
    pub const VENDOR_SAMSUNG: u32 = 0x144D;

    pub fn detect(_vendor_id: u32, _device_name: &str, _api_version: u32) -> Self {
        Self {
            tier: DeviceTier::Universal,
            avoid_subpass_post_process: false,
            disable_msaa: false,
            disable_extended_dynamic_state: false,
            isolate_compute_cmd_buffers: false,
            use_r11g11b10f_hdr: false,
        }
    }

    pub fn prefer_16bit_shadows(&self) -> bool {
        false
    }

    pub fn max_anisotropy(&self) -> f32 {
        16.0
    }

    pub fn compact_mobile_bloom(&self) -> bool {
        false
    }

    pub fn use_nearest_sky_env_mips(&self) -> bool {
        false
    }

    pub fn default_render_scale_cap(&self) -> f32 {
        2.0
    }
}

#[cfg(test)]
mod tests {
    use super::{DeviceQuirks, DeviceTier};

    #[test]
    fn universal_quirks_never_downgrade_any_device() {
        for (vendor, name) in [
            (DeviceQuirks::VENDOR_ARM, "Mali-G52 MC2"),
            (DeviceQuirks::VENDOR_ARM, "Mali-G710 MC10"),
            (DeviceQuirks::VENDOR_QUALCOMM, "Adreno (TM) 618"),
            (DeviceQuirks::VENDOR_QUALCOMM, "Adreno 740"),
            (DeviceQuirks::VENDOR_POWERVR, "PowerVR Rogue"),
            (0x10DE, "Desktop GPU"),
        ] {
            let q = DeviceQuirks::detect(vendor, name, ash::vk::make_api_version(0, 1, 1, 130));
            assert_eq!(q.tier, DeviceTier::Universal);
            assert!(!q.disable_msaa);
            assert!(!q.avoid_subpass_post_process);
            assert!(!q.use_r11g11b10f_hdr);
            assert_eq!(q.default_render_scale_cap(), 2.0);
            assert!(!q.prefer_16bit_shadows());
            assert!(!q.compact_mobile_bloom());
            assert!(!q.use_nearest_sky_env_mips());
            assert_eq!(q.max_anisotropy(), 16.0);
        }
    }
}
