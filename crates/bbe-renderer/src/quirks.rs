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

fn normalize_device_name(device_name: &str) -> String {
    device_name
        .to_ascii_lowercase()
        .replace("(tm)", " ")
        .replace('\u{2122}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_adreno_model(normalized: &str) -> Option<u32> {
    let idx = normalized.find("adreno")?;
    let rest = &normalized[idx + "adreno".len()..];
    let digits_start = rest.find(|c: char| c.is_ascii_digit())?;
    let digits: String = rest[digits_start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

fn classify_mali_tier(normalized: &str, api_version: u32) -> DeviceTier {
    let mut saw_flagship = false;
    let mut saw_mid = false;
    let mut saw_low = false;
    for token in normalized.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if token == "immortalis"
            || matches!(token, "g78" | "g710" | "g715" | "g720" | "g725")
        {
            saw_flagship = true;
        } else if matches!(token, "g57" | "g68" | "g76" | "g77" | "g610" | "g615" | "g620") {
            saw_mid = true;
        } else if matches!(token, "g31" | "g51" | "g52")
            || (token.starts_with('t')
                && token.len() > 1
                && token[1..].chars().all(|c| c.is_ascii_digit()))
        {
            saw_low = true;
        }
    }
    if saw_flagship {
        DeviceTier::Flagship
    } else if saw_mid {
        DeviceTier::Mid
    } else if saw_low {
        DeviceTier::Low
    } else if api_version < ash::vk::make_api_version(0, 1, 2, 0) {
        DeviceTier::Low
    } else {
        DeviceTier::Mid
    }
}

fn classify_adreno_tier(model: Option<u32>, api_version: u32) -> DeviceTier {
    match model {
        Some(n) if n >= 730 => DeviceTier::Flagship,
        Some(619..=729) => DeviceTier::Mid,
        Some(_) => DeviceTier::Low,
        None => {
            if api_version < ash::vk::make_api_version(0, 1, 2, 0) {
                DeviceTier::Low
            } else {
                DeviceTier::Mid
            }
        }
    }
}

impl DeviceQuirks {
    pub const VENDOR_ARM: u32 = 0x13B5;
    pub const VENDOR_QUALCOMM: u32 = 0x5143;
    pub const VENDOR_POWERVR: u32 = 0x1010;
    pub const VENDOR_SAMSUNG: u32 = 0x144D;

    pub fn detect(vendor_id: u32, device_name: &str, api_version: u32) -> Self {
        let normalized = normalize_device_name(device_name);
        let is_arm = vendor_id == Self::VENDOR_ARM;
        let is_qualcomm = vendor_id == Self::VENDOR_QUALCOMM;
        let is_powervr = vendor_id == Self::VENDOR_POWERVR;

        let is_mali_g52 = is_arm
            && normalized
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|t| t == "g52");
        let adreno_model = if is_qualcomm {
            parse_adreno_model(&normalized)
        } else {
            None
        };
        let is_adreno_6xx = matches!(adreno_model, Some(600..=699));

        let tier = if is_powervr {
            DeviceTier::Low
        } else if is_arm {
            classify_mali_tier(&normalized, api_version)
        } else if is_qualcomm {
            classify_adreno_tier(adreno_model, api_version)
        } else if api_version < ash::vk::make_api_version(0, 1, 2, 0) {
            DeviceTier::Low
        } else {
            DeviceTier::Flagship
        };

        let is_mobile_tbdr = is_arm || is_qualcomm || is_powervr;

        Self {
            tier,
            avoid_subpass_post_process: is_mali_g52,
            disable_msaa: is_mali_g52 || is_powervr,
            disable_extended_dynamic_state: is_adreno_6xx,
            isolate_compute_cmd_buffers: is_adreno_6xx,
            use_r11g11b10f_hdr: is_mobile_tbdr || matches!(tier, DeviceTier::Low),
        }
    }

    pub fn prefer_16bit_shadows(&self) -> bool {
        matches!(self.tier, DeviceTier::Low)
    }

    pub fn max_anisotropy(&self) -> f32 {
        match self.tier {
            DeviceTier::Low | DeviceTier::Mid => 4.0,
            DeviceTier::Flagship => 8.0,
        }
    }

    pub fn compact_mobile_bloom(&self) -> bool {
        self.use_r11g11b10f_hdr || matches!(self.tier, DeviceTier::Low | DeviceTier::Mid)
    }

    pub fn use_nearest_sky_env_mips(&self) -> bool {
        self.use_r11g11b10f_hdr || matches!(self.tier, DeviceTier::Low)
    }

    pub fn default_render_scale_cap(&self) -> f32 {
        match self.tier {
            DeviceTier::Low => 0.9,
            DeviceTier::Mid | DeviceTier::Flagship => 1.0,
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
        assert_eq!(q.tier, DeviceTier::Low);
        assert!(q.disable_extended_dynamic_state);
        assert!(q.isolate_compute_cmd_buffers);
        assert!(q.use_r11g11b10f_hdr);
    }

    #[test]
    fn mali_mid_and_flagship_tier_detection() {
        let g57 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G57 MC2",
            ash::vk::make_api_version(0, 1, 1, 177),
        );
        assert_eq!(g57.tier, DeviceTier::Mid);
        assert!(!g57.avoid_subpass_post_process);
        assert!(!g57.disable_msaa);
        assert!(g57.use_r11g11b10f_hdr);

        let g68 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G68 MC4",
            ash::vk::make_api_version(0, 1, 2, 182),
        );
        assert_eq!(g68.tier, DeviceTier::Mid);
        assert!(!g68.avoid_subpass_post_process);
        assert!(!g68.disable_msaa);
        assert!(g68.use_r11g11b10f_hdr);

        let g710 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G710 MC10",
            ash::vk::make_api_version(0, 1, 3, 231),
        );
        assert_eq!(g710.tier, DeviceTier::Flagship);
        assert!(!g710.avoid_subpass_post_process);
        assert!(!g710.disable_msaa);
        assert!(g710.use_r11g11b10f_hdr);
    }

    #[test]
    fn adreno_mid_and_flagship_tier_detection() {
        let a619 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno 619",
            ash::vk::make_api_version(0, 1, 1, 128),
        );
        assert_eq!(a619.tier, DeviceTier::Mid);
        assert!(a619.disable_extended_dynamic_state);
        assert!(a619.isolate_compute_cmd_buffers);
        assert!(a619.use_r11g11b10f_hdr);

        let a642l = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno 642L",
            ash::vk::make_api_version(0, 1, 1, 128),
        );
        assert_eq!(a642l.tier, DeviceTier::Mid);
        assert!(a642l.disable_extended_dynamic_state);
        assert!(a642l.isolate_compute_cmd_buffers);
        assert!(a642l.use_r11g11b10f_hdr);

        let a710 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno (TM) 710",
            ash::vk::make_api_version(0, 1, 3, 250),
        );
        assert_eq!(a710.tier, DeviceTier::Mid);
        assert!(!a710.disable_extended_dynamic_state);
        assert!(!a710.isolate_compute_cmd_buffers);
        assert!(a710.use_r11g11b10f_hdr);

        let a740 = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno 740",
            ash::vk::make_api_version(0, 1, 3, 250),
        );
        assert_eq!(a740.tier, DeviceTier::Flagship);
        assert!(!a740.disable_extended_dynamic_state);
        assert!(!a740.isolate_compute_cmd_buffers);
        assert!(a740.use_r11g11b10f_hdr);
    }

    #[test]
    fn desktop_and_lavapipe_keep_flagship_without_mobile_hdr_override() {
        let lavapipe = DeviceQuirks::detect(
            0x10005,
            "llvmpipe (LLVM 15.0.7, 256 bits)",
            ash::vk::make_api_version(0, 1, 3, 255),
        );
        assert_eq!(lavapipe.tier, DeviceTier::Flagship);
        assert!(!lavapipe.use_r11g11b10f_hdr);
        assert!(!lavapipe.disable_msaa);
        assert!(!lavapipe.avoid_subpass_post_process);
        assert!(!lavapipe.disable_extended_dynamic_state);
        assert!(!lavapipe.isolate_compute_cmd_buffers);
        assert!(!lavapipe.prefer_16bit_shadows());
        assert_eq!(lavapipe.max_anisotropy(), 8.0);
        assert!(!lavapipe.compact_mobile_bloom());
        assert!(!lavapipe.use_nearest_sky_env_mips());
        assert_eq!(lavapipe.default_render_scale_cap(), 1.0);
    }

    #[test]
    fn mobile_tiers_share_equal_shadow_anisotropy_bloom_and_scale_tuning() {
        let mali_low = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G52 MC2",
            ash::vk::make_api_version(0, 1, 1, 130),
        );
        let adreno_low = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno (TM) 618",
            ash::vk::make_api_version(0, 1, 1, 128),
        );
        let mali_mid = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G68 MC4",
            ash::vk::make_api_version(0, 1, 2, 182),
        );
        let adreno_mid = DeviceQuirks::detect(
            DeviceQuirks::VENDOR_QUALCOMM,
            "Adreno 642L",
            ash::vk::make_api_version(0, 1, 1, 128),
        );
        for q in [mali_low, adreno_low] {
            assert!(q.prefer_16bit_shadows());
        }
        for q in [mali_mid, adreno_mid] {
            assert!(!q.prefer_16bit_shadows());
        }
        for q in [mali_low, adreno_low, mali_mid, adreno_mid] {
            assert_eq!(q.max_anisotropy(), 4.0);
            assert!(q.compact_mobile_bloom());
            assert!(q.use_nearest_sky_env_mips());
        }
        assert_eq!(mali_low.default_render_scale_cap(), 0.9);
        assert_eq!(adreno_low.default_render_scale_cap(), 0.9);
        assert_eq!(mali_mid.default_render_scale_cap(), 1.0);
        assert_eq!(adreno_mid.default_render_scale_cap(), 1.0);
    }
}
