#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum DeviceTier {
    Low,
    Mid,
    Flagship,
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

    pub fn detect(vendor_id: u32, device_name: &str, api_version: u32) -> Self {
        let lower = device_name.to_ascii_lowercase();
        let is_mali_g52 = vendor_id == Self::VENDOR_ARM && lower.contains("g52");
        let is_adreno_6xx = vendor_id == Self::VENDOR_QUALCOMM && lower.contains("adreno (tm) 6");
        let is_powervr = vendor_id == Self::VENDOR_POWERVR;

        let tier = if is_mali_g52 || is_powervr || api_version < ash::vk::make_api_version(0, 1, 2, 0) {
            DeviceTier::Low
        } else if is_adreno_6xx {
            DeviceTier::Mid
        } else {
            DeviceTier::Flagship
        };

        Self {
            tier,
            avoid_subpass_post_process: is_mali_g52,
            disable_msaa: is_mali_g52 || is_powervr,
            disable_extended_dynamic_state: is_adreno_6xx,
            isolate_compute_cmd_buffers: is_adreno_6xx,
            use_r11g11b10f_hdr: matches!(tier, DeviceTier::Low),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DeviceQuirks, DeviceTier};

    #[test]
    fn mali_g52_quirks_enforce_msaa_and_subpass_bans() {
        let q = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G52 MC2",
            ash::vk::make_api_version(0, 1, 1, 130),
        );
        assert_eq!(q.tier, DeviceTier::Low);
        assert!(q.avoid_subpass_post_process);
        assert!(q.disable_msaa);
        assert!(q.use_r11g11b10f_hdr);
    }

    #[test]
    fn adreno_6xx_quirks_disable_dynamic_state_and_isolate_compute() {
        let q = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno (TM) 618",
            ash::vk::make_api_version(0, 1, 1, 128),
        );
        assert!(q.disable_extended_dynamic_state);
        assert!(q.isolate_compute_cmd_buffers);
    }
}
