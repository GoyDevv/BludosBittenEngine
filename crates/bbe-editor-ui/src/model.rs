use bbe_engine::gizmo::{Mat4, Quat, Vec3, Vec4};
use bbe_renderer::mesh::PrimitiveShape;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_UNDO_STEPS: usize = 48;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeKind {
    Environment,
    Cube,
    Sphere,
    Cylinder,
    Capsule,
    Plane,
    Mesh3D,
    SunLight,
    DirectionalLight,
    PointLight,
    SpotLight,
    PointLightLite,
    SpotLightLite,
    Camera,
    AudioSource,
    TriggerZone,
    Node3D,
    Decal,
    ReflectionProbe,
    Skeleton3D,
    Bone3D,
    AnimationPlayer,
    CharacterBody3D,
    Joint3D,
    SpawnPoint,
    NavigationRegion3D,
    AudioListener3D,
    Billboard3D,
    WaterVolume3D,
    Spline3D,
    FogVolume3D,
    VolumetricCloud3D,
    Occluder3D,
    WindZone3D,
    AreaLight,
    Sprite2D,
    Camera2D,
    Tilemap2D,
    ParticleEmitter,
    Script,
    Gui,
    UiFrame,
    UiTextView,
    UiTextButton,
    UiJoyStick,
    UiImageView,
    UiImageButton,
    UiProgressBar,
    UiSlider,
    UiToggle,
    UiPanel,
}

impl NodeKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Environment => "Environment",
            Self::Cube => "Cube",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Capsule => "Capsule",
            Self::Plane => "Plane",
            Self::Mesh3D => "Mesh3D",
            Self::SunLight => "SunLight",
            Self::DirectionalLight => "DirectionalLight",
            Self::PointLight => "PointLight",
            Self::SpotLight => "SpotLight",
            Self::PointLightLite => "PointLightLite",
            Self::SpotLightLite => "SpotLightLite",
            Self::Camera => "Camera3D",
            Self::AudioSource => "AudioSource",
            Self::TriggerZone => "TriggerZone",
            Self::Node3D => "Node3D",
            Self::Decal => "Decal",
            Self::ReflectionProbe => "ReflectionProbe",
            Self::Skeleton3D => "Skeleton3D",
            Self::Bone3D => "Bone3D",
            Self::AnimationPlayer => "AnimationPlayer",
            Self::CharacterBody3D => "CharacterBody3D",
            Self::Joint3D => "Joint3D",
            Self::SpawnPoint => "SpawnPoint",
            Self::NavigationRegion3D => "NavigationRegion3D",
            Self::AudioListener3D => "AudioListener3D",
            Self::Billboard3D => "Billboard3D",
            Self::WaterVolume3D => "WaterVolume3D",
            Self::Spline3D => "Spline3D",
            Self::FogVolume3D => "FogVolume3D",
            Self::VolumetricCloud3D => "VolumetricCloud3D",
            Self::Occluder3D => "Occluder3D",
            Self::WindZone3D => "WindZone3D",
            Self::AreaLight => "AreaLight",
            Self::Sprite2D => "Sprite2D",
            Self::Camera2D => "Camera2D",
            Self::Tilemap2D => "Tilemap2D",
            Self::ParticleEmitter => "ParticleEmitter",
            Self::Script => "Script",
            Self::Gui => "GUI",
            Self::UiFrame => "Frame",
            Self::UiTextView => "TextView",
            Self::UiTextButton => "TextButton",
            Self::UiJoyStick => "JoyStick",
            Self::UiImageView => "ImageView",
            Self::UiImageButton => "ImageButton",
            Self::UiProgressBar => "ProgressBar",
            Self::UiSlider => "Slider",
            Self::UiToggle => "Toggle",
            Self::UiPanel => "Panel",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Environment => "ENV",
            Self::Cube => "BOX",
            Self::Sphere => "SPH",
            Self::Cylinder => "CYL",
            Self::Capsule => "CAP",
            Self::Plane => "PLN",
            Self::Mesh3D => "MSH",
            Self::SunLight => "SUN",
            Self::DirectionalLight => "DIR",
            Self::PointLight => "PNT",
            Self::SpotLight => "SPT",
            Self::PointLightLite => "PNTL",
            Self::SpotLightLite => "SPTL",
            Self::Camera => "CAM",
            Self::AudioSource => "AUD",
            Self::TriggerZone => "TRG",
            Self::Node3D => "N3D",
            Self::Decal => "DEC",
            Self::ReflectionProbe => "PRB",
            Self::Skeleton3D => "SKL",
            Self::Bone3D => "BON",
            Self::AnimationPlayer => "ANM",
            Self::CharacterBody3D => "CHR",
            Self::Joint3D => "JNT",
            Self::SpawnPoint => "SPN",
            Self::NavigationRegion3D => "NAV",
            Self::AudioListener3D => "LIS",
            Self::Billboard3D => "LBL",
            Self::WaterVolume3D => "WTR",
            Self::Spline3D => "SPL",
            Self::FogVolume3D => "FOG",
            Self::VolumetricCloud3D => "SMK",
            Self::Occluder3D => "OCC",
            Self::WindZone3D => "WND",
            Self::AreaLight => "ARL",
            Self::Sprite2D => "S2D",
            Self::Camera2D => "C2D",
            Self::Tilemap2D => "TIL",
            Self::ParticleEmitter => "VFX",
            Self::Script => "SCR",
            Self::Gui => "GUI",
            Self::UiFrame => "FRM",
            Self::UiTextView => "TXT",
            Self::UiTextButton => "BTN",
            Self::UiJoyStick => "JOY",
            Self::UiImageView => "IMG",
            Self::UiImageButton => "IBT",
            Self::UiProgressBar => "BAR",
            Self::UiSlider => "SLD",
            Self::UiToggle => "TGL",
            Self::UiPanel => "PNL",
        }
    }


    pub fn is_2d(self) -> bool {
        matches!(self, Self::Sprite2D | Self::Camera2D | Self::Tilemap2D)
    }

    pub fn is_3d_mesh(self) -> bool {
        matches!(
            self,
            Self::Cube
                | Self::Sphere
                | Self::Cylinder
                | Self::Capsule
                | Self::Plane
                | Self::Mesh3D
        )
    }

    pub fn is_ui_node(self) -> bool {
        matches!(
            self,
            Self::Gui
                | Self::UiFrame
                | Self::UiTextView
                | Self::UiTextButton
                | Self::UiJoyStick
                | Self::UiImageView
                | Self::UiImageButton
                | Self::UiProgressBar
                | Self::UiSlider
                | Self::UiToggle
                | Self::UiPanel
        )
    }

    pub fn is_ui_element(self) -> bool {
        matches!(
            self,
            Self::UiFrame
                | Self::UiTextView
                | Self::UiTextButton
                | Self::UiJoyStick
                | Self::UiImageView
                | Self::UiImageButton
                | Self::UiProgressBar
                | Self::UiSlider
                | Self::UiToggle
                | Self::UiPanel
        )
    }

    pub fn is_3d(self) -> bool {
        !matches!(self, Self::Environment | Self::Script)
            && !self.is_2d()
            && !self.is_ui_node()
    }

    pub fn short_tag(self) -> &'static str {
        self.badge()
    }

    pub fn is_light(self) -> bool {
        matches!(
            self,
            Self::SunLight
                | Self::DirectionalLight
                | Self::PointLight
                | Self::SpotLight
                | Self::PointLightLite
                | Self::SpotLightLite
                | Self::AreaLight
        )
    }

    pub fn is_directional_light(self) -> bool {
        matches!(self, Self::SunLight | Self::DirectionalLight)
    }

    pub fn is_lite_light(self) -> bool {
        matches!(self, Self::PointLightLite | Self::SpotLightLite)
    }

    pub fn is_point_light(self) -> bool {
        matches!(self, Self::PointLight | Self::PointLightLite)
    }

    pub fn is_spot_light(self) -> bool {
        matches!(self, Self::SpotLight | Self::SpotLightLite)
    }

    pub fn is_script(self) -> bool {
        self == Self::Script
    }

    pub fn is_deletable(self) -> bool {
        self != Self::Environment
    }

    pub fn primitive_shape(self) -> Option<PrimitiveShape> {
        match self {
            Self::Cube | Self::Mesh3D => Some(PrimitiveShape::Cube),
            Self::Sphere => Some(PrimitiveShape::Sphere),
            Self::Plane => Some(PrimitiveShape::Plane),
            Self::Cylinder => Some(PrimitiveShape::Cylinder),
            Self::Capsule => Some(PrimitiveShape::Capsule),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform3DProps {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    #[serde(default)]
    pub uniform_scale: bool,
    #[serde(skip)]
    pub runtime_rotation_quat: Option<[f32; 4]>,
}

impl Default for Transform3DProps {
    fn default() -> Self {
        Self {
            position: [0.0, 0.5, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            uniform_scale: false,
            runtime_rotation_quat: None,
        }
    }
}

fn default_opacity() -> f32 {
    1.0
}

fn default_alpha_cutoff() -> f32 {
    0.5
}

fn default_clearcoat_roughness() -> f32 {
    0.1
}

fn default_detail_scale() -> f32 {
    8.0
}

fn default_ao_strength() -> f32 {
    1.0
}

fn default_uv_scale() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_uv_offset() -> [f32; 2] {
    [0.0, 0.0]
}

fn default_normal_scale() -> f32 {
    1.0
}

fn default_metallic_channel() -> TextureChannel {
    TextureChannel::B
}

fn default_roughness_channel() -> TextureChannel {
    TextureChannel::G
}

fn default_specular() -> f32 {
    0.5
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CullMode {
    #[default]
    Back,
    Front,
    Disabled,
}

impl CullMode {
    pub const ALL: [CullMode; 3] = [CullMode::Back, CullMode::Front, CullMode::Disabled];

    pub fn label(self) -> &'static str {
        match self {
            Self::Back => "Back",
            Self::Front => "Front",
            Self::Disabled => "Disabled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureChannel {
    R,
    G,
    B,
    A,
}

impl TextureChannel {
    pub const ALL: [TextureChannel; 4] = [
        TextureChannel::R,
        TextureChannel::G,
        TextureChannel::B,
        TextureChannel::A,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::R => "R",
            Self::G => "G",
            Self::B => "B",
            Self::A => "A",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            Self::R => 0,
            Self::G => 1,
            Self::B => 2,
            Self::A => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ShadingMode {
    #[default]
    PerPixel,
    Unshaded,
}

impl ShadingMode {
    pub const ALL: [ShadingMode; 2] = [ShadingMode::PerPixel, ShadingMode::Unshaded];

    pub fn label(self) -> &'static str {
        match self {
            Self::PerPixel => "Per-Pixel",
            Self::Unshaded => "Unshaded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureWrapMode {
    Repeat,
    ClampToEdge,
    MirroredRepeat,
}

impl TextureWrapMode {
    pub const ALL: [TextureWrapMode; 3] = [
        TextureWrapMode::Repeat,
        TextureWrapMode::ClampToEdge,
        TextureWrapMode::MirroredRepeat,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Repeat => "Repeat",
            Self::ClampToEdge => "Clamp",
            Self::MirroredRepeat => "Mirror",
        }
    }
}

impl Default for TextureWrapMode {
    fn default() -> Self {
        Self::Repeat
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureFilterMode {
    Linear,
    Nearest,
}

impl TextureFilterMode {
    pub const ALL: [TextureFilterMode; 2] = [
        TextureFilterMode::Linear,
        TextureFilterMode::Nearest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Nearest => "Nearest",
        }
    }
}

impl Default for TextureFilterMode {
    fn default() -> Self {
        Self::Linear
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct MaterialPropsSerde {
    base_color: [f32; 3],
    metallic: f32,
    roughness: f32,
    emissive: f32,
    albedo_texture: Option<String>,
    normal_texture: Option<String>,
    orm_texture: Option<String>,
    ao_map: Option<String>,
    ao_strength: f32,
    metallic_map: Option<String>,
    metallic_channel: TextureChannel,
    roughness_map: Option<String>,
    roughness_channel: TextureChannel,
    emission_texture: Option<String>,
    emission_color: [f32; 3],
    emission_strength: f32,
    opacity: f32,
    alpha_mode: u8,
    alpha_cutoff: f32,
    has_packed_ao: bool,
    texture_wrap_u: TextureWrapMode,
    texture_wrap_v: TextureWrapMode,
    texture_filter: TextureFilterMode,
    uv_scale: [f32; 2],
    uv_offset: [f32; 2],
    cull_mode: Option<CullMode>,
    double_sided: bool,
    normal_scale: f32,
    specular: f32,
    shading_mode: ShadingMode,
    vertex_color_use_as_albedo: bool,
    clearcoat: f32,
    clearcoat_roughness: f32,
    subsurface: f32,
    transmission: f32,
    anisotropy: f32,
    foliage_wind_sway: f32,
    detail_scale: f32,
    detail_strength: f32,
}

impl Default for MaterialPropsSerde {
    fn default() -> Self {
        let d = MaterialProps::default();
        Self {
            base_color: d.base_color,
            metallic: d.metallic,
            roughness: d.roughness,
            emissive: d.emissive,
            albedo_texture: d.albedo_texture,
            normal_texture: d.normal_texture,
            orm_texture: d.orm_texture,
            ao_map: d.ao_map,
            ao_strength: d.ao_strength,
            metallic_map: d.metallic_map,
            metallic_channel: d.metallic_channel,
            roughness_map: d.roughness_map,
            roughness_channel: d.roughness_channel,
            emission_texture: d.emission_texture,
            emission_color: d.emission_color,
            emission_strength: d.emission_strength,
            opacity: d.opacity,
            alpha_mode: d.alpha_mode,
            alpha_cutoff: d.alpha_cutoff,
            has_packed_ao: d.has_packed_ao,
            texture_wrap_u: d.texture_wrap_u,
            texture_wrap_v: d.texture_wrap_v,
            texture_filter: d.texture_filter,
            uv_scale: d.uv_scale,
            uv_offset: d.uv_offset,
            cull_mode: None,
            double_sided: d.double_sided,
            normal_scale: d.normal_scale,
            specular: d.specular,
            shading_mode: d.shading_mode,
            vertex_color_use_as_albedo: d.vertex_color_use_as_albedo,
            clearcoat: d.clearcoat,
            clearcoat_roughness: d.clearcoat_roughness,
            subsurface: d.subsurface,
            transmission: d.transmission,
            anisotropy: d.anisotropy,
            foliage_wind_sway: d.foliage_wind_sway,
            detail_scale: d.detail_scale,
            detail_strength: d.detail_strength,
        }
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "MaterialPropsSerde")]
pub struct MaterialProps {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub albedo_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orm_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_map: Option<String>,
    #[serde(default = "default_ao_strength")]
    pub ao_strength: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic_map: Option<String>,
    #[serde(default = "default_metallic_channel")]
    pub metallic_channel: TextureChannel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness_map: Option<String>,
    #[serde(default = "default_roughness_channel")]
    pub roughness_channel: TextureChannel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emission_texture: Option<String>,
    #[serde(default)]
    pub emission_color: [f32; 3],
    #[serde(default)]
    pub emission_strength: f32,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default)]
    pub alpha_mode: u8,
    #[serde(default = "default_alpha_cutoff")]
    pub alpha_cutoff: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_packed_ao: bool,
    #[serde(default)]
    pub texture_wrap_u: TextureWrapMode,
    #[serde(default)]
    pub texture_wrap_v: TextureWrapMode,
    #[serde(default)]
    pub texture_filter: TextureFilterMode,
    #[serde(default = "default_uv_scale")]
    pub uv_scale: [f32; 2],
    #[serde(default = "default_uv_offset")]
    pub uv_offset: [f32; 2],
    #[serde(default)]
    pub cull_mode: CullMode,
    #[serde(default, skip_serializing_if = "is_false")]
    pub double_sided: bool,
    #[serde(default = "default_normal_scale")]
    pub normal_scale: f32,
    #[serde(default = "default_specular")]
    pub specular: f32,
    #[serde(default)]
    pub shading_mode: ShadingMode,
    #[serde(default, skip_serializing_if = "is_false")]
    pub vertex_color_use_as_albedo: bool,
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default = "default_clearcoat_roughness")]
    pub clearcoat_roughness: f32,
    #[serde(default)]
    pub subsurface: f32,
    #[serde(default)]
    pub transmission: f32,
    #[serde(default)]
    pub anisotropy: f32,
    #[serde(default)]
    pub foliage_wind_sway: f32,
    #[serde(default = "default_detail_scale")]
    pub detail_scale: f32,
    #[serde(default)]
    pub detail_strength: f32,
    #[serde(skip)]
    pub(crate) cull_mode_unspecified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PbrSurfacePreset {
    CarPaint,
    Glass,
    SkinWax,
    BrushedMetal,
    FoliageCutout,
}

impl PbrSurfacePreset {
    pub const ALL: [Self; 5] = [
        Self::CarPaint,
        Self::Glass,
        Self::SkinWax,
        Self::BrushedMetal,
        Self::FoliageCutout,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CarPaint => "Car Paint",
            Self::Glass => "Glass",
            Self::SkinWax => "Skin/Wax",
            Self::BrushedMetal => "Brushed",
            Self::FoliageCutout => "Foliage",
        }
    }
}

impl MaterialProps {
    pub fn apply_surface_preset(&mut self, preset: PbrSurfacePreset) {
        match preset {
            PbrSurfacePreset::CarPaint => {
                self.metallic = 0.72;
                self.roughness = 0.24;
                self.opacity = 1.0;
                self.alpha_mode = 0;
                self.clearcoat = 1.0;
                self.clearcoat_roughness = 0.06;
                self.subsurface = 0.0;
                self.transmission = 0.0;
                self.anisotropy = 0.0;
                self.foliage_wind_sway = 0.0;
                self.detail_scale = 24.0;
                self.detail_strength = 0.14;
            }
            PbrSurfacePreset::Glass => {
                self.metallic = 0.0;
                self.roughness = 0.06;
                self.opacity = 0.28;
                self.alpha_mode = 2;
                self.clearcoat = 0.65;
                self.clearcoat_roughness = 0.04;
                self.subsurface = 0.0;
                self.transmission = 0.92;
                self.anisotropy = 0.0;
                self.foliage_wind_sway = 0.0;
                self.detail_strength = 0.0;
            }
            PbrSurfacePreset::SkinWax => {
                self.metallic = 0.0;
                self.roughness = 0.42;
                self.opacity = 1.0;
                self.alpha_mode = 0;
                self.clearcoat = 0.12;
                self.clearcoat_roughness = 0.28;
                self.subsurface = 0.75;
                self.transmission = 0.0;
                self.anisotropy = 0.0;
                self.foliage_wind_sway = 0.0;
                self.detail_scale = 32.0;
                self.detail_strength = 0.12;
            }
            PbrSurfacePreset::BrushedMetal => {
                self.metallic = 0.96;
                self.roughness = 0.28;
                self.opacity = 1.0;
                self.alpha_mode = 0;
                self.clearcoat = 0.0;
                self.clearcoat_roughness = 0.1;
                self.subsurface = 0.0;
                self.transmission = 0.0;
                self.anisotropy = 0.78;
                self.foliage_wind_sway = 0.0;
                self.detail_scale = 40.0;
                self.detail_strength = 0.22;
            }
            PbrSurfacePreset::FoliageCutout => {
                self.metallic = 0.0;
                self.roughness = 0.58;
                self.opacity = 1.0;
                self.alpha_mode = 1;
                self.alpha_cutoff = 0.45;
                self.cull_mode = CullMode::Disabled;
                self.double_sided = true;
                self.clearcoat = 0.08;
                self.clearcoat_roughness = 0.35;
                self.subsurface = 0.55;
                self.transmission = 0.0;
                self.anisotropy = 0.0;
                self.foliage_wind_sway = 0.65;
                self.detail_scale = 16.0;
                self.detail_strength = 0.14;
            }
        }
    }
}

impl From<MaterialPropsSerde> for MaterialProps {
    fn from(raw: MaterialPropsSerde) -> Self {
        let cull_mode_unspecified = raw.cull_mode.is_none();
        let cull_mode = match raw.cull_mode {
            Some(mode) => mode,
            None if raw.double_sided => CullMode::Disabled,
            None => CullMode::Back,
        };
        let double_sided = cull_mode == CullMode::Disabled;
        Self {
            base_color: raw.base_color,
            metallic: raw.metallic,
            roughness: raw.roughness,
            emissive: raw.emissive,
            albedo_texture: raw.albedo_texture,
            normal_texture: raw.normal_texture,
            orm_texture: raw.orm_texture,
            ao_map: raw.ao_map,
            ao_strength: raw.ao_strength,
            metallic_map: raw.metallic_map,
            metallic_channel: raw.metallic_channel,
            roughness_map: raw.roughness_map,
            roughness_channel: raw.roughness_channel,
            emission_texture: raw.emission_texture,
            emission_color: raw.emission_color,
            emission_strength: raw.emission_strength,
            opacity: raw.opacity,
            alpha_mode: raw.alpha_mode,
            alpha_cutoff: raw.alpha_cutoff,
            has_packed_ao: raw.has_packed_ao,
            texture_wrap_u: raw.texture_wrap_u,
            texture_wrap_v: raw.texture_wrap_v,
            texture_filter: raw.texture_filter,
            uv_scale: raw.uv_scale,
            uv_offset: raw.uv_offset,
            cull_mode,
            double_sided,
            normal_scale: raw.normal_scale,
            specular: raw.specular,
            shading_mode: raw.shading_mode,
            vertex_color_use_as_albedo: raw.vertex_color_use_as_albedo,
            clearcoat: raw.clearcoat,
            clearcoat_roughness: raw.clearcoat_roughness,
            subsurface: raw.subsurface,
            transmission: raw.transmission,
            anisotropy: raw.anisotropy,
            foliage_wind_sway: raw.foliage_wind_sway,
            detail_scale: raw.detail_scale,
            detail_strength: raw.detail_strength,
            cull_mode_unspecified,
        }
    }
}

impl Default for MaterialProps {
    fn default() -> Self {
        Self {
            base_color: [0.78, 0.80, 0.85],
            metallic: 0.05,
            roughness: 0.45,
            emissive: 0.0,
            albedo_texture: None,
            normal_texture: None,
            orm_texture: None,
            ao_map: None,
            ao_strength: default_ao_strength(),
            metallic_map: None,
            metallic_channel: default_metallic_channel(),
            roughness_map: None,
            roughness_channel: default_roughness_channel(),
            emission_texture: None,
            emission_color: [0.0, 0.0, 0.0],
            emission_strength: 0.0,
            opacity: default_opacity(),
            alpha_mode: 0,
            alpha_cutoff: default_alpha_cutoff(),
            has_packed_ao: false,
            texture_wrap_u: TextureWrapMode::Repeat,
            texture_wrap_v: TextureWrapMode::Repeat,
            texture_filter: TextureFilterMode::Linear,
            uv_scale: default_uv_scale(),
            uv_offset: default_uv_offset(),
            cull_mode: CullMode::Back,
            double_sided: false,
            normal_scale: default_normal_scale(),
            specular: default_specular(),
            shading_mode: ShadingMode::PerPixel,
            vertex_color_use_as_albedo: false,
            clearcoat: 0.0,
            clearcoat_roughness: default_clearcoat_roughness(),
            subsurface: 0.0,
            transmission: 0.0,
            anisotropy: 0.0,
            foliage_wind_sway: 0.0,
            detail_scale: default_detail_scale(),
            detail_strength: 0.0,
            cull_mode_unspecified: false,
        }
    }
}

pub use bbe_engine::csg::CsgOperation;

fn is_csg_none(op: &CsgOperation) -> bool {
    *op == CsgOperation::None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshProps {
    pub cast_shadow: bool,
    pub receive_shadows: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub double_sided: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_index: Option<usize>,
    #[serde(default, skip_serializing_if = "is_csg_none")]
    pub csg_op: CsgOperation,
}

impl Default for MeshProps {
    fn default() -> Self {
        Self {
            cast_shadow: true,
            receive_shadows: true,
            double_sided: false,
            mesh_path: None,
            skeleton_id: None,
            skin_index: None,
            csg_op: CsgOperation::None,
        }
    }
}

fn default_one() -> f32 {
    1.0
}

fn default_render_layers() -> u32 {
    1
}

fn default_cull_mask() -> u32 {
    0x000F_FFFF
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeometryProps {
    #[serde(default)]
    pub material_override: Option<MaterialProps>,
    #[serde(default)]
    pub material_overlay: Option<MaterialProps>,
    #[serde(default)]
    pub transparency: f32,
    #[serde(default)]
    pub visibility_range_begin: f32,
    #[serde(default)]
    pub visibility_range_end: f32,
    #[serde(default = "default_one")]
    pub lod_bias: f32,
    #[serde(default)]
    pub extra_cull_margin: f32,
    #[serde(default = "default_render_layers")]
    pub render_layers: u32,
}

impl Default for GeometryProps {
    fn default() -> Self {
        Self {
            material_override: None,
            material_overlay: None,
            transparency: 0.0,
            visibility_range_begin: 0.0,
            visibility_range_end: 0.0,
            lod_bias: default_one(),
            extra_cull_margin: 0.0,
            render_layers: default_render_layers(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColliderShapeKind {
    None,
    Box,
    Sphere,
    Capsule,
    Cylinder,
    Plane,
    Model,
}

impl Default for ColliderShapeKind {
    fn default() -> Self {
        Self::None
    }
}

impl ColliderShapeKind {
    pub const ALL: [ColliderShapeKind; 7] = [
        ColliderShapeKind::None,
        ColliderShapeKind::Box,
        ColliderShapeKind::Sphere,
        ColliderShapeKind::Capsule,
        ColliderShapeKind::Cylinder,
        ColliderShapeKind::Plane,
        ColliderShapeKind::Model,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Box => "Box",
            Self::Sphere => "Sphere",
            Self::Capsule => "Capsule",
            Self::Cylinder => "Cylinder",
            Self::Plane => "Plane",
            Self::Model => "Model Collider",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColliderProps {
    pub enabled: bool,
    pub shape: ColliderShapeKind,
    pub size: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub offset: [f32; 3],
    pub is_trigger: bool,
    pub friction: f32,
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl Default for ColliderProps {
    fn default() -> Self {
        Self {
            enabled: false,
            shape: ColliderShapeKind::None,
            size: [1.0, 1.0, 1.0],
            radius: 0.5,
            height: 2.0,
            offset: [0.0, 0.0, 0.0],
            is_trigger: false,
            friction: 0.5,
            collision_layer: 1,
            collision_mask: 0xFFFF_FFFF,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyType3D {
    Static,
    Dynamic,
    Kinematic,
}

impl Default for BodyType3D {
    fn default() -> Self {
        Self::Dynamic
    }
}

impl BodyType3D {
    pub const ALL: [BodyType3D; 3] = [
        BodyType3D::Static,
        BodyType3D::Dynamic,
        BodyType3D::Kinematic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Static => "Static",
            Self::Dynamic => "Dynamic",
            Self::Kinematic => "Kinematic",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Physics3DProps {
    pub enabled: bool,
    pub is_static: bool,
    pub body_type: BodyType3D,
    pub mass: f32,
    pub restitution: f32,
    pub gravity_scale: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub ccd_enabled: bool,
    pub lock_rotation: bool,
    #[serde(default)]
    pub freeze_position: [bool; 3],
    #[serde(default)]
    pub freeze_rotation: [bool; 3],
    #[serde(default = "default_true_bool")]
    pub can_sleep: bool,
    #[serde(default)]
    pub dominance_group: i8,
    #[serde(default)]
    pub initial_linear_velocity: [f32; 3],
    #[serde(default)]
    pub initial_angular_velocity: [f32; 3],
}

fn default_true_bool() -> bool {
    true
}

impl Default for Physics3DProps {
    fn default() -> Self {
        Self {
            enabled: false,
            is_static: false,
            body_type: BodyType3D::Dynamic,
            mass: 1.0,
            restitution: 0.05,
            gravity_scale: 1.0,
            linear_damping: 0.05,
            angular_damping: 0.05,
            ccd_enabled: false,
            lock_rotation: false,
            freeze_position: [false, false, false],
            freeze_rotation: [false, false, false],
            can_sleep: true,
            dominance_group: 0,
            initial_linear_velocity: [0.0, 0.0, 0.0],
            initial_angular_velocity: [0.0, 0.0, 0.0],
        }
    }
}

fn default_shadow_bias() -> f32 {
    0.0001
}

fn default_shadow_distance() -> f32 {
    36.0
}

fn default_is_lite() -> bool {
    false
}

fn default_light_shadow_resolution() -> u16 {
    512
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightProps {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub cast_shadows: bool,
    pub spot_angle_deg: f32,
    pub enabled: bool,
    #[serde(default = "default_shadow_bias")]
    pub shadow_bias: f32,
    #[serde(default = "default_shadow_distance")]
    pub shadow_distance: f32,
    #[serde(default = "default_is_lite")]
    pub is_lite: bool,
    #[serde(default = "default_light_shadow_resolution")]
    pub shadow_resolution: u16,
}

impl Default for LightProps {
    fn default() -> Self {
        Self {
            color: [1.0, 0.96, 0.88],
            intensity: 2.5,
            range: 12.0,
            cast_shadows: true,
            spot_angle_deg: 35.0,
            enabled: true,
            shadow_bias: default_shadow_bias(),
            shadow_distance: default_shadow_distance(),
            is_lite: default_is_lite(),
            shadow_resolution: default_light_shadow_resolution(),
        }
    }
}

fn default_ortho_size() -> f32 {
    5.0
}

fn default_clear_color() -> [f32; 3] {
    [0.08, 0.10, 0.14]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraProps {
    pub fov_deg: f32,
    pub near_clip: f32,
    pub far_clip: f32,
    pub is_active: bool,
    #[serde(default = "default_cull_mask")]
    pub cull_mask: u32,
    #[serde(default)]
    pub orthographic: bool,
    #[serde(default = "default_ortho_size")]
    pub ortho_size: f32,
    #[serde(default = "default_clear_color")]
    pub clear_color: [f32; 3],
    #[serde(default)]
    pub priority: i32,
}

impl Default for CameraProps {
    fn default() -> Self {
        Self {
            fov_deg: 60.0,
            near_clip: 0.1,
            far_clip: 500.0,
            is_active: true,
            cull_mask: default_cull_mask(),
            orthographic: false,
            ortho_size: default_ortho_size(),
            clear_color: default_clear_color(),
            priority: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerZoneProps {
    pub half_extents: [f32; 3],
    pub one_shot: bool,
    pub enabled: bool,
}

impl Default for TriggerZoneProps {
    fn default() -> Self {
        Self {
            half_extents: [1.5, 1.5, 1.5],
            one_shot: false,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSourceProps {
    pub clip_name: String,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
    pub spatial: bool,
    pub max_distance: f32,
    #[serde(default)]
    pub play_on_start: bool,
    #[serde(default = "default_one")]
    pub min_distance: f32,
    #[serde(default)]
    pub rolloff_mode: u8,
    #[serde(default = "default_one")]
    pub spatial_blend: f32,
}

impl Default for AudioSourceProps {
    fn default() -> Self {
        Self {
            clip_name: "sfx_click.wav".to_string(),
            volume: 0.8,
            pitch: 1.0,
            looping: false,
            spatial: true,
            max_distance: 25.0,
            play_on_start: false,
            min_distance: default_one(),
            rolloff_mode: 0,
            spatial_blend: default_one(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node2DProps {
    pub position: [f32; 2],
    pub rotation_deg: f32,
    pub size: [f32; 2],
    pub color: [f32; 4],
    pub z_index: i32,
    pub physics_enabled: bool,
    pub is_static: bool,
    pub mass: f32,
    pub gravity_scale: f32,
    pub velocity: [f32; 2],
    pub camera_zoom: f32,
}

impl Default for Node2DProps {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            rotation_deg: 0.0,
            size: [48.0, 48.0],
            color: [0.23, 0.51, 0.96, 1.0],
            z_index: 0,
            physics_enabled: false,
            is_static: false,
            mass: 1.0,
            gravity_scale: 1.0,
            velocity: [0.0, 0.0],
            camera_zoom: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tilemap2DProps {
    pub origin: [f32; 2],
    pub tile_size: f32,
    pub collision_enabled: bool,
    pub color: [f32; 4],
    pub cells: Vec<(i32, i32)>,
}

impl Default for Tilemap2DProps {
    fn default() -> Self {
        Self {
            origin: [0.0, 0.0],
            tile_size: 32.0,
            collision_enabled: true,
            color: [0.34, 0.42, 0.54, 1.0],
            cells: vec![(-2, 2), (-1, 2), (0, 2), (1, 2), (2, 2)],
        }
    }
}

fn default_max_particles() -> u32 {
    256
}

fn default_shape_radius() -> f32 {
    0.5
}

fn default_particle_end_color() -> [f32; 4] {
    [0.96, 0.32, 0.04, 0.0]
}

fn default_end_size_scale() -> f32 {
    0.65
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ParticlePreset {
    Fire,
    Smoke,
    Sparks,
    Rain,
    Snow,
    Magic,
}

impl ParticlePreset {
    pub fn all() -> [Self; 6] {
        [
            Self::Fire,
            Self::Smoke,
            Self::Sparks,
            Self::Rain,
            Self::Snow,
            Self::Magic,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fire => "Fire",
            Self::Smoke => "Smoke",
            Self::Sparks => "Sparks",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Magic => "Magic",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParticleEmitterProps {
    pub emission_rate: f32,
    pub lifetime: f32,
    pub speed: f32,
    pub size: f32,
    pub spread_deg: f32,
    pub gravity: f32,
    pub color: [f32; 4],
    pub burst_count: u32,
    pub playing: bool,
    pub flipbook_enabled: bool,
    pub flipbook_texture: Option<String>,
    pub flipbook_columns: u32,
    pub flipbook_rows: u32,
    pub flipbook_fps: f32,
    pub flipbook_loop: bool,
    #[serde(default)]
    pub emitter_shape: u8,
    #[serde(default)]
    pub local_space: bool,
    #[serde(default)]
    pub blend_mode: u8,
    #[serde(default = "default_max_particles")]
    pub max_particles: u32,
    #[serde(default = "default_shape_radius")]
    pub shape_radius: f32,
    #[serde(default = "default_particle_end_color")]
    pub end_color: [f32; 4],
    #[serde(default = "default_end_size_scale")]
    pub end_size_scale: f32,
    #[serde(default)]
    pub drag: f32,
    #[serde(default)]
    pub turbulence: f32,
    #[serde(default = "default_one")]
    pub wind_influence: f32,
    #[serde(default)]
    pub spin_speed_deg: f32,
    #[serde(default)]
    pub collision_bounce: f32,
}

impl Default for ParticleEmitterProps {
    fn default() -> Self {
        Self {
            emission_rate: 24.0,
            lifetime: 1.2,
            speed: 3.5,
            size: 0.2,
            spread_deg: 25.0,
            gravity: -4.9,
            color: [0.96, 0.62, 0.04, 1.0],
            burst_count: 16,
            playing: true,
            flipbook_enabled: false,
            flipbook_texture: None,
            flipbook_columns: 4,
            flipbook_rows: 4,
            flipbook_fps: 12.0,
            flipbook_loop: true,
            emitter_shape: 0,
            local_space: false,
            blend_mode: 0,
            max_particles: default_max_particles(),
            shape_radius: default_shape_radius(),
            end_color: default_particle_end_color(),
            end_size_scale: default_end_size_scale(),
            drag: 0.0,
            turbulence: 0.0,
            wind_influence: 1.0,
            spin_speed_deg: 0.0,
            collision_bounce: 0.0,
        }
    }
}

impl ParticleEmitterProps {
    pub fn apply_preset(&mut self, preset: ParticlePreset) {
        self.playing = true;
        match preset {
            ParticlePreset::Fire => {
                self.emission_rate = 48.0;
                self.lifetime = 0.95;
                self.speed = 2.4;
                self.size = 0.28;
                self.spread_deg = 22.0;
                self.gravity = 1.8;
                self.color = [1.0, 0.72, 0.14, 1.0];
                self.end_color = [0.88, 0.14, 0.02, 0.0];
                self.end_size_scale = 0.25;
                self.emitter_shape = 3;
                self.shape_radius = 0.35;
                self.blend_mode = 1;
                self.drag = 0.6;
                self.turbulence = 1.4;
                self.wind_influence = 0.85;
                self.spin_speed_deg = 90.0;
                self.collision_bounce = 0.0;
            }
            ParticlePreset::Smoke => {
                self.emission_rate = 18.0;
                self.lifetime = 3.2;
                self.speed = 1.1;
                self.size = 0.35;
                self.spread_deg = 28.0;
                self.gravity = 0.45;
                self.color = [0.48, 0.50, 0.54, 0.72];
                self.end_color = [0.22, 0.24, 0.28, 0.0];
                self.end_size_scale = 2.4;
                self.emitter_shape = 1;
                self.shape_radius = 0.4;
                self.blend_mode = 0;
                self.drag = 0.8;
                self.turbulence = 0.9;
                self.wind_influence = 1.25;
                self.spin_speed_deg = 35.0;
                self.collision_bounce = 0.0;
            }
            ParticlePreset::Sparks => {
                self.emission_rate = 60.0;
                self.lifetime = 0.85;
                self.speed = 6.5;
                self.size = 0.08;
                self.spread_deg = 65.0;
                self.gravity = -9.8;
                self.color = [1.0, 0.88, 0.35, 1.0];
                self.end_color = [1.0, 0.25, 0.04, 0.0];
                self.end_size_scale = 0.2;
                self.emitter_shape = 0;
                self.shape_radius = 0.15;
                self.blend_mode = 1;
                self.drag = 0.25;
                self.turbulence = 0.4;
                self.wind_influence = 0.35;
                self.spin_speed_deg = 180.0;
                self.collision_bounce = 0.62;
            }
            ParticlePreset::Rain => {
                self.emission_rate = 110.0;
                self.lifetime = 1.4;
                self.speed = 12.0;
                self.size = 0.07;
                self.spread_deg = 6.0;
                self.gravity = -14.0;
                self.color = [0.72, 0.86, 1.0, 0.78];
                self.end_color = [0.72, 0.86, 1.0, 0.25];
                self.end_size_scale = 0.8;
                self.emitter_shape = 2;
                self.shape_radius = 4.5;
                self.blend_mode = 0;
                self.drag = 0.05;
                self.turbulence = 0.15;
                self.wind_influence = 1.1;
                self.spin_speed_deg = 0.0;
                self.collision_bounce = 0.28;
            }
            ParticlePreset::Snow => {
                self.emission_rate = 55.0;
                self.lifetime = 4.5;
                self.speed = 0.6;
                self.size = 0.11;
                self.spread_deg = 35.0;
                self.gravity = -1.2;
                self.color = [0.95, 0.98, 1.0, 0.92];
                self.end_color = [0.90, 0.95, 1.0, 0.0];
                self.end_size_scale = 0.7;
                self.emitter_shape = 2;
                self.shape_radius = 5.0;
                self.blend_mode = 0;
                self.drag = 1.2;
                self.turbulence = 1.1;
                self.wind_influence = 1.6;
                self.spin_speed_deg = 45.0;
                self.collision_bounce = 0.05;
            }
            ParticlePreset::Magic => {
                self.emission_rate = 40.0;
                self.lifetime = 1.8;
                self.speed = 1.8;
                self.size = 0.16;
                self.spread_deg = 120.0;
                self.gravity = 0.6;
                self.color = [0.45, 0.82, 1.0, 1.0];
                self.end_color = [0.78, 0.28, 1.0, 0.0];
                self.end_size_scale = 0.15;
                self.emitter_shape = 4;
                self.shape_radius = 0.9;
                self.blend_mode = 1;
                self.drag = 0.9;
                self.turbulence = 2.2;
                self.wind_influence = 0.5;
                self.spin_speed_deg = 140.0;
                self.collision_bounce = 0.0;
            }
        }
    }
}

fn default_decal_color() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_decal_size() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_decal_fade_angle() -> f32 {
    45.0
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecalPattern {
    #[default]
    SoftSpot,
    Target,
    Hazard,
    Scorch,
    Puddle,
    Solid,
}

impl DecalPattern {
    pub fn all() -> [Self; 6] {
        [
            Self::SoftSpot,
            Self::Target,
            Self::Hazard,
            Self::Scorch,
            Self::Puddle,
            Self::Solid,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SoftSpot => "Spot",
            Self::Target => "Target",
            Self::Hazard => "Hazard",
            Self::Scorch => "Scorch",
            Self::Puddle => "Puddle",
            Self::Solid => "Solid",
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::SoftSpot => 0,
            Self::Target => 1,
            Self::Hazard => 2,
            Self::Scorch => 3,
            Self::Puddle => 4,
            Self::Solid => 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecalProps {
    #[serde(default)]
    pub albedo_map: Option<String>,
    #[serde(default)]
    pub normal_map: Option<String>,
    #[serde(default = "default_decal_color")]
    pub color: [f32; 3],
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default = "default_decal_size")]
    pub size: [f32; 3],
    #[serde(default = "default_decal_fade_angle")]
    pub fade_angle_deg: f32,
    #[serde(default = "default_cull_mask")]
    pub cull_mask: u32,
    #[serde(default)]
    pub pattern: DecalPattern,
}

impl Default for DecalProps {
    fn default() -> Self {
        Self {
            albedo_map: None,
            normal_map: None,
            color: default_decal_color(),
            opacity: default_opacity(),
            size: default_decal_size(),
            fade_angle_deg: default_decal_fade_angle(),
            cull_mask: default_cull_mask(),
            pattern: DecalPattern::SoftSpot,
        }
    }
}

fn default_probe_box_size() -> [f32; 3] {
    [8.0, 8.0, 8.0]
}

fn default_probe_resolution() -> u16 {
    256
}

fn default_probe_blend_distance() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkeletonProps {
    pub bone_count: u32,
    pub show_bones: bool,
    pub root_bone_name: String,
    pub skin_name: String,
}

impl Default for SkeletonProps {
    fn default() -> Self {
        Self {
            bone_count: 0,
            show_bones: true,
            root_bone_name: String::new(),
            skin_name: String::new(),
        }
    }
}

fn default_identity_mat4() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoneProps {
    pub bone_index: u32,
    pub parent_bone_index: i32,
    pub length: f32,
    pub bind_position: [f32; 3],
    pub bind_rotation_deg: [f32; 3],
    pub bind_scale: [f32; 3],
    #[serde(default = "default_identity_mat4")]
    pub inverse_bind_matrix: [f32; 16],
    #[serde(default)]
    pub rest_local_matrix: Option<[f32; 16]>,
}

impl Default for BoneProps {
    fn default() -> Self {
        Self {
            bone_index: 0,
            parent_bone_index: -1,
            length: 0.25,
            bind_position: [0.0, 0.0, 0.0],
            bind_rotation_deg: [0.0, 0.0, 0.0],
            bind_scale: [1.0, 1.0, 1.0],
            inverse_bind_matrix: default_identity_mat4(),
            rest_local_matrix: None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimEasing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Step,
    Bounce,
    Elastic,
    CubicSpline,
}

impl Default for AnimEasing {
    fn default() -> Self {
        Self::Linear
    }
}

impl AnimEasing {
    pub const ALL: [AnimEasing; 8] = [
        AnimEasing::Linear,
        AnimEasing::EaseIn,
        AnimEasing::EaseOut,
        AnimEasing::EaseInOut,
        AnimEasing::Step,
        AnimEasing::Bounce,
        AnimEasing::Elastic,
        AnimEasing::CubicSpline,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::EaseIn => "Ease In",
            Self::EaseOut => "Ease Out",
            Self::EaseInOut => "Ease In/Out",
            Self::Step => "Constant",
            Self::Bounce => "Bounce",
            Self::Elastic => "Elastic",
            Self::CubicSpline => "Cubic Spline",
        }
    }

    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => {
                let inv = 1.0 - t;
                1.0 - inv * inv * inv
            }
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::Step => 0.0,
            Self::Bounce => {
                let n1 = 7.5625f32;
                let d1 = 2.75f32;
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let x = t - 1.5 / d1;
                    n1 * x * x + 0.75
                } else if t < 2.5 / d1 {
                    let x = t - 2.25 / d1;
                    n1 * x * x + 0.9375
                } else {
                    let x = t - 2.625 / d1;
                    n1 * x * x + 0.984375
                }
            }
            Self::Elastic => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c4 = (2.0 * std::f32::consts::PI) / 3.0;
                    2.0f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
                }
            }
            Self::CubicSpline => t,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimKeyframeData {
    pub frame: u32,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub easing: AnimEasing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_quat: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_tangent_pos: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_tangent_pos: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_tangent_rot: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_tangent_rot: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_tangent_scale: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_tangent_scale: Option<[f32; 3]>,
}

impl Default for AnimKeyframeData {
    fn default() -> Self {
        Self {
            frame: 0,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            easing: AnimEasing::Linear,
            time_secs: None,
            rotation_quat: None,
            in_tangent_pos: None,
            out_tangent_pos: None,
            in_tangent_rot: None,
            out_tangent_rot: None,
            in_tangent_scale: None,
            out_tangent_scale: None,
        }
    }
}

impl AnimKeyframeData {
    pub fn effective_time_secs(&self, fps: u32) -> f32 {
        self.time_secs
            .unwrap_or_else(|| self.frame as f32 / fps.max(1) as f32)
    }

    pub fn effective_quat(&self) -> [f32; 4] {
        if let Some(q) = self.rotation_quat {
            normalize_quat_arr(q)
        } else {
            euler_yxz_deg_to_quat(self.rotation_deg)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimTrackData {
    pub target_node_id: Option<u32>,
    pub target_name: String,
    pub keyframes: Vec<AnimKeyframeData>,
    pub expanded: bool,
}

impl Default for AnimTrackData {
    fn default() -> Self {
        Self {
            target_node_id: None,
            target_name: String::new(),
            keyframes: Vec::new(),
            expanded: true,
        }
    }
}

impl AnimTrackData {
    pub fn upsert_keyframe(&mut self, kf: AnimKeyframeData) {
        if let Some(existing) = self.keyframes.iter_mut().find(|k| k.frame == kf.frame) {
            *existing = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by_key(|k| k.frame);
        }
    }

    pub fn remove_keyframe(&mut self, frame: u32) -> bool {
        let before = self.keyframes.len();
        self.keyframes.retain(|k| k.frame != frame);
        self.keyframes.len() != before
    }

    pub fn sample_at_time(
        &self,
        time_secs: f32,
        fps: u32,
    ) -> Option<([f32; 3], [f32; 4], [f32; 3])> {
        if self.keyframes.is_empty() {
            return None;
        }
        let first = &self.keyframes[0];
        if time_secs <= first.effective_time_secs(fps) {
            return Some((first.position, first.effective_quat(), first.scale));
        }
        let last = self.keyframes.last()?;
        if time_secs >= last.effective_time_secs(fps) {
            return Some((last.position, last.effective_quat(), last.scale));
        }
        for w in self.keyframes.windows(2) {
            let a = &w[0];
            let b = &w[1];
            let ta = a.effective_time_secs(fps);
            let tb = b.effective_time_secs(fps);
            if time_secs >= ta && time_secs < tb {
                let dt = tb - ta;
                if a.easing == AnimEasing::Step || dt <= 1e-6 {
                    return Some((a.position, a.effective_quat(), a.scale));
                }
                let raw_t = ((time_secs - ta) / dt).clamp(0.0, 1.0);
                let qa = a.effective_quat();
                let qb = b.effective_quat();
                if a.easing == AnimEasing::CubicSpline {
                    let pos = if let (Some(out_t), Some(in_t)) = (a.out_tangent_pos, b.in_tangent_pos) {
                        cubic_hermite_vec3(a.position, out_t, b.position, in_t, dt, raw_t)
                    } else {
                        lerp_vec3(a.position, b.position, raw_t)
                    };
                    let rot = if let (Some(out_t), Some(in_t)) = (a.out_tangent_rot, b.in_tangent_rot) {
                        cubic_hermite_quat(qa, out_t, qb, in_t, dt, raw_t)
                    } else {
                        slerp_quat_arr(qa, qb, raw_t)
                    };
                    let scl = if let (Some(out_t), Some(in_t)) = (a.out_tangent_scale, b.in_tangent_scale) {
                        cubic_hermite_vec3(a.scale, out_t, b.scale, in_t, dt, raw_t)
                    } else {
                        lerp_vec3(a.scale, b.scale, raw_t)
                    };
                    return Some((pos, rot, scl));
                }
                let t = a.easing.eval(raw_t);
                return Some((
                    lerp_vec3(a.position, b.position, t),
                    slerp_quat_arr(qa, qb, t),
                    lerp_vec3(a.scale, b.scale, t),
                ));
            }
        }
        Some((last.position, last.effective_quat(), last.scale))
    }

    pub fn sample_at_frame_with_fps(
        &self,
        frame: f32,
        fps: u32,
    ) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        let fps = fps.max(1);
        let (pos, rot_q, scl) = self.sample_at_time(frame / fps as f32, fps)?;
        Some((pos, quat_to_euler_yxz_deg(rot_q), scl))
    }

    pub fn sample_at_frame(&self, frame: f32) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        self.sample_at_frame_with_fps(frame, 30)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationClipEntry {
    pub id: String,
    pub name: String,
    pub duration_secs: f32,
    pub fps: u32,
    pub frame_count: u32,
    pub channel_count: u32,
    pub looping: bool,
    pub file_path: Option<String>,
    pub is_temp: bool,
    pub tracks: Vec<AnimTrackData>,
}

impl Default for AnimationClipEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Idle".to_string(),
            duration_secs: 2.0,
            fps: 30,
            frame_count: 60,
            channel_count: 0,
            looping: true,
            file_path: None,
            is_temp: true,
            tracks: Vec::new(),
        }
    }
}

impl AnimationClipEntry {
    pub fn new_empty(id: String, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            duration_secs: 2.0,
            fps: 30,
            frame_count: 60,
            channel_count: 0,
            looping: true,
            file_path: None,
            is_temp: true,
            tracks: Vec::new(),
        }
    }

    pub fn sanitize_non_finite_floats(&mut self) {
        sanitize_f32(&mut self.duration_secs, 0.0);
        for track in &mut self.tracks {
            for kf in &mut track.keyframes {
                sanitize_f32_slice(&mut kf.position, 0.0);
                sanitize_f32_slice(&mut kf.rotation_deg, 0.0);
                sanitize_f32_slice(&mut kf.scale, 1.0);
            }
        }
    }

    pub fn save_anim_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
        let mut sanitized = self.clone();
        sanitized.sanitize_non_finite_floats();
        let json = serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?;
        bbe_engine::write_atomic_bytes(path, json.as_bytes())
            .map_err(|e| format!("write .anim failed: {e}"))
    }

    pub fn load_anim_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("read .anim failed: {e}"))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse .anim failed: {e}"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationPlayerProps {
    pub target_skeleton_id: Option<u32>,
    pub active_clip: String,
    pub autoplay: bool,
    pub looping: bool,
    pub speed_scale: f32,
    pub blend_time: f32,
    pub clips: Vec<AnimationClipEntry>,
}

impl Default for AnimationPlayerProps {
    fn default() -> Self {
        Self {
            target_skeleton_id: None,
            active_clip: String::new(),
            autoplay: true,
            looping: true,
            speed_scale: 1.0,
            blend_time: 0.15,
            clips: Vec::new(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CharacterColliderShape {
    #[default]
    Capsule,
    Sphere,
    Cylinder,
}

impl CharacterColliderShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Capsule => "Capsule",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterBody3DProps {
    pub collider_shape: CharacterColliderShape,
    pub capsule_radius: f32,
    pub capsule_height: f32,
    pub collider_offset: [f32; 3],
    pub move_speed: f32,
    pub sprint_multiplier: f32,
    pub jump_velocity: f32,
    pub gravity_scale: f32,
    pub max_slope_deg: f32,
    pub step_height: f32,
    pub ground_snap: bool,
    #[serde(default = "default_character_push_force")]
    pub push_force: f32,
}

fn default_character_push_force() -> f32 {
    8.0
}

impl Default for CharacterBody3DProps {
    fn default() -> Self {
        Self {
            collider_shape: CharacterColliderShape::Capsule,
            capsule_radius: 0.35,
            capsule_height: 1.8,
            collider_offset: [0.0, 0.0, 0.0],
            move_speed: 6.0,
            sprint_multiplier: 1.6,
            jump_velocity: 7.5,
            gravity_scale: 1.0,
            max_slope_deg: 45.0,
            step_height: 0.35,
            ground_snap: true,
            push_force: 8.0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Joint3DKind {
    Fixed,
    Hinge,
    Ball,
    Slider,
    Spring,
}

impl Joint3DKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fixed => "Fixed",
            Self::Hinge => "Hinge",
            Self::Ball => "Ball",
            Self::Slider => "Slider",
            Self::Spring => "Spring",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Joint3DProps {
    pub joint_kind: Joint3DKind,
    pub connected_node_id: Option<u32>,
    pub axis: [f32; 3],
    pub use_limits: bool,
    pub lower_limit: f32,
    pub upper_limit: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub breakable: bool,
    pub break_force: f32,
}

impl Default for Joint3DProps {
    fn default() -> Self {
        Self {
            joint_kind: Joint3DKind::Hinge,
            connected_node_id: None,
            axis: [0.0, 1.0, 0.0],
            use_limits: false,
            lower_limit: -90.0,
            upper_limit: 90.0,
            stiffness: 120.0,
            damping: 12.0,
            breakable: false,
            break_force: 500.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpawnPointProps {
    pub team_id: u32,
    pub spawn_radius: f32,
    pub facing_yaw_deg: f32,
    pub enabled: bool,
    pub priority: i32,
}

impl Default for SpawnPointProps {
    fn default() -> Self {
        Self {
            team_id: 0,
            spawn_radius: 1.0,
            facing_yaw_deg: 0.0,
            enabled: true,
            priority: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NavigationRegion3DProps {
    pub bounds_size: [f32; 3],
    pub agent_radius: f32,
    pub agent_height: f32,
    pub max_slope_deg: f32,
    pub max_climb: f32,
    pub cell_size: f32,
    pub auto_bake: bool,
    pub show_overlay: bool,
    pub bake_revision: u32,
}

impl Default for NavigationRegion3DProps {
    fn default() -> Self {
        Self {
            bounds_size: [32.0, 8.0, 32.0],
            agent_radius: 0.4,
            agent_height: 1.8,
            max_slope_deg: 45.0,
            max_climb: 0.4,
            cell_size: 0.5,
            auto_bake: true,
            show_overlay: true,
            bake_revision: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioListener3DProps {
    pub active: bool,
    pub master_gain: f32,
    pub doppler_scale: f32,
}

impl Default for AudioListener3DProps {
    fn default() -> Self {
        Self {
            active: true,
            master_gain: 1.0,
            doppler_scale: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Billboard3DProps {
    pub text: String,
    pub font_size: f32,
    pub color: [f32; 4],
    pub face_camera: bool,
    pub fixed_screen_size: bool,
    pub max_distance: f32,
}

impl Default for Billboard3DProps {
    fn default() -> Self {
        Self {
            text: "Label".to_string(),
            font_size: 24.0,
            color: [1.0, 1.0, 1.0, 1.0],
            face_camera: true,
            fixed_screen_size: false,
            max_distance: 40.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaterVolume3DProps {
    pub size: [f32; 3],
    pub shallow_color: [f32; 3],
    pub deep_color: [f32; 3],
    pub clarity: f32,
    pub wave_height: f32,
    pub wave_speed: f32,
    pub buoyancy_density: f32,
    pub drag: f32,
}

impl Default for WaterVolume3DProps {
    fn default() -> Self {
        Self {
            size: [16.0, 4.0, 16.0],
            shallow_color: [0.14, 0.62, 0.72],
            deep_color: [0.03, 0.16, 0.28],
            clarity: 0.65,
            wave_height: 0.12,
            wave_speed: 1.0,
            buoyancy_density: 1.0,
            drag: 0.45,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineProfile {
    Road,
    Ribbon,
    Tube,
    Wall,
    Rail,
}

impl SplineProfile {
    pub fn all() -> [Self; 5] {
        [
            Self::Road,
            Self::Ribbon,
            Self::Tube,
            Self::Wall,
            Self::Rail,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Road => "Road",
            Self::Ribbon => "Ribbon",
            Self::Tube => "Tube",
            Self::Wall => "Wall",
            Self::Rail => "Rail",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spline3DProps {
    pub closed: bool,
    pub tension: f32,
    pub subdivisions: u32,
    pub points: Vec<[f32; 3]>,
    pub profile: SplineProfile,
    pub width: f32,
    pub thickness: f32,
    pub color: [f32; 3],
    pub cast_shadows: bool,
    pub generate_collider: bool,
}

impl Default for Spline3DProps {
    fn default() -> Self {
        Self {
            closed: false,
            tension: 0.5,
            subdivisions: 16,
            points: vec![
                [-6.0, 0.0, -2.0],
                [-2.0, 0.0, 2.5],
                [2.0, 0.0, -2.5],
                [6.0, 0.0, 2.0],
            ],
            profile: SplineProfile::Road,
            width: 2.0,
            thickness: 0.25,
            color: [0.30, 0.33, 0.38],
            cast_shadows: true,
            generate_collider: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FogVolume3DProps {
    pub extents: [f32; 3],
    pub density: f32,
    pub albedo: [f32; 3],
    pub emission: [f32; 3],
    pub edge_fade: f32,
}

impl Default for FogVolume3DProps {
    fn default() -> Self {
        Self {
            extents: [8.0, 4.0, 8.0],
            density: 0.35,
            albedo: [0.82, 0.88, 0.96],
            emission: [0.0, 0.0, 0.0],
            edge_fade: 0.25,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumetricCloud3DProps {
    pub preset: u32,
    pub shape: u32,
    pub extents: [f32; 3],
    pub density: f32,
    pub coverage: f32,
    pub scale: f32,
    pub edge_softness: f32,
    pub swirl_speed: f32,
    pub object_interaction: f32,
    pub color: [f32; 3],
    pub form_duration: f32,
}

impl Default for VolumetricCloud3DProps {
    fn default() -> Self {
        Self {
            preset: 0,
            shape: 0,
            extents: [3.6, 2.6, 3.6],
            density: 2.2,
            coverage: 0.72,
            scale: 0.42,
            edge_softness: 0.35,
            swirl_speed: 1.4,
            object_interaction: 1.45,
            color: [0.88, 0.90, 0.93],
            form_duration: 1.6,
        }
    }
}

impl VolumetricCloud3DProps {
    pub fn apply_preset(&mut self, preset: u32) {
        match preset {
            0 => {
                self.preset = 0;
                self.shape = 0;
                self.extents = [3.6, 2.6, 3.6];
                self.density = 2.2;
                self.coverage = 0.72;
                self.scale = 0.42;
                self.edge_softness = 0.35;
                self.swirl_speed = 1.4;
                self.object_interaction = 1.45;
                self.color = [0.88, 0.90, 0.93];
            }
            1 => {
                self.preset = 1;
                self.shape = 0;
                self.extents = [7.0, 3.2, 7.0];
                self.density = 1.45;
                self.coverage = 0.60;
                self.scale = 0.24;
                self.edge_softness = 0.45;
                self.swirl_speed = 0.7;
                self.object_interaction = 1.15;
                self.color = [0.97, 0.98, 1.0];
            }
            2 => {
                self.preset = 2;
                self.shape = 1;
                self.extents = [5.0, 3.0, 5.0];
                self.density = 2.0;
                self.coverage = 0.78;
                self.scale = 0.36;
                self.edge_softness = 0.28;
                self.swirl_speed = 1.1;
                self.object_interaction = 1.5;
                self.color = [0.84, 0.86, 0.90];
            }
            3 => {
                self.preset = 3;
                self.shape = 0;
                self.extents = [4.0, 2.4, 4.0];
                self.density = 2.4;
                self.coverage = 0.74;
                self.scale = 0.48;
                self.edge_softness = 0.34;
                self.swirl_speed = 1.8;
                self.object_interaction = 1.35;
                self.color = [0.44, 0.82, 0.36];
            }
            4 => {
                self.preset = 4;
                self.shape = 0;
                self.extents = [2.2, 3.4, 2.2];
                self.density = 1.35;
                self.coverage = 0.62;
                self.scale = 0.58;
                self.edge_softness = 0.48;
                self.swirl_speed = 2.6;
                self.object_interaction = 1.25;
                self.color = [0.95, 0.97, 1.0];
            }
            _ => {
                self.preset = 5;
            }
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OccluderShapeKind {
    Box,
    Quad,
    Sphere,
    Mesh,
}

impl OccluderShapeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Quad => "Quad",
            Self::Sphere => "Sphere",
            Self::Mesh => "Mesh",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Occluder3DProps {
    pub shape: OccluderShapeKind,
    pub extents: [f32; 3],
    pub double_sided: bool,
}

impl Default for Occluder3DProps {
    fn default() -> Self {
        Self {
            shape: OccluderShapeKind::Box,
            extents: [4.0, 3.0, 0.5],
            double_sided: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindZone3DProps {
    pub direction: [f32; 3],
    pub strength: f32,
    pub turbulence: f32,
    pub gust_frequency: f32,
    pub radius: f32,
    pub directional: bool,
    pub box_range: bool,
    pub carve_strength: f32,
    pub affects_smoke: bool,
    pub affects_particles: bool,
    pub affects_physics: bool,
}

impl Default for WindZone3DProps {
    fn default() -> Self {
        Self {
            direction: [1.0, 0.0, 0.0],
            strength: 8.0,
            turbulence: 0.35,
            gust_frequency: 0.5,
            radius: 12.0,
            directional: true,
            box_range: true,
            carve_strength: 1.0,
            affects_smoke: true,
            affects_particles: true,
            affects_physics: true,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AreaLightShape {
    Rectangle,
    Disk,
    Tube,
}

impl AreaLightShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::Disk => "Disk",
            Self::Tube => "Tube",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_probe_sky_tint() -> [f32; 3] {
    [0.72, 0.84, 1.0]
}

fn default_probe_ground_tint() -> [f32; 3] {
    [0.24, 0.23, 0.22]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AreaLightProps {
    pub shape: AreaLightShape,
    pub width: f32,
    pub height: f32,
    pub two_sided: bool,
    pub specular_scale: f32,
    #[serde(default = "default_true")]
    pub show_fixture: bool,
}

impl Default for AreaLightProps {
    fn default() -> Self {
        Self {
            shape: AreaLightShape::Rectangle,
            width: 2.0,
            height: 1.0,
            two_sided: false,
            specular_scale: 1.0,
            show_fixture: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReflectionProbeProps {
    #[serde(default = "default_probe_box_size")]
    pub box_size: [f32; 3],
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default = "default_true")]
    pub box_projection: bool,
    #[serde(default)]
    pub interior: bool,
    #[serde(default)]
    pub update_mode: u8,
    #[serde(default = "default_probe_resolution")]
    pub resolution: u16,
    #[serde(default = "default_probe_blend_distance")]
    pub blend_distance: f32,
    #[serde(default = "default_true")]
    pub show_preview: bool,
    #[serde(default = "default_probe_sky_tint")]
    pub sky_tint: [f32; 3],
    #[serde(default = "default_probe_ground_tint")]
    pub ground_tint: [f32; 3],
}

impl Default for ReflectionProbeProps {
    fn default() -> Self {
        Self {
            box_size: default_probe_box_size(),
            intensity: default_one(),
            box_projection: true,
            interior: false,
            update_mode: 0,
            resolution: default_probe_resolution(),
            blend_distance: default_probe_blend_distance(),
            show_preview: true,
            sky_tint: default_probe_sky_tint(),
            ground_tint: default_probe_ground_tint(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl UiAnchor {
    pub const ALL: [UiAnchor; 9] = [
        UiAnchor::TopLeft,
        UiAnchor::TopCenter,
        UiAnchor::TopRight,
        UiAnchor::CenterLeft,
        UiAnchor::Center,
        UiAnchor::CenterRight,
        UiAnchor::BottomLeft,
        UiAnchor::BottomCenter,
        UiAnchor::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Top-Left",
            Self::TopCenter => "Top-Center",
            Self::TopRight => "Top-Right",
            Self::CenterLeft => "Center-Left",
            Self::Center => "Center",
            Self::CenterRight => "Center-Right",
            Self::BottomLeft => "Bottom-Left",
            Self::BottomCenter => "Bottom-Center",
            Self::BottomRight => "Bottom-Right",
        }
    }

    pub fn normalized_origin(self) -> [f32; 2] {
        match self {
            Self::TopLeft => [0.0, 0.0],
            Self::TopCenter => [0.5, 0.0],
            Self::TopRight => [1.0, 0.0],
            Self::CenterLeft => [0.0, 0.5],
            Self::Center => [0.5, 0.5],
            Self::CenterRight => [1.0, 0.5],
            Self::BottomLeft => [0.0, 1.0],
            Self::BottomCenter => [0.5, 1.0],
            Self::BottomRight => [1.0, 1.0],
        }
    }
}

fn default_ui_pivot() -> f32 {
    0.5
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAnimKind {
    #[default]
    None,
    FadeIn,
    FadeOut,
    Pulse,
    SlideInLeft,
    SlideInRight,
    SlideInTop,
    SlideInBottom,
    Bounce,
    Shake,
    ScalePop,
}

impl UiAnimKind {
    pub fn from_script_name(name: &str) -> Self {
        let normalized: String = name
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match normalized.as_str() {
            "fadein" | "fade" => Self::FadeIn,
            "fadeout" => Self::FadeOut,
            "pulse" | "breathe" => Self::Pulse,
            "slideinleft" | "slideleft" => Self::SlideInLeft,
            "slideinright" | "slideright" => Self::SlideInRight,
            "slideintop" | "slidetop" | "slideinup" => Self::SlideInTop,
            "slideinbottom" | "slidebottom" | "slideindown" => Self::SlideInBottom,
            "bounce" | "float" => Self::Bounce,
            "shake" | "wiggle" => Self::Shake,
            "scalepop" | "pop" | "zoom" => Self::ScalePop,
            _ => Self::None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::FadeIn => "Fade In",
            Self::FadeOut => "Fade Out",
            Self::Pulse => "Pulse",
            Self::SlideInLeft => "Slide In Left",
            Self::SlideInRight => "Slide In Right",
            Self::SlideInTop => "Slide In Top",
            Self::SlideInBottom => "Slide In Bottom",
            Self::Bounce => "Bounce",
            Self::Shake => "Shake",
            Self::ScalePop => "Scale Pop",
        }
    }

    pub fn all() -> &'static [UiAnimKind] {
        &[
            Self::None,
            Self::FadeIn,
            Self::FadeOut,
            Self::Pulse,
            Self::SlideInLeft,
            Self::SlideInRight,
            Self::SlideInTop,
            Self::SlideInBottom,
            Self::Bounce,
            Self::Shake,
            Self::ScalePop,
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiAnimationProps {
    pub kind: UiAnimKind,
    pub duration: f32,
    pub delay: f32,
    pub intensity: f32,
    pub looping: bool,
    pub auto_play: bool,
    /// 0=Linear, 1=EaseIn, 2=EaseOut, 3=EaseInOut, 4=Bounce
    pub ease: u8,
}

impl Default for UiAnimationProps {
    fn default() -> Self {
        Self {
            kind: UiAnimKind::None,
            duration: 0.6,
            delay: 0.0,
            intensity: 1.0,
            looping: false,
            auto_play: true,
            ease: 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiElementProps {
    pub anchor_x: f32,
    pub anchor_y: f32,
    #[serde(default = "default_ui_pivot")]
    pub pivot_x: f32,
    #[serde(default = "default_ui_pivot")]
    pub pivot_y: f32,
    pub pos_x: f32,
    pub pos_y: f32,
    pub width: f32,
    pub height: f32,
    pub rotation_deg: f32,
    pub z_index: i32,
    pub opacity: f32,
    pub bg_color: [f32; 4],
    pub corner_radius: f32,
    pub stroke_width: f32,
    pub stroke_color: [f32; 4],
    pub padding: [f32; 4],
    pub clip_children: bool,
    pub interactive: bool,
    pub pass_through: bool,
    pub text: String,
    pub text_color: [f32; 4],
    pub font_size: f32,
    pub text_align: u8,
    pub image_path: Option<String>,
    pub image_tint: [f32; 4],
    pub joystick_outer_radius: f32,
    pub joystick_knob_radius: f32,
    pub joystick_deadzone: f32,
    pub joystick_knob_color: [f32; 4],
    /// 0 = Stretch, 1 = Contain (Keep Aspect), 2 = Cover
    pub image_fit: u8,
    pub hover_tint: [f32; 4],
    pub pressed_tint: [f32; 4],
    pub progress: f32,
    pub min_value: f32,
    pub max_value: f32,
    pub checked: bool,
    pub fill_color: [f32; 4],
    pub show_value_text: bool,
    pub animation: UiAnimationProps,
}

impl Default for UiElementProps {
    fn default() -> Self {
        Self {
            anchor_x: 0.5,
            anchor_y: 0.5,
            pivot_x: 0.5,
            pivot_y: 0.5,
            pos_x: 0.0,
            pos_y: 0.0,
            width: 180.0,
            height: 60.0,
            rotation_deg: 0.0,
            z_index: 0,
            opacity: 1.0,
            bg_color: [1.0, 1.0, 1.0, 1.0],
            corner_radius: 8.0,
            stroke_width: 1.5,
            stroke_color: [0.0, 0.0, 0.0, 0.25],
            padding: [8.0, 8.0, 8.0, 8.0],
            clip_children: false,
            interactive: true,
            pass_through: false,
            text: String::new(),
            text_color: [0.0, 0.0, 0.0, 1.0],
            font_size: 18.0,
            text_align: 1,
            image_path: None,
            image_tint: [1.0, 1.0, 1.0, 1.0],
            joystick_outer_radius: 72.0,
            joystick_knob_radius: 28.0,
            joystick_deadzone: 0.08,
            joystick_knob_color: [1.0, 1.0, 1.0, 0.95],
            image_fit: 1,
            hover_tint: [1.0, 1.0, 1.0, 1.0],
            pressed_tint: [0.78, 0.82, 0.88, 1.0],
            progress: 0.75,
            min_value: 0.0,
            max_value: 1.0,
            checked: true,
            fill_color: [0.22, 0.74, 0.44, 1.0],
            show_value_text: true,
            animation: UiAnimationProps::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneNode {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<u32>,
    pub name: String,
    pub kind: NodeKind,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab_source: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub script_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_path: Option<String>,
    pub transform: Transform3DProps,
    #[serde(default)]
    pub mesh: MeshProps,
    #[serde(default)]
    pub geometry: GeometryProps,
    pub material: MaterialProps,
    #[serde(default)]
    pub collider: ColliderProps,
    pub physics: Physics3DProps,
    pub light: LightProps,
    pub camera: CameraProps,
    pub trigger: TriggerZoneProps,
    pub audio: AudioSourceProps,
    pub node_2d: Node2DProps,
    pub tilemap_2d: Tilemap2DProps,
    pub particles: ParticleEmitterProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub decal: DecalProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub reflection_probe: ReflectionProbeProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub skeleton: SkeletonProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub bone: BoneProps,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_animation_player: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub animation_player: AnimationPlayerProps,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_character_body: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub character_body: CharacterBody3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub joint: Joint3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spawn_point: SpawnPointProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub navigation_region: NavigationRegion3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub audio_listener: AudioListener3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub billboard: Billboard3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub water_volume: WaterVolume3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spline: Spline3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fog_volume: FogVolume3DProps,
    #[serde(default)]
    pub volumetric_cloud: VolumetricCloud3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub occluder: Occluder3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub wind_zone: WindZone3DProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub area_light: AreaLightProps,
    #[serde(default, skip_serializing_if = "is_default")]
    pub ui: UiElementProps,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub custom_properties: std::collections::BTreeMap<String, String>,
}

fn sanitize_f32(v: &mut f32, default: f32) {
    if !v.is_finite() {
        *v = default;
    }
}

fn sanitize_f32_slice(slice: &mut [f32], default: f32) {
    for v in slice {
        if !v.is_finite() {
            *v = default;
        }
    }
}

fn sanitize_mat4(mat: &mut [f32; 16]) {
    let identity = default_identity_mat4();
    for (v, fallback) in mat.iter_mut().zip(identity.iter()) {
        if !v.is_finite() {
            *v = *fallback;
        }
    }
}

fn sanitize_material_props(m: &mut MaterialProps) {
    sanitize_f32_slice(&mut m.base_color, 1.0);
    sanitize_f32(&mut m.metallic, 0.0);
    sanitize_f32(&mut m.roughness, 0.5);
    sanitize_f32(&mut m.emissive, 0.0);
    sanitize_f32(&mut m.ao_strength, 1.0);
    sanitize_f32_slice(&mut m.emission_color, 0.0);
    sanitize_f32(&mut m.emission_strength, 0.0);
    sanitize_f32(&mut m.opacity, 1.0);
    sanitize_f32(&mut m.alpha_cutoff, 0.5);
    sanitize_f32_slice(&mut m.uv_scale, 1.0);
    sanitize_f32_slice(&mut m.uv_offset, 0.0);
    sanitize_f32(&mut m.normal_scale, 1.0);
    sanitize_f32(&mut m.specular, 0.5);
    sanitize_f32(&mut m.clearcoat, 0.0);
    sanitize_f32(&mut m.clearcoat_roughness, 0.1);
    sanitize_f32(&mut m.subsurface, 0.0);
    sanitize_f32(&mut m.transmission, 0.0);
    sanitize_f32(&mut m.anisotropy, 0.0);
    sanitize_f32(&mut m.foliage_wind_sway, 0.0);
    sanitize_f32(&mut m.detail_scale, 8.0);
    sanitize_f32(&mut m.detail_strength, 0.0);
}

impl SceneNode {
    pub fn sanitize_non_finite_floats(&mut self) {
        sanitize_f32_slice(&mut self.transform.position, 0.0);
        sanitize_f32_slice(&mut self.transform.rotation_deg, 0.0);
        sanitize_f32_slice(&mut self.transform.scale, 1.0);
        if let Some(ref mut mat) = self.geometry.material_override {
            sanitize_material_props(mat);
        }
        sanitize_f32(&mut self.geometry.transparency, 0.0);
        sanitize_f32(&mut self.geometry.visibility_range_begin, 0.0);
        sanitize_f32(&mut self.geometry.visibility_range_end, 0.0);
        sanitize_f32(&mut self.geometry.lod_bias, 1.0);
        sanitize_f32(&mut self.geometry.extra_cull_margin, 0.0);
        sanitize_material_props(&mut self.material);
        sanitize_f32_slice(&mut self.collider.size, 1.0);
        sanitize_f32(&mut self.collider.radius, 0.5);
        sanitize_f32(&mut self.collider.height, 1.0);
        sanitize_f32_slice(&mut self.collider.offset, 0.0);
        sanitize_f32(&mut self.collider.friction, 0.5);
        sanitize_f32(&mut self.physics.mass, 1.0);
        sanitize_f32(&mut self.physics.restitution, 0.0);
        sanitize_f32(&mut self.physics.gravity_scale, 1.0);
        sanitize_f32(&mut self.physics.linear_damping, 0.0);
        sanitize_f32(&mut self.physics.angular_damping, 0.0);
        sanitize_f32_slice(&mut self.light.color, 1.0);
        sanitize_f32(&mut self.light.intensity, 1.0);
        sanitize_f32(&mut self.light.range, 10.0);
        sanitize_f32(&mut self.light.spot_angle_deg, 45.0);
        sanitize_f32(&mut self.light.shadow_bias, 0.0);
        sanitize_f32(&mut self.light.shadow_distance, 0.0);
        sanitize_f32(&mut self.camera.fov_deg, 60.0);
        sanitize_f32(&mut self.camera.near_clip, 0.1);
        sanitize_f32(&mut self.camera.far_clip, 1000.0);
        sanitize_f32(&mut self.camera.ortho_size, 10.0);
        sanitize_f32_slice(&mut self.camera.clear_color, 0.0);
        sanitize_f32_slice(&mut self.trigger.half_extents, 1.0);
        sanitize_f32(&mut self.audio.volume, 1.0);
        sanitize_f32(&mut self.audio.pitch, 1.0);
        sanitize_f32(&mut self.audio.max_distance, 25.0);
        sanitize_f32(&mut self.audio.min_distance, 1.0);
        sanitize_f32(&mut self.audio.spatial_blend, 1.0);
        sanitize_f32_slice(&mut self.node_2d.position, 0.0);
        sanitize_f32(&mut self.node_2d.rotation_deg, 0.0);
        sanitize_f32_slice(&mut self.node_2d.size, 1.0);
        sanitize_f32_slice(&mut self.node_2d.color, 1.0);
        sanitize_f32(&mut self.node_2d.mass, 1.0);
        sanitize_f32(&mut self.node_2d.gravity_scale, 1.0);
        sanitize_f32_slice(&mut self.node_2d.velocity, 0.0);
        sanitize_f32(&mut self.node_2d.camera_zoom, 1.0);
        sanitize_f32_slice(&mut self.tilemap_2d.origin, 0.0);
        sanitize_f32(&mut self.tilemap_2d.tile_size, 1.0);
        sanitize_f32_slice(&mut self.tilemap_2d.color, 1.0);
        sanitize_f32(&mut self.particles.emission_rate, 0.0);
        sanitize_f32(&mut self.particles.lifetime, 1.0);
        sanitize_f32(&mut self.particles.speed, 0.0);
        sanitize_f32(&mut self.particles.size, 1.0);
        sanitize_f32(&mut self.particles.spread_deg, 0.0);
        sanitize_f32(&mut self.particles.gravity, 0.0);
        sanitize_f32_slice(&mut self.particles.color, 1.0);
        sanitize_f32(&mut self.particles.flipbook_fps, 0.0);
        sanitize_f32_slice(&mut self.decal.color, 1.0);
        sanitize_f32(&mut self.decal.opacity, 1.0);
        sanitize_f32_slice(&mut self.decal.size, 1.0);
        sanitize_f32(&mut self.decal.fade_angle_deg, 0.0);
        sanitize_f32_slice(&mut self.reflection_probe.box_size, 1.0);
        sanitize_f32(&mut self.reflection_probe.intensity, 1.0);
        sanitize_f32(&mut self.reflection_probe.blend_distance, 0.0);
        sanitize_f32(&mut self.bone.length, 0.25);
        sanitize_f32_slice(&mut self.bone.bind_position, 0.0);
        sanitize_f32_slice(&mut self.bone.bind_rotation_deg, 0.0);
        sanitize_f32_slice(&mut self.bone.bind_scale, 1.0);
        sanitize_mat4(&mut self.bone.inverse_bind_matrix);
        sanitize_f32(&mut self.animation_player.speed_scale, 1.0);
        sanitize_f32(&mut self.animation_player.blend_time, 0.0);
        for clip in &mut self.animation_player.clips {
            clip.sanitize_non_finite_floats();
        }
        sanitize_f32(&mut self.character_body.capsule_radius, 0.5);
        sanitize_f32(&mut self.character_body.capsule_height, 1.8);
        sanitize_f32(&mut self.character_body.move_speed, 0.0);
        sanitize_f32(&mut self.character_body.sprint_multiplier, 1.0);
        sanitize_f32(&mut self.character_body.jump_velocity, 0.0);
        sanitize_f32(&mut self.character_body.gravity_scale, 1.0);
        sanitize_f32(&mut self.character_body.max_slope_deg, 45.0);
        sanitize_f32(&mut self.character_body.step_height, 0.0);
        for v in &mut self.character_body.collider_offset {
            sanitize_f32(v, 0.0);
        }
        sanitize_f32_slice(&mut self.joint.axis, 0.0);
        sanitize_f32(&mut self.joint.lower_limit, 0.0);
        sanitize_f32(&mut self.joint.upper_limit, 0.0);
        sanitize_f32(&mut self.joint.stiffness, 0.0);
        sanitize_f32(&mut self.joint.damping, 0.0);
        sanitize_f32(&mut self.joint.break_force, 0.0);
        sanitize_f32(&mut self.spawn_point.spawn_radius, 0.0);
        sanitize_f32(&mut self.spawn_point.facing_yaw_deg, 0.0);
        sanitize_f32_slice(&mut self.navigation_region.bounds_size, 1.0);
        sanitize_f32(&mut self.navigation_region.agent_radius, 0.5);
        sanitize_f32(&mut self.navigation_region.agent_height, 1.8);
        sanitize_f32(&mut self.navigation_region.max_slope_deg, 45.0);
        sanitize_f32(&mut self.navigation_region.max_climb, 0.0);
        sanitize_f32(&mut self.navigation_region.cell_size, 0.25);
        sanitize_f32(&mut self.audio_listener.master_gain, 1.0);
        sanitize_f32(&mut self.audio_listener.doppler_scale, 1.0);
        sanitize_f32(&mut self.billboard.font_size, 14.0);
        sanitize_f32_slice(&mut self.billboard.color, 1.0);
        sanitize_f32(&mut self.billboard.max_distance, 0.0);
        sanitize_f32_slice(&mut self.water_volume.size, 1.0);
        sanitize_f32_slice(&mut self.water_volume.shallow_color, 0.0);
        sanitize_f32_slice(&mut self.water_volume.deep_color, 0.0);
        sanitize_f32(&mut self.water_volume.clarity, 1.0);
        sanitize_f32(&mut self.water_volume.wave_height, 0.0);
        sanitize_f32(&mut self.water_volume.wave_speed, 0.0);
        sanitize_f32(&mut self.water_volume.buoyancy_density, 1.0);
        sanitize_f32(&mut self.water_volume.drag, 0.0);
        sanitize_f32(&mut self.spline.tension, 0.0);
        for pt in &mut self.spline.points {
            sanitize_f32_slice(pt, 0.0);
        }
        sanitize_f32_slice(&mut self.fog_volume.extents, 1.0);
        sanitize_f32(&mut self.fog_volume.density, 0.0);
        sanitize_f32_slice(&mut self.fog_volume.albedo, 1.0);
        sanitize_f32_slice(&mut self.fog_volume.emission, 0.0);
        sanitize_f32(&mut self.fog_volume.edge_fade, 0.0);
        sanitize_f32_slice(&mut self.occluder.extents, 1.0);
        sanitize_f32_slice(&mut self.wind_zone.direction, 0.0);
        sanitize_f32(&mut self.wind_zone.strength, 0.0);
        sanitize_f32(&mut self.wind_zone.turbulence, 0.0);
        sanitize_f32(&mut self.wind_zone.gust_frequency, 0.0);
        sanitize_f32(&mut self.wind_zone.radius, 0.0);
        sanitize_f32(&mut self.area_light.width, 1.0);
        sanitize_f32(&mut self.area_light.height, 1.0);
        sanitize_f32(&mut self.area_light.specular_scale, 1.0);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportProgressState {
    pub active: bool,
    pub filename: String,
    pub stage: String,
    pub progress: f32,
    pub detail: String,
    pub completed: bool,
    pub error: Option<String>,
    pub finished_at: Option<f64>,
    pub nodes_created: usize,
    pub meshes_created: usize,
    pub materials_applied: usize,
    pub textures_applied: usize,
    pub textures_total: usize,
    pub lights_converted: usize,
    pub custom_props_imported: usize,
}

impl Default for SceneNode {
    fn default() -> Self {
        Self::new(0, None, NodeKind::Node3D, "Node3D")
    }
}

impl SceneNode {
    pub fn is_character_body(&self) -> bool {
        self.has_character_body || self.kind == NodeKind::CharacterBody3D
    }

    pub fn set_character_body_enabled(&mut self, enabled: bool) {
        self.has_character_body = enabled || self.kind == NodeKind::CharacterBody3D;
        if self.has_character_body {
            self.collider.enabled = false;
            self.collider.shape = ColliderShapeKind::None;
            self.physics.enabled = false;
        }
    }

    pub fn new(id: u32, parent_id: Option<u32>, kind: NodeKind, name: impl Into<String>) -> Self {
        let mut node = Self {
            id,
            parent_id,
            name: name.into(),
            kind,
            visible: true,
            locked: false,
            prefab_source: None,
            script_source: String::new(),
            script_path: None,
            transform: Transform3DProps::default(),
            mesh: MeshProps::default(),
            geometry: GeometryProps::default(),
            material: MaterialProps::default(),
            collider: ColliderProps::default(),
            physics: Physics3DProps::default(),
            light: LightProps::default(),
            camera: CameraProps::default(),
            trigger: TriggerZoneProps::default(),
            audio: AudioSourceProps::default(),
            node_2d: Node2DProps::default(),
            tilemap_2d: Tilemap2DProps::default(),
            particles: ParticleEmitterProps::default(),
            decal: DecalProps::default(),
            reflection_probe: ReflectionProbeProps::default(),
            skeleton: SkeletonProps::default(),
            bone: BoneProps::default(),
            has_animation_player: kind == NodeKind::AnimationPlayer,
            animation_player: AnimationPlayerProps::default(),
            has_character_body: kind == NodeKind::CharacterBody3D,
            character_body: CharacterBody3DProps::default(),
            joint: Joint3DProps::default(),
            spawn_point: SpawnPointProps::default(),
            navigation_region: NavigationRegion3DProps::default(),
            audio_listener: AudioListener3DProps::default(),
            billboard: Billboard3DProps::default(),
            water_volume: WaterVolume3DProps::default(),
            spline: Spline3DProps::default(),
            fog_volume: FogVolume3DProps::default(),
            volumetric_cloud: VolumetricCloud3DProps::default(),
            occluder: Occluder3DProps::default(),
            wind_zone: WindZone3DProps::default(),
            area_light: AreaLightProps::default(),
            ui: UiElementProps::default(),
            custom_properties: std::collections::BTreeMap::new(),
        };
        match kind {
            NodeKind::Cube => {
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Box;
            }
            NodeKind::Sphere => {
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Sphere;
            }
            NodeKind::Capsule => {
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Capsule;
            }
            NodeKind::Cylinder => {
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Cylinder;
            }
            NodeKind::Plane => {
                node.transform.position = [0.0, 0.0, 0.0];
                node.transform.scale = [8.0, 1.0, 8.0];
                node.material.base_color = [0.62, 0.65, 0.69];
                node.material.roughness = 0.8;
                node.physics.is_static = true;
                node.physics.body_type = BodyType3D::Static;
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Plane;
            }
            NodeKind::Mesh3D => {
                node.collider.enabled = true;
                node.collider.shape = ColliderShapeKind::Model;
            }
            NodeKind::SunLight => {
                node.transform.position = [0.0, 10.0, 0.0];
                node.light.intensity = 1.0;
                node.light.color = [1.0, 0.96, 0.88];
                node.light.cast_shadows = true;
            }
            NodeKind::DirectionalLight => {
                node.transform.position = [0.0, 10.0, 0.0];
                node.transform.rotation_deg = [-45.0, 35.0, 0.0];
                node.light.intensity = 1.5;
                node.light.cast_shadows = true;
            }
            NodeKind::UiFrame => {
                node.ui.width = 280.0;
                node.ui.height = 180.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 0.85];
                node.ui.stroke_width = 1.5;
                node.ui.stroke_color = [0.0, 0.0, 0.0, 0.25];
                node.ui.corner_radius = 10.0;
            }
            NodeKind::UiTextView => {
                node.ui.width = 220.0;
                node.ui.height = 48.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 0.92];
                node.ui.text = "TextView".to_string();
                node.ui.text_color = [0.0, 0.0, 0.0, 1.0];
                node.ui.font_size = 18.0;
                node.ui.interactive = false;
            }
            NodeKind::UiTextButton => {
                node.ui.width = 160.0;
                node.ui.height = 54.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 1.0];
                node.ui.text = "Button".to_string();
                node.ui.text_color = [0.0, 0.0, 0.0, 1.0];
                node.ui.font_size = 18.0;
                node.ui.corner_radius = 10.0;
                node.ui.stroke_width = 1.5;
                node.ui.stroke_color = [0.0, 0.0, 0.0, 0.35];
            }
            NodeKind::UiJoyStick => {
                node.ui.anchor_x = 0.16;
                node.ui.anchor_y = 0.78;
                node.ui.width = 148.0;
                node.ui.height = 148.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 0.85];
                node.ui.joystick_knob_color = [1.0, 1.0, 1.0, 0.96];
                node.ui.stroke_width = 2.0;
                node.ui.stroke_color = [1.0, 1.0, 1.0, 0.95];
                node.ui.corner_radius = 74.0;
            }
            NodeKind::UiImageView => {
                node.ui.width = 140.0;
                node.ui.height = 140.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 1.0];
                node.ui.text_color = [0.0, 0.0, 0.0, 1.0];
                node.ui.interactive = false;
            }
            NodeKind::UiImageButton => {
                node.ui.width = 96.0;
                node.ui.height = 96.0;
                node.ui.bg_color = [1.0, 1.0, 1.0, 1.0];
                node.ui.text_color = [0.0, 0.0, 0.0, 1.0];
                node.ui.corner_radius = 12.0;
                node.ui.stroke_width = 1.5;
                node.ui.stroke_color = [0.0, 0.0, 0.0, 0.35];
            }
            NodeKind::UiProgressBar => {
                node.ui.width = 220.0;
                node.ui.height = 24.0;
                node.ui.bg_color = [0.10, 0.12, 0.16, 0.88];
                node.ui.fill_color = [0.22, 0.78, 0.42, 1.0];
                node.ui.corner_radius = 6.0;
                node.ui.progress = 0.75;
                node.ui.text = "HP".to_owned();
                node.ui.text_color = [1.0, 1.0, 1.0, 1.0];
                node.ui.font_size = 12.0;
                node.ui.interactive = false;
            }
            NodeKind::UiSlider => {
                node.ui.width = 220.0;
                node.ui.height = 32.0;
                node.ui.bg_color = [0.14, 0.16, 0.22, 0.90];
                node.ui.fill_color = [0.30, 0.62, 0.98, 1.0];
                node.ui.corner_radius = 10.0;
                node.ui.progress = 0.5;
                node.ui.min_value = 0.0;
                node.ui.max_value = 100.0;
                node.ui.text = "Volume".to_owned();
                node.ui.text_color = [0.95, 0.96, 0.98, 1.0];
                node.ui.font_size = 12.0;
                node.ui.interactive = true;
            }
            NodeKind::UiToggle => {
                node.ui.width = 180.0;
                node.ui.height = 36.0;
                node.ui.bg_color = [0.18, 0.20, 0.26, 0.92];
                node.ui.fill_color = [0.24, 0.76, 0.46, 1.0];
                node.ui.corner_radius = 14.0;
                node.ui.checked = true;
                node.ui.text = "Option".to_owned();
                node.ui.text_color = [0.95, 0.96, 0.98, 1.0];
                node.ui.font_size = 13.0;
                node.ui.interactive = true;
            }
            NodeKind::UiPanel => {
                node.ui.width = 320.0;
                node.ui.height = 220.0;
                node.ui.bg_color = [0.08, 0.10, 0.14, 0.86];
                node.ui.stroke_width = 1.5;
                node.ui.stroke_color = [0.45, 0.52, 0.68, 0.45];
                node.ui.corner_radius = 12.0;
                node.ui.text = "Panel".to_owned();
                node.ui.text_color = [0.92, 0.94, 0.98, 1.0];
                node.ui.font_size = 14.0;
                node.ui.interactive = false;
            }
            NodeKind::Decal => {
                node.transform.position = [0.0, 0.05, 0.0];
                node.transform.scale = [1.0, 0.2, 1.0];
                node.mesh.cast_shadow = false;
                node.mesh.receive_shadows = true;
            }
            NodeKind::ReflectionProbe => {
                node.transform.position = [0.0, 1.5, 0.0];
                node.transform.scale = [4.0, 4.0, 4.0];
            }
            NodeKind::Skeleton3D | NodeKind::Bone3D | NodeKind::AnimationPlayer => {
                node.transform.position = [0.0, 0.0, 0.0];
            }
            NodeKind::CharacterBody3D => {
                node.transform.position = [0.0, 1.0, 0.0];
                node.collider.enabled = false;
                node.collider.shape = ColliderShapeKind::None;
                node.physics.enabled = false;
            }
            NodeKind::Joint3D => {
                node.transform.position = [0.0, 1.0, 0.0];
            }
            NodeKind::SpawnPoint => {
                node.transform.position = [0.0, 0.1, 0.0];
            }
            NodeKind::NavigationRegion3D => {
                node.transform.position = [0.0, 0.0, 0.0];
            }
            NodeKind::AudioListener3D => {
                node.transform.position = [0.0, 1.6, 0.0];
            }
            NodeKind::Billboard3D => {
                node.transform.position = [0.0, 2.0, 0.0];
            }
            NodeKind::WaterVolume3D => {
                node.transform.position = [0.0, -1.0, 0.0];
            }
            NodeKind::Spline3D => {
                node.transform.position = [0.0, 0.5, 0.0];
            }
            NodeKind::FogVolume3D => {
                node.transform.position = [0.0, 2.0, 0.0];
            }
            NodeKind::VolumetricCloud3D => {
                node.transform.position = [0.0, 2.0, 0.0];
            }
            NodeKind::Occluder3D => {
                node.transform.position = [0.0, 1.5, 0.0];
            }
            NodeKind::WindZone3D => {
                node.transform.position = [0.0, 2.0, 0.0];
            }
            NodeKind::AreaLight => {
                node.transform.position = [0.0, 3.0, 0.0];
                node.transform.rotation_deg = [-90.0, 0.0, 0.0];
                node.light.intensity = 2.0;
                node.light.range = 12.0;
                node.light.cast_shadows = false;
            }
            NodeKind::PointLight | NodeKind::SpotLight => {
                node.transform.position = [2.0, 3.0, 2.0];
                node.light.cast_shadows = false;
                node.light.is_lite = false;
            }
            NodeKind::PointLightLite | NodeKind::SpotLightLite => {
                node.transform.position = [2.0, 3.0, 2.0];
                node.light.cast_shadows = false;
                node.light.is_lite = true;
            }
            NodeKind::Camera => {
                node.transform.position = [0.0, 2.5, 7.0];
                node.transform.rotation_deg = [-12.0, 0.0, 0.0];
            }
            _ => {}
        }
        node
    }
}

fn default_fog_enabled() -> bool {
    false
}

fn default_fog_color() -> [f32; 3] {
    [0.68, 0.76, 0.86]
}

fn default_fog_density() -> f32 {
    0.025
}

fn default_vol_density() -> f32 {
    0.042
}

fn default_vol_anisotropy() -> f32 {
    0.74
}

fn default_vol_shaft_intensity() -> f32 {
    1.35
}

fn default_vol_max_distance() -> f32 {
    42.0
}

fn default_vol_height_falloff() -> f32 {
    0.10
}

fn default_vol_color() -> [f32; 3] {
    [0.88, 0.92, 0.98]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumetricFogSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_vol_preset")]
    pub preset: u32,
    #[serde(default = "default_vol_density")]
    pub density: f32,
    #[serde(default = "default_vol_anisotropy")]
    pub anisotropy: f32,
    #[serde(default = "default_vol_shaft_intensity")]
    pub shaft_intensity: f32,
    #[serde(default = "default_vol_max_distance")]
    pub max_distance: f32,
    #[serde(default = "default_vol_height_falloff")]
    pub height_falloff: f32,
    #[serde(default = "default_vol_color")]
    pub color: [f32; 3],
    #[serde(default = "default_true_bool")]
    pub cloud_god_rays: bool,
    #[serde(default = "default_vol_cloud_god_ray_strength")]
    pub cloud_god_ray_strength: f32,
}

fn default_vol_cloud_god_ray_strength() -> f32 {
    1.0
}

fn default_vol_preset() -> u32 {
    1
}

impl Default for VolumetricFogSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: default_vol_preset(),
            density: default_vol_density(),
            anisotropy: default_vol_anisotropy(),
            shaft_intensity: default_vol_shaft_intensity(),
            max_distance: default_vol_max_distance(),
            height_falloff: default_vol_height_falloff(),
            color: default_vol_color(),
            cloud_god_rays: true,
            cloud_god_ray_strength: default_vol_cloud_god_ray_strength(),
        }
    }
}

impl VolumetricFogSettings {
    pub fn apply_preset(&mut self, preset: u32) {
        match preset {
            0 => {
                self.preset = 0;
                self.density = 0.032;
                self.anisotropy = 0.72;
                self.shaft_intensity = 1.25;
                self.max_distance = 32.0;
                self.height_falloff = 0.12;
            }
            1 => {
                self.preset = 1;
                self.density = 0.042;
                self.anisotropy = 0.74;
                self.shaft_intensity = 1.35;
                self.max_distance = 42.0;
                self.height_falloff = 0.10;
            }
            2 => {
                self.preset = 2;
                self.density = 0.052;
                self.anisotropy = 0.78;
                self.shaft_intensity = 1.55;
                self.max_distance = 56.0;
                self.height_falloff = 0.08;
            }
            3 => {
                self.preset = 3;
                self.density = 0.062;
                self.anisotropy = 0.80;
                self.shaft_intensity = 1.75;
                self.max_distance = 72.0;
                self.height_falloff = 0.06;
            }
            _ => {
                self.preset = 4;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumetricCloudsSettings {
    pub enabled: bool,
    pub preset: u32,
    pub coverage: f32,
    pub density: f32,
    pub base_altitude: f32,
    pub thickness: f32,
    pub scale: f32,
    pub wind_speed: f32,
    pub object_interaction: f32,
    pub silver_lining: f32,
    pub color: [f32; 3],
}

impl Default for VolumetricCloudsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: 0,
            coverage: 0.54,
            density: 1.15,
            base_altitude: 10.0,
            thickness: 14.0,
            scale: 0.065,
            wind_speed: 1.6,
            object_interaction: 1.0,
            silver_lining: 0.85,
            color: [0.96, 0.97, 1.0],
        }
    }
}

impl VolumetricCloudsSettings {
    pub fn apply_preset(&mut self, preset: u32) {
        match preset {
            0 => {
                self.preset = 0;
                self.coverage = 0.54;
                self.density = 1.15;
                self.base_altitude = 10.0;
                self.thickness = 14.0;
                self.scale = 0.065;
                self.wind_speed = 1.6;
                self.object_interaction = 1.0;
                self.silver_lining = 0.85;
                self.color = [0.96, 0.97, 1.0];
            }
            1 => {
                self.preset = 1;
                self.coverage = 0.62;
                self.density = 0.95;
                self.base_altitude = 0.5;
                self.thickness = 7.5;
                self.scale = 0.11;
                self.wind_speed = 1.1;
                self.object_interaction = 1.35;
                self.silver_lining = 0.75;
                self.color = [0.92, 0.95, 1.0];
            }
            2 => {
                self.preset = 2;
                self.coverage = 0.78;
                self.density = 1.75;
                self.base_altitude = 9.0;
                self.thickness = 18.0;
                self.scale = 0.055;
                self.wind_speed = 3.4;
                self.object_interaction = 1.1;
                self.silver_lining = 0.55;
                self.color = [0.64, 0.68, 0.76];
            }
            3 => {
                self.preset = 3;
                self.coverage = 0.50;
                self.density = 1.05;
                self.base_altitude = 14.0;
                self.thickness = 12.0;
                self.scale = 0.05;
                self.wind_speed = 1.4;
                self.object_interaction = 0.9;
                self.silver_lining = 1.25;
                self.color = [1.0, 0.84, 0.68];
            }
            _ => {
                self.preset = 4;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalIlluminationSettings {
    pub enabled: bool,
    pub intensity: f32,
    pub bounce_strength: f32,
    pub multi_bounce: bool,
    pub sky_strength: f32,
    pub sun_bounce: f32,
    pub ground_factor: f32,
    pub bounce_albedo: f32,
    pub ambient: f32,
    pub ambient_color: [f32; 3],
    pub probe_range: f32,
    #[serde(default)]
    pub performance_mode: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiPreset {
    Studio,
    Outdoor,
    Indoor,
    Torchlight,
    Cinematic,
    Performance,
    Custom,
}

impl GiPreset {
    pub const SELECTABLE: &'static [GiPreset] = &[
        GiPreset::Studio,
        GiPreset::Outdoor,
        GiPreset::Indoor,
        GiPreset::Torchlight,
        GiPreset::Cinematic,
        GiPreset::Performance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GiPreset::Studio => "Studio",
            GiPreset::Outdoor => "Outdoor Daylight",
            GiPreset::Indoor => "Indoor / Architectural",
            GiPreset::Torchlight => "Torchlight / Horror",
            GiPreset::Cinematic => "Cinematic",
            GiPreset::Performance => "Performance (Fast)",
            GiPreset::Custom => "Custom",
        }
    }
}

impl GlobalIlluminationSettings {
    pub fn apply_preset(&mut self, preset: GiPreset) {
        match preset {
            GiPreset::Studio => {
                self.enabled = true;
                self.intensity = 1.0;
                self.bounce_strength = 0.70;
                self.multi_bounce = true;
                self.sky_strength = 0.55;
                self.sun_bounce = 2.20;
                self.ground_factor = 0.45;
                self.bounce_albedo = 0.68;
                self.ambient = 0.08;
                self.probe_range = 14.0;
                self.performance_mode = false;
            }
            GiPreset::Outdoor => {
                self.enabled = true;
                self.intensity = 1.15;
                self.bounce_strength = 0.85;
                self.multi_bounce = true;
                self.sky_strength = 1.00;
                self.sun_bounce = 2.50;
                self.ground_factor = 0.55;
                self.bounce_albedo = 0.72;
                self.ambient = 0.10;
                self.probe_range = 24.0;
                self.performance_mode = false;
            }
            GiPreset::Indoor => {
                self.enabled = true;
                self.intensity = 1.25;
                self.bounce_strength = 1.05;
                self.multi_bounce = true;
                self.sky_strength = 0.35;
                self.sun_bounce = 1.60;
                self.ground_factor = 0.50;
                self.bounce_albedo = 0.80;
                self.ambient = 0.05;
                self.probe_range = 14.0;
                self.performance_mode = false;
            }
            GiPreset::Torchlight => {
                self.enabled = true;
                self.intensity = 1.35;
                self.bounce_strength = 1.20;
                self.multi_bounce = true;
                self.sky_strength = 0.05;
                self.sun_bounce = 0.25;
                self.ground_factor = 0.30;
                self.bounce_albedo = 0.78;
                self.ambient = 0.02;
                self.probe_range = 12.0;
                self.performance_mode = false;
            }
            GiPreset::Cinematic => {
                self.enabled = true;
                self.intensity = 1.15;
                self.bounce_strength = 0.95;
                self.multi_bounce = true;
                self.sky_strength = 0.45;
                self.sun_bounce = 2.00;
                self.ground_factor = 0.40;
                self.bounce_albedo = 0.75;
                self.ambient = 0.03;
                self.probe_range = 18.0;
                self.performance_mode = false;
            }
            GiPreset::Performance => {
                // Same exact multi-bounce GI quality & features, paired with adaptive mobile
                // 55 FPS dynamic resolution + subtle CAS sharpening for 0 visual quality loss.
                self.enabled = true;
                self.intensity = 1.25;
                self.bounce_strength = 1.05;
                self.multi_bounce = true;
                self.sky_strength = 0.35;
                self.sun_bounce = 1.60;
                self.ground_factor = 0.50;
                self.bounce_albedo = 0.80;
                self.ambient = 0.05;
                self.probe_range = 14.0;
                self.performance_mode = true;
            }
            GiPreset::Custom => {}
        }
    }

    pub fn detect_preset(&self) -> GiPreset {
        let approx = |a: f32, b: f32| (a - b).abs() < 0.015;
        for &p in GiPreset::SELECTABLE {
            let mut probe = self.clone();
            probe.apply_preset(p);
            if self.enabled == probe.enabled
                && self.multi_bounce == probe.multi_bounce
                && approx(self.intensity, probe.intensity)
                && approx(self.bounce_strength, probe.bounce_strength)
                && approx(self.sky_strength, probe.sky_strength)
                && approx(self.sun_bounce, probe.sun_bounce)
                && approx(self.ground_factor, probe.ground_factor)
                && approx(self.bounce_albedo, probe.bounce_albedo)
                && approx(self.ambient, probe.ambient)
                && approx(self.probe_range, probe.probe_range)
                && self.performance_mode == probe.performance_mode
            {
                return p;
            }
        }
        GiPreset::Custom
    }
}

impl Default for GlobalIlluminationSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 1.0,
            bounce_strength: 0.75,
            multi_bounce: true,
            sky_strength: 1.0,
            sun_bounce: 0.85,
            ground_factor: 0.45,
            bounce_albedo: 0.65,
            ambient: 0.12,
            ambient_color: [0.55, 0.62, 0.75],
            probe_range: 24.0,
            performance_mode: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvironmentSettings {
    pub sky_mode: u32,
    pub time_of_day: f32,
    pub turbidity: f32,
    pub atmosphere: f32,
    pub sun_angle: f32,
    pub exposure: f32,
    #[serde(default = "default_fog_enabled")]
    pub fog_enabled: bool,
    #[serde(default = "default_fog_color")]
    pub fog_color: [f32; 3],
    #[serde(default = "default_fog_density")]
    pub fog_density: f32,
    #[serde(default)]
    pub volumetric_fog: VolumetricFogSettings,
    #[serde(default)]
    pub volumetric_clouds: VolumetricCloudsSettings,
    #[serde(default)]
    pub global_illumination: GlobalIlluminationSettings,
}

impl Default for EnvironmentSettings {
    fn default() -> Self {
        Self {
            sky_mode: 1,
            time_of_day: 10.5,
            turbidity: 2.0,
            atmosphere: 0.45,
            sun_angle: 38.0,
            exposure: 0.95,
            fog_enabled: default_fog_enabled(),
            fog_color: default_fog_color(),
            fog_density: default_fog_density(),
            volumetric_fog: VolumetricFogSettings::default(),
            volumetric_clouds: VolumetricCloudsSettings::default(),
            global_illumination: GlobalIlluminationSettings::default(),
        }
    }
}

fn deserialize_params16<'de, D>(deserializer: D) -> Result<[f32; 16], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Vec::<f32>::deserialize(deserializer)?;
    let mut out = [0.0f32; 16];
    for (i, val) in v.into_iter().take(16).enumerate() {
        out[i] = val;
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPostFxRef {
    pub name: String,
    pub shader_path: String,
    #[serde(default)]
    pub wgsl_code: String,
    pub enabled: bool,
    #[serde(deserialize_with = "deserialize_params16")]
    pub params: [f32; 16],
    #[serde(default)]
    pub use_graph: bool,
    #[serde(default)]
    pub shader_graph_json: Option<String>,
}

impl Default for CustomPostFxRef {
    fn default() -> Self {
        Self {
            name: "Custom FX".to_string(),
            shader_path: String::new(),
            wgsl_code: bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string(),
            enabled: true,
            params: [0.0; 16],
            use_graph: false,
            shader_graph_json: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostProcessSettings {
    pub tonemap_mode: u32,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    #[serde(default = "default_bloom_quality")]
    pub bloom_quality: u8,
    #[serde(default = "default_bloom_radius")]
    pub bloom_radius: f32,
    #[serde(default = "default_auto_exposure_enabled")]
    pub auto_exposure_enabled: bool,
    #[serde(default = "default_auto_exposure_min_ev")]
    pub auto_exposure_min_ev: f32,
    #[serde(default = "default_auto_exposure_max_ev")]
    pub auto_exposure_max_ev: f32,
    #[serde(default = "default_auto_exposure_speed")]
    pub auto_exposure_speed: f32,
    pub vignette_enabled: bool,
    pub vignette_intensity: f32,
    pub vignette_smoothness: f32,
    pub ao_enabled: bool,
    pub ao_intensity: f32,
    #[serde(default = "default_ao_radius")]
    pub ao_radius: f32,
    #[serde(default = "default_ao_bias")]
    pub ao_bias: f32,
    #[serde(default = "default_ao_power")]
    pub ao_power: f32,
    pub chroma_enabled: bool,
    pub chroma_intensity: f32,
    pub grain_enabled: bool,
    pub grain_intensity: f32,
    pub dof_enabled: bool,
    pub dof_focus_dist: f32,
    pub dof_aperture: f32,
    pub color_grading_enabled: bool,
    pub temperature: f32,
    pub tint: f32,
    pub motion_blur_enabled: bool,
    pub motion_blur_intensity: f32,
    pub motion_blur_shutter: f32,
    pub sharpen_enabled: bool,
    pub sharpen_strength: f32,
    #[serde(default)]
    pub gi_enabled: bool,
    #[serde(default = "default_gi_intensity")]
    pub gi_intensity: f32,
    #[serde(default = "default_gi_radius")]
    pub gi_radius: f32,
    #[serde(default = "default_gi_ray_steps")]
    pub gi_ray_steps: u32,
    #[serde(default = "default_gi_bounce_saturation")]
    pub gi_bounce_saturation: f32,
    #[serde(default = "default_gi_specular_intensity")]
    pub gi_specular_intensity: f32,
    #[serde(default = "default_gi_sky_fallback")]
    pub gi_sky_fallback: f32,
    #[serde(default)]
    pub lens_distortion_enabled: bool,
    #[serde(default)]
    pub lens_distortion: f32,
    #[serde(default)]
    pub chroma_start_offset: f32,
    #[serde(default = "default_vignette_roundness")]
    pub vignette_roundness: f32,
    #[serde(default)]
    pub vignette_color: [f32; 3],
    #[serde(default = "default_grain_size")]
    pub grain_size: f32,
    #[serde(default = "default_dof_max_blur")]
    pub dof_max_blur: f32,
    #[serde(default)]
    pub flare_enabled: bool,
    #[serde(default = "default_flare_intensity")]
    pub flare_intensity: f32,
    #[serde(default = "default_flare_threshold")]
    pub flare_threshold: f32,
    #[serde(default)]
    pub vibrance: f32,
    #[serde(default = "default_vec3_one")]
    pub grade_gamma: [f32; 3],
    #[serde(default = "default_vec3_one")]
    pub grade_gain: [f32; 3],
    #[serde(default)]
    pub grade_offset: [f32; 3],
    #[serde(default)]
    pub grade_shadows: f32,
    #[serde(default)]
    pub grade_midtones: f32,
    #[serde(default)]
    pub grade_highlights: f32,
    #[serde(default = "default_aces_slope")]
    pub aces_slope: f32,
    #[serde(default = "default_aces_toe")]
    pub aces_toe: f32,
    #[serde(default = "default_aces_shoulder")]
    pub aces_shoulder: f32,
    #[serde(default)]
    pub aces_black_clip: f32,
    #[serde(default = "default_aces_white_clip")]
    pub aces_white_clip: f32,
    #[serde(default)]
    pub custom_passes: Vec<CustomPostFxRef>,
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self {
            tonemap_mode: 0,
            exposure: 1.00,
            contrast: 1.00,
            saturation: 1.00,
            bloom_enabled: true,
            bloom_intensity: 0.25,
            bloom_threshold: 0.90,
            bloom_quality: default_bloom_quality(),
            bloom_radius: default_bloom_radius(),
            auto_exposure_enabled: default_auto_exposure_enabled(),
            auto_exposure_min_ev: default_auto_exposure_min_ev(),
            auto_exposure_max_ev: default_auto_exposure_max_ev(),
            auto_exposure_speed: default_auto_exposure_speed(),
            vignette_enabled: true,
            vignette_intensity: 0.48,
            vignette_smoothness: 0.45,
            ao_enabled: true,
            ao_intensity: 0.65,
            ao_radius: default_ao_radius(),
            ao_bias: default_ao_bias(),
            ao_power: default_ao_power(),
            chroma_enabled: false,
            chroma_intensity: 0.15,
            grain_enabled: false,
            grain_intensity: 0.08,
            dof_enabled: false,
            dof_focus_dist: 8.0,
            dof_aperture: 0.35,
            color_grading_enabled: false,
            temperature: 0.0,
            tint: 0.0,
            motion_blur_enabled: false,
            motion_blur_intensity: 0.25,
            motion_blur_shutter: 0.5,
            sharpen_enabled: false,
            sharpen_strength: 0.15,
            gi_enabled: false,
            gi_intensity: default_gi_intensity(),
            gi_radius: default_gi_radius(),
            gi_ray_steps: default_gi_ray_steps(),
            gi_bounce_saturation: default_gi_bounce_saturation(),
            gi_specular_intensity: default_gi_specular_intensity(),
            gi_sky_fallback: default_gi_sky_fallback(),
            lens_distortion_enabled: false,
            lens_distortion: 0.0,
            chroma_start_offset: 0.0,
            vignette_roundness: default_vignette_roundness(),
            vignette_color: [0.0, 0.0, 0.0],
            grain_size: default_grain_size(),
            dof_max_blur: default_dof_max_blur(),
            flare_enabled: false,
            flare_intensity: default_flare_intensity(),
            flare_threshold: default_flare_threshold(),
            vibrance: 0.0,
            grade_gamma: default_vec3_one(),
            grade_gain: default_vec3_one(),
            grade_offset: [0.0, 0.0, 0.0],
            grade_shadows: 0.0,
            grade_midtones: 0.0,
            grade_highlights: 0.0,
            aces_slope: default_aces_slope(),
            aces_toe: default_aces_toe(),
            aces_shoulder: default_aces_shoulder(),
            aces_black_clip: 0.0,
            aces_white_clip: default_aces_white_clip(),
            custom_passes: Vec::new(),
        }
    }
}

fn default_gi_intensity() -> f32 {
    0.85
}

fn default_gi_radius() -> f32 {
    2.5
}

fn default_gi_ray_steps() -> u32 {
    8
}

fn default_gi_bounce_saturation() -> f32 {
    1.15
}

fn default_gi_specular_intensity() -> f32 {
    0.45
}

fn default_gi_sky_fallback() -> f32 {
    0.35
}

fn default_vignette_roundness() -> f32 {
    1.0
}

fn default_grain_size() -> f32 {
    1.0
}

fn default_dof_max_blur() -> f32 {
    1.0
}

fn default_flare_intensity() -> f32 {
    0.35
}

fn default_flare_threshold() -> f32 {
    1.25
}

fn default_vec3_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_aces_slope() -> f32 {
    0.88
}

fn default_aces_toe() -> f32 {
    0.55
}

fn default_aces_shoulder() -> f32 {
    0.26
}

fn default_aces_white_clip() -> f32 {
    0.04
}

fn default_bloom_quality() -> u8 {
    1
}

fn default_bloom_radius() -> f32 {
    1.0
}

fn default_auto_exposure_enabled() -> bool {
    true
}

fn default_auto_exposure_min_ev() -> f32 {
    -1.5
}

fn default_auto_exposure_max_ev() -> f32 {
    2.0
}

fn default_auto_exposure_speed() -> f32 {
    2.0
}

fn default_ao_radius() -> f32 {
    0.75
}

fn default_ao_bias() -> f32 {
    0.03
}

fn default_ao_power() -> f32 {
    1.25
}

fn default_shadows_enabled() -> bool {
    true
}

fn default_shadow_resolution() -> u32 {
    1024
}

fn default_soft_shadows() -> bool {
    true
}

pub const PHYSICS_LAYER_COUNT: usize = 8;

pub const DEFAULT_PHYSICS_LAYER_NAMES: [&str; PHYSICS_LAYER_COUNT] = [
    "Default",
    "Ground",
    "Player",
    "Enemy",
    "Object",
    "Water",
    "UI",
    "Trigger",
];

pub fn default_physics_layer_names() -> Vec<String> {
    DEFAULT_PHYSICS_LAYER_NAMES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub fn default_texture_cache_budget_mb() -> u32 {
    192
}

fn default_max_lights() -> u32 {
    64
}

fn default_physics_max_substeps() -> u32 {
    4
}

fn default_physics_collision_matrix() -> Vec<u32> {
    vec![0xFFFF_FFFFu32; PHYSICS_LAYER_COUNT]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    pub app_name: String,
    pub package_id: String,
    pub target_fps: u32,
    pub orientation: String,
    pub renderer_preference: String,
    #[serde(default = "default_shadows_enabled")]
    pub shadows_enabled: bool,
    #[serde(default = "default_shadow_resolution")]
    pub shadow_resolution: u32,
    #[serde(default = "default_shadow_distance")]
    pub shadow_distance: f32,
    #[serde(default = "default_shadow_bias")]
    pub shadow_bias: f32,
    #[serde(default = "default_soft_shadows")]
    pub soft_shadows: bool,
    #[serde(default = "default_texture_cache_budget_mb")]
    pub texture_cache_budget_mb: u32,
    #[serde(default = "default_max_lights")]
    pub max_lights: u32,
    #[serde(default)]
    pub max_draw_distance: f32,
    #[serde(default)]
    pub global_lod_bias: f32,
    #[serde(default = "default_physics_max_substeps")]
    pub physics_max_substeps: u32,
    pub gravity_y: f32,
    pub solver_iterations: u32,
    pub fixed_timestep_hz: u32,
    pub default_colliders_on_primitives: bool,
    pub ccd_default: bool,
    #[serde(default = "default_physics_layer_names")]
    pub physics_layer_names: Vec<String>,
    #[serde(default = "default_physics_collision_matrix")]
    pub physics_collision_matrix: Vec<u32>,
    #[serde(default = "default_target_platform_true")]
    pub target_desktop: bool,
    #[serde(default = "default_target_platform_true")]
    pub target_android: bool,
    #[serde(default = "default_project_input_map")]
    pub input_map: Vec<InputActionBinding>,
    #[serde(default = "default_version_code")]
    pub version_code: u32,
    #[serde(default = "default_version_name")]
    pub version_name: String,
    #[serde(default = "default_android_permissions")]
    pub android_permissions: Vec<String>,
    #[serde(default)]
    pub export_use_gradle: bool,
    #[serde(default)]
    pub android_template_path: String,
    #[serde(default)]
    pub windows_template_path: String,
    #[serde(default)]
    pub linux_template_path: String,
    #[serde(default)]
    pub custom_icon_path: String,
    #[serde(default = "default_main_scene")]
    pub main_scene: String,
    #[serde(default)]
    pub splash_scene: String,
    #[serde(default = "default_window_width")]
    pub window_width: u32,
    #[serde(default = "default_window_height")]
    pub window_height: u32,
    #[serde(default = "default_window_mode")]
    pub window_mode: String,
    #[serde(default = "default_vsync_true")]
    pub vsync: bool,
    #[serde(default = "default_gi_quality")]
    pub gi_quality: String,
    #[serde(default = "default_audio_buses")]
    pub audio_buses: Vec<AudioBusSetting>,
    #[serde(default)]
    pub windows_exe_name: String,
    #[serde(default)]
    pub linux_binary_name: String,
    #[serde(default = "default_export_signing")]
    pub export_signing: String,
    #[serde(default)]
    pub keystore_path: String,
    #[serde(default)]
    pub keystore_alias: String,
    #[serde(default)]
    pub android_abi: String,
}


#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioBusSetting {
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

fn default_main_scene() -> String {
    "main.scene".to_string()
}

fn default_window_width() -> u32 {
    1280
}

fn default_window_height() -> u32 {
    720
}

fn default_window_mode() -> String {
    "Windowed".to_string()
}

fn default_vsync_true() -> bool {
    true
}

fn default_gi_quality() -> String {
    "studio".to_string()
}

pub fn default_audio_buses() -> Vec<AudioBusSetting> {
    vec![
        AudioBusSetting {
            name: "sfx".to_string(),
            volume: 1.0,
            muted: false,
        },
        AudioBusSetting {
            name: "music".to_string(),
            volume: 1.0,
            muted: false,
        },
        AudioBusSetting {
            name: "ambient".to_string(),
            volume: 1.0,
            muted: false,
        },
        AudioBusSetting {
            name: "voice".to_string(),
            volume: 1.0,
            muted: false,
        },
    ]

}


fn default_export_signing() -> String {
    "debug".to_string()
}

fn default_version_code() -> u32 {
    1
}

fn default_version_name() -> String {
    "1.0.0".to_string()
}

pub fn default_android_permissions() -> Vec<String> {
    vec![
        "android.permission.INTERNET".to_string(),
        "android.permission.ACCESS_NETWORK_STATE".to_string(),
        "android.permission.VIBRATE".to_string(),
    ]
}

fn default_target_platform_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputActionBinding {
    pub name: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub gamepad_buttons: Vec<String>,
}

pub fn default_project_input_map() -> Vec<InputActionBinding> {
    vec![
        InputActionBinding {
            name: "move_forward".to_string(),
            keys: vec!["W".to_string(), "ArrowUp".to_string()],
            gamepad_buttons: vec!["DPadUp".to_string()],
        },
        InputActionBinding {
            name: "move_back".to_string(),
            keys: vec!["S".to_string(), "ArrowDown".to_string()],
            gamepad_buttons: vec!["DPadDown".to_string()],
        },
        InputActionBinding {
            name: "move_left".to_string(),
            keys: vec!["A".to_string(), "ArrowLeft".to_string()],
            gamepad_buttons: vec!["DPadLeft".to_string()],
        },
        InputActionBinding {
            name: "move_right".to_string(),
            keys: vec!["D".to_string(), "ArrowRight".to_string()],
            gamepad_buttons: vec!["DPadRight".to_string()],
        },
        InputActionBinding {
            name: "jump".to_string(),
            keys: vec!["Space".to_string()],
            gamepad_buttons: vec!["South".to_string()],
        },
        InputActionBinding {
            name: "interact".to_string(),
            keys: vec!["E".to_string()],
            gamepad_buttons: vec!["West".to_string()],
        },
        InputActionBinding {
            name: "sprint".to_string(),
            keys: vec!["Shift".to_string()],
            gamepad_buttons: vec!["LeftStick".to_string()],
        },
        InputActionBinding {
            name: "crouch".to_string(),
            keys: vec!["C".to_string(), "Ctrl".to_string()],
            gamepad_buttons: vec!["East".to_string()],
        },
        InputActionBinding {
            name: "flashlight".to_string(),
            keys: vec!["F".to_string()],
            gamepad_buttons: vec!["North".to_string()],
        },
        InputActionBinding {
            name: "pause".to_string(),
            keys: vec!["Escape".to_string()],
            gamepad_buttons: vec!["Start".to_string()],
        },
    ]
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            app_name: "NewBbeGame".to_string(),
            package_id: "com.bbe.newgame".to_string(),
            target_fps: 60,
            orientation: "Landscape".to_string(),
            renderer_preference: "Vulkan".to_string(),
            shadows_enabled: default_shadows_enabled(),
            shadow_resolution: default_shadow_resolution(),
            shadow_distance: default_shadow_distance(),
            shadow_bias: default_shadow_bias(),
            soft_shadows: default_soft_shadows(),
            texture_cache_budget_mb: default_texture_cache_budget_mb(),
            max_lights: default_max_lights(),
            max_draw_distance: 0.0,
            global_lod_bias: 0.0,
            physics_max_substeps: default_physics_max_substeps(),
            gravity_y: -9.81,
            solver_iterations: 8,
            fixed_timestep_hz: 60,
            default_colliders_on_primitives: true,
            ccd_default: false,
            physics_layer_names: default_physics_layer_names(),
            physics_collision_matrix: default_physics_collision_matrix(),
            target_desktop: true,
            target_android: true,
            input_map: default_project_input_map(),
            version_code: default_version_code(),
            version_name: default_version_name(),
            android_permissions: default_android_permissions(),
            export_use_gradle: false,
            android_template_path: String::new(),
            windows_template_path: String::new(),
            linux_template_path: String::new(),
            custom_icon_path: String::new(),
            main_scene: default_main_scene(),
            splash_scene: String::new(),
            window_width: default_window_width(),
            window_height: default_window_height(),
            window_mode: default_window_mode(),
            vsync: default_vsync_true(),
            gi_quality: default_gi_quality(),
            audio_buses: default_audio_buses(),
            windows_exe_name: String::new(),
            linux_binary_name: String::new(),
            export_signing: default_export_signing(),
            keystore_path: String::new(),
            keystore_alias: String::new(),
            android_abi: String::new(),
        }
    }
}

impl ProjectSettings {
    pub fn sanitize_non_finite_floats(&mut self) {
        sanitize_f32(&mut self.shadow_distance, default_shadow_distance());
        sanitize_f32(&mut self.shadow_bias, default_shadow_bias());
        sanitize_f32(&mut self.max_draw_distance, 0.0);
        sanitize_f32(&mut self.global_lod_bias, 0.0);
        sanitize_f32(&mut self.gravity_y, -9.81);
        for bus in &mut self.audio_buses {
            sanitize_f32(&mut bus.volume, 1.0);
            bus.volume = bus.volume.clamp(0.0, 4.0);
        }
        self.window_width = self.window_width.clamp(320, 7680);
        self.window_height = self.window_height.clamp(240, 4320);
    }

    pub fn ensure_physics_layers_initialized(&mut self) {
        if self.physics_layer_names.len() < PHYSICS_LAYER_COUNT {
            let defaults = default_physics_layer_names();
            for i in self.physics_layer_names.len()..PHYSICS_LAYER_COUNT {
                self.physics_layer_names.push(defaults[i].clone());
            }
        }
        if self.physics_collision_matrix.len() < PHYSICS_LAYER_COUNT {
            self.physics_collision_matrix
                .resize(PHYSICS_LAYER_COUNT, 0xFFFF_FFFFu32);
        }
    }

    pub fn normalized_layer_names(&self) -> Vec<String> {
        let mut names = Vec::with_capacity(PHYSICS_LAYER_COUNT);
        for i in 0..PHYSICS_LAYER_COUNT {
            let custom = self
                .physics_layer_names
                .get(i)
                .map(|s| s.trim())
                .unwrap_or("");
            if custom.is_empty() {
                names.push(DEFAULT_PHYSICS_LAYER_NAMES[i].to_string());
            } else {
                names.push(custom.to_string());
            }
        }
        names
    }

    pub fn layer_name(&self, layer_1based: u32) -> String {
        if (1..=(PHYSICS_LAYER_COUNT as u32)).contains(&layer_1based) {
            let idx = (layer_1based - 1) as usize;
            let custom = self
                .physics_layer_names
                .get(idx)
                .map(|s| s.trim())
                .unwrap_or("");
            if !custom.is_empty() {
                return custom.to_string();
            }
            return DEFAULT_PHYSICS_LAYER_NAMES[idx].to_string();
        }
        format!("Layer {}", layer_1based)
    }

    pub fn layers_collide(&self, a: usize, b: usize) -> bool {
        if a >= PHYSICS_LAYER_COUNT || b >= PHYSICS_LAYER_COUNT {
            return true;
        }
        let mask_a = self
            .physics_collision_matrix
            .get(a)
            .copied()
            .unwrap_or(0xFFFF_FFFFu32);
        let mask_b = self
            .physics_collision_matrix
            .get(b)
            .copied()
            .unwrap_or(0xFFFF_FFFFu32);
        ((mask_a & (1u32 << b)) != 0) && ((mask_b & (1u32 << a)) != 0)
    }

    pub fn set_layers_collide(&mut self, a: usize, b: usize, enabled: bool) {
        if a >= PHYSICS_LAYER_COUNT || b >= PHYSICS_LAYER_COUNT {
            return;
        }
        self.ensure_physics_layers_initialized();
        let bit_b = 1u32 << b;
        let bit_a = 1u32 << a;
        if enabled {
            self.physics_collision_matrix[a] |= bit_b;
            self.physics_collision_matrix[b] |= bit_a;
        } else {
            self.physics_collision_matrix[a] &= !bit_b;
            self.physics_collision_matrix[b] &= !bit_a;
        }
    }

    pub fn set_all_layer_collisions(&mut self, enabled: bool) {
        self.ensure_physics_layers_initialized();
        let val = if enabled { 0xFFFF_FFFFu32 } else { 0u32 };
        for row in &mut self.physics_collision_matrix {
            *row = val;
        }
    }

    pub fn collision_matrix_mask_for_layer(&self, layer_1based: u32) -> u32 {
        if (1..=(PHYSICS_LAYER_COUNT as u32)).contains(&layer_1based) {
            let idx = (layer_1based - 1) as usize;
            self.physics_collision_matrix
                .get(idx)
                .copied()
                .unwrap_or(0xFFFF_FFFFu32)
        } else {
            0xFFFF_FFFFu32
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Mode3D,
    Mode2D,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GizmoMode {
    Select,
    Move,
    Rotate,
    Scale,
}

impl GizmoMode {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Select => 0,
            Self::Move => 1,
            Self::Rotate => 2,
            Self::Scale => 3,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaytestWindowMode {
    Fullscreen,
    Windowed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneDocument {
    pub name: String,
    #[serde(default)]
    pub ui_only: bool,
    pub next_node_id: u32,
    pub main_script: String,
    pub environment: EnvironmentSettings,
    pub post_process: PostProcessSettings,
    pub nodes: Vec<SceneNode>,
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub occupied_anim_ids: HashSet<String>,
    #[serde(skip)]
    pub selected_id: Option<u32>,
    #[serde(skip)]
    pub selected_ids: Vec<u32>,
}

impl Default for SceneDocument {
    fn default() -> Self {
        Self {
            name: "Main".to_string(),
            ui_only: false,
            next_node_id: 1,
            main_script: Self::default_main_script(),
            environment: EnvironmentSettings::default(),
            post_process: PostProcessSettings::default(),
            nodes: Vec::new(),
            occupied_anim_ids: HashSet::new(),
            selected_id: None,
            selected_ids: Vec::new(),
        }
    }
}

impl SceneDocument {
    /// Creates a lightweight UI + `.bb` script-only splash scene (no 3D viewport pass).
    pub fn new_ui_splash_scene(scene_name: &str, main_scene_name: &str) -> Self {
        let mut doc = Self::default();
        let clean_name = if scene_name.trim().is_empty() {
            "Splash"
        } else {
            scene_name.trim()
        };
        let target_main = {
            let trimmed = main_scene_name
                .trim()
                .trim_end_matches(".json")
                .trim_end_matches(".scene");
            if trimmed.is_empty() { "Main" } else { trimmed }
        };
        doc.name = clean_name.to_string();
        doc.ui_only = true;
        doc.main_script = format!(
            "// UI + Script Splash Scene (no 3D render pass)
             let elapsed = 0.0
             let duration = 2.0
             let switched = false
             
             fn update(dt) {{
             	if switched {{ return }}
             	elapsed = elapsed + dt
             	if elapsed >= duration {{
             		switched = true
             		load_scene_name(\"{target_main}\")
             	}}
             }}
"
        );

        let bg_id = doc.add_node(NodeKind::UiPanel, None);
        if let Some(bg) = doc.node_by_id_mut(bg_id) {
            bg.name = "SplashBackground".to_string();
            bg.ui.anchor_x = 0.5;
            bg.ui.anchor_y = 0.5;
            bg.ui.width = 1920.0;
            bg.ui.height = 1080.0;
            bg.ui.bg_color = [0.027, 0.031, 0.047, 1.0];
            bg.ui.stroke_width = 0.0;
            bg.ui.corner_radius = 0.0;
            bg.ui.interactive = false;
        }

        let sub_id = doc.add_node(NodeKind::UiTextView, None);
        if let Some(sub) = doc.node_by_id_mut(sub_id) {
            sub.name = "SplashPoweredBy".to_string();
            sub.ui.anchor_x = 0.5;
            sub.ui.anchor_y = 0.44;
            sub.ui.width = 320.0;
            sub.ui.height = 30.0;
            sub.ui.text = "POWERED BY".to_string();
            sub.ui.font_size = 13.0;
            sub.ui.bg_color = [0.0, 0.0, 0.0, 0.0];
            sub.ui.text_color = [0.54, 0.58, 0.65, 1.0];
            sub.ui.interactive = false;
        }

        let title_id = doc.add_node(NodeKind::UiTextView, None);
        if let Some(title) = doc.node_by_id_mut(title_id) {
            title.name = "SplashTitle".to_string();
            title.ui.anchor_x = 0.5;
            title.ui.anchor_y = 0.51;
            title.ui.width = 420.0;
            title.ui.height = 56.0;
            title.ui.text = "BludosBittenEngine".to_string();
            title.ui.font_size = 28.0;
            title.ui.bg_color = [0.0, 0.0, 0.0, 0.0];
            title.ui.text_color = [0.96, 0.97, 0.99, 1.0];
            title.ui.interactive = false;
        }

        doc
    }

    pub fn generate_unique_anim_id(&mut self) -> String {
        for n in &self.nodes {
            for c in &n.animation_player.clips {
                if !c.id.is_empty() {
                    self.occupied_anim_ids.insert(c.id.clone());
                }
            }
        }
        const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        let mut state = nanos
            ^ ((self.occupied_anim_ids.len() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
            ^ ((self.nodes.len() as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
            ^ 0xD1B5_4A32_D192_ED03;
        for _ in 0..4096 {
            let mut id = String::from("anm_");
            for _ in 0..8 {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let idx = ((state >> 32) as usize) % ALPHABET.len();
                id.push(ALPHABET[idx] as char);
            }
            if self.occupied_anim_ids.insert(id.clone()) {
                return id;
            }
        }
        let fallback = format!("anm_{:08x}", self.occupied_anim_ids.len() + 1);
        self.occupied_anim_ids.insert(fallback.clone());
        fallback
    }

    pub fn resolve_animation_player_node(&self, selected_id: Option<u32>) -> Option<u32> {
        let sid = selected_id?;
        let mut cur = Some(sid);
        let mut depth = 0usize;
        while let Some(id) = cur {
            if depth > 64 {
                break;
            }
            if let Some(node) = self.node_by_id(id) {
                if node.has_animation_player || node.kind == NodeKind::AnimationPlayer {
                    return Some(id);
                }
                for child in self.nodes.iter().filter(|n| n.parent_id == Some(id)) {
                    if child.has_animation_player || child.kind == NodeKind::AnimationPlayer {
                        return Some(child.id);
                    }
                }
                cur = node.parent_id;
            } else {
                break;
            }
            depth += 1;
        }
        None
    }

    pub fn is_valid_anim_id_for_node(&self, node_id: u32, anim_id: &str) -> bool {
        if anim_id.is_empty() {
            return false;
        }
        self.node_by_id(node_id).is_some_and(|n| {
            (n.has_animation_player || n.kind == NodeKind::AnimationPlayer)
                && n.animation_player.clips.iter().any(|c| c.id == anim_id)
        })
    }

    pub fn sanitize_non_finite_floats(&mut self) {
        sanitize_f32(&mut self.environment.time_of_day, 10.5);
        sanitize_f32(&mut self.environment.turbidity, 2.0);
        sanitize_f32(&mut self.environment.atmosphere, 0.45);
        sanitize_f32(&mut self.environment.sun_angle, 38.0);
        sanitize_f32(&mut self.environment.exposure, 0.95);
        sanitize_f32_slice(&mut self.environment.fog_color, 0.0);
        sanitize_f32(&mut self.environment.fog_density, 0.0);
        sanitize_f32(&mut self.environment.volumetric_fog.density, 0.0);
        sanitize_f32(&mut self.environment.volumetric_fog.anisotropy, 0.0);
        sanitize_f32(&mut self.environment.volumetric_fog.shaft_intensity, 0.0);
        sanitize_f32(&mut self.environment.volumetric_fog.max_distance, 0.0);
        sanitize_f32(&mut self.environment.volumetric_fog.height_falloff, 0.0);
        sanitize_f32_slice(&mut self.environment.volumetric_fog.color, 1.0);
        sanitize_f32(&mut self.environment.volumetric_fog.cloud_god_ray_strength, 1.0);
        sanitize_f32(&mut self.environment.volumetric_clouds.coverage, 0.54);
        sanitize_f32(&mut self.environment.volumetric_clouds.density, 1.15);
        sanitize_f32(&mut self.environment.volumetric_clouds.base_altitude, 10.0);
        sanitize_f32(&mut self.environment.volumetric_clouds.thickness, 14.0);
        sanitize_f32(&mut self.environment.volumetric_clouds.scale, 0.065);
        sanitize_f32(&mut self.environment.volumetric_clouds.wind_speed, 1.6);
        sanitize_f32(&mut self.environment.volumetric_clouds.object_interaction, 1.0);
        sanitize_f32(&mut self.environment.volumetric_clouds.silver_lining, 0.85);
        sanitize_f32_slice(&mut self.environment.volumetric_clouds.color, 1.0);
        sanitize_f32(&mut self.post_process.exposure, 1.0);
        sanitize_f32(&mut self.post_process.contrast, 1.0);
        sanitize_f32(&mut self.post_process.saturation, 1.0);
        sanitize_f32(&mut self.post_process.bloom_intensity, 0.0);
        sanitize_f32(&mut self.post_process.bloom_threshold, 1.0);
        sanitize_f32(&mut self.post_process.vignette_intensity, 0.0);
        sanitize_f32(&mut self.post_process.vignette_smoothness, 0.5);
        sanitize_f32(&mut self.post_process.ao_intensity, 0.0);
        sanitize_f32(&mut self.post_process.ao_radius, 0.5);
        sanitize_f32(&mut self.post_process.ao_bias, 0.0);
        sanitize_f32(&mut self.post_process.ao_power, 1.0);
        sanitize_f32(&mut self.post_process.chroma_intensity, 0.0);
        sanitize_f32(&mut self.post_process.grain_intensity, 0.0);
        sanitize_f32(&mut self.post_process.dof_focus_dist, 10.0);
        sanitize_f32(&mut self.post_process.dof_aperture, 0.0);
        sanitize_f32(&mut self.post_process.temperature, 0.0);
        sanitize_f32(&mut self.post_process.tint, 0.0);
        sanitize_f32(&mut self.post_process.motion_blur_intensity, 0.0);
        sanitize_f32(&mut self.post_process.motion_blur_shutter, 0.0);
        sanitize_f32(&mut self.post_process.sharpen_strength, 0.0);
        for pass in &mut self.post_process.custom_passes {
            sanitize_f32_slice(&mut pass.params, 0.0);
        }
        for node in &mut self.nodes {
            node.sanitize_non_finite_floats();
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        let mut sanitized = self.clone();
        sanitized.sanitize_non_finite_floats();
        serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())
    }

    pub fn default_3d() -> Self {
        Self::from_template("Main", "empty_3d")
    }

    pub fn default_main_script() -> String {
        String::new()
    }

    pub fn from_template(scene_name: &str, template: &str) -> Self {
        let mut doc = Self {
            name: scene_name.to_string(),
            ui_only: false,
            next_node_id: 2,
            main_script: Self::default_main_script(),
            environment: EnvironmentSettings::default(),
            post_process: PostProcessSettings::default(),
            nodes: vec![SceneNode::new(1, None, NodeKind::Environment, "Environment")],
            occupied_anim_ids: HashSet::new(),
            selected_id: None,
            selected_ids: Vec::new(),
        };

        match template {
            "3d_physics" => {
                let sun = doc.add_node(NodeKind::SunLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(sun) {
                    n.name = "SunLight".to_string();
                }
                let floor = doc.add_node(NodeKind::Plane, Some(1));
                if let Some(n) = doc.node_by_id_mut(floor) {
                    n.name = "Ground".to_string();
                    n.transform.scale = [12.0, 1.0, 12.0];
                    n.physics.enabled = true;
                    n.physics.is_static = true;
                    n.physics.body_type = BodyType3D::Static;
                }
                let cube = doc.add_node(NodeKind::Cube, Some(1));
                if let Some(n) = doc.node_by_id_mut(cube) {
                    n.name = "PhysicsCrate".to_string();
                    n.transform.position = [0.0, 3.5, 0.0];
                    n.material.base_color = [0.88, 0.45, 0.18];
                    n.physics.enabled = true;
                    n.physics.is_static = false;
                    n.physics.mass = 2.0;
                    n.physics.restitution = 0.45;
                }
                let sphere = doc.add_node(NodeKind::Sphere, Some(1));
                if let Some(n) = doc.node_by_id_mut(sphere) {
                    n.name = "BouncyOrb".to_string();
                    n.transform.position = [1.4, 5.2, 0.0];
                    n.material.base_color = [0.22, 0.62, 0.96];
                    n.material.metallic = 0.35;
                    n.material.roughness = 0.2;
                    n.physics.enabled = true;
                    n.physics.restitution = 0.75;
                }
            }
            "2d_platformer" => {
                let cam = doc.add_node(NodeKind::Camera2D, Some(1));
                if let Some(n) = doc.node_by_id_mut(cam) {
                    n.name = "MainCamera2D".to_string();
                }
                let map = doc.add_node(NodeKind::Tilemap2D, Some(1));
                if let Some(n) = doc.node_by_id_mut(map) {
                    n.name = "LevelTiles".to_string();
                    n.tilemap_2d.cells = vec![
                        (-4, 2),
                        (-3, 2),
                        (-2, 2),
                        (-1, 2),
                        (0, 2),
                        (1, 2),
                        (2, 2),
                        (3, 2),
                        (4, 2),
                        (2, 0),
                        (3, 0),
                    ];
                }
                let player = doc.add_node(NodeKind::Sprite2D, Some(1));
                if let Some(n) = doc.node_by_id_mut(player) {
                    n.name = "Player2D".to_string();
                    n.node_2d.position = [0.0, -32.0];
                    n.node_2d.size = [32.0, 44.0];
                    n.node_2d.color = [0.96, 0.62, 0.04, 1.0];
                    n.node_2d.physics_enabled = true;
                }
            }
            "day_night" => {
                doc.environment.time_of_day = 17.6;
                doc.environment.turbidity = 3.2;
                doc.environment.atmosphere = 0.62;
                doc.post_process.bloom_enabled = true;
                doc.post_process.bloom_intensity = 0.35;
                doc.post_process.vignette_enabled = true;
                doc.post_process.vignette_intensity = 0.24;
                let sun = doc.add_node(NodeKind::SunLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(sun) {
                    n.name = "SunLight".to_string();
                }
                let ground = doc.add_node(NodeKind::Plane, Some(1));
                if let Some(n) = doc.node_by_id_mut(ground) {
                    n.name = "PlazaFloor".to_string();
                    n.transform.scale = [14.0, 1.0, 14.0];
                    n.material.base_color = [0.24, 0.26, 0.30];
                    n.material.roughness = 0.35;
                }
                let pillar = doc.add_node(NodeKind::Cylinder, Some(1));
                if let Some(n) = doc.node_by_id_mut(pillar) {
                    n.name = "BeaconPillar".to_string();
                    n.transform.position = [0.0, 1.5, 0.0];
                    n.transform.scale = [0.6, 3.0, 0.6];
                    n.material.metallic = 0.85;
                    n.material.roughness = 0.18;
                }
                let lamp = doc.add_node(NodeKind::PointLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(lamp) {
                    n.name = "WarmLamp".to_string();
                    n.transform.position = [2.2, 2.4, 1.5];
                    n.light.color = [1.0, 0.68, 0.32];
                    n.light.intensity = 4.5;
                    n.light.range = 14.0;
                }
            }
            "3d_action" => {
                let sun = doc.add_node(NodeKind::SunLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(sun) {
                    n.name = "SunLight".to_string();
                }
                let cam = doc.add_node(NodeKind::Camera, Some(1));
                if let Some(n) = doc.node_by_id_mut(cam) {
                    n.name = "MainCamera".to_string();
                    n.transform.position = [0.0, 3.0, 8.0];
                    n.transform.rotation_deg = [-16.0, 0.0, 0.0];
                }
                let player = doc.add_node(NodeKind::Cube, Some(1));
                if let Some(n) = doc.node_by_id_mut(player) {
                    n.name = "PlayerHero".to_string();
                    n.transform.position = [0.0, 0.5, 0.0];
                    n.material.base_color = [0.23, 0.51, 0.96];
                    n.material.metallic = 0.25;
                    n.material.roughness = 0.3;
                    n.physics.enabled = true;
                }
                let target = doc.add_node(NodeKind::Sphere, Some(1));
                if let Some(n) = doc.node_by_id_mut(target) {
                    n.name = "TargetOrb".to_string();
                    n.transform.position = [3.0, 0.8, -2.0];
                    n.material.base_color = [0.95, 0.45, 0.18];
                    n.material.metallic = 0.4;
                    n.material.roughness = 0.22;
                }
            }
            "ui_dashboard" => {
                let sun = doc.add_node(NodeKind::SunLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(sun) {
                    n.name = "SunLight".to_string();
                }
            }
            _ => {
                let sun = doc.add_node(NodeKind::SunLight, Some(1));
                if let Some(n) = doc.node_by_id_mut(sun) {
                    n.name = "SunLight".to_string();
                }
                let floor = doc.add_node(NodeKind::Plane, Some(1));
                if let Some(n) = doc.node_by_id_mut(floor) {
                    n.name = "Floor".to_string();
                    n.transform.position = [0.0, 0.0, 0.0];
                    n.transform.scale = [10.0, 1.0, 10.0];
                    n.material.base_color = [0.60, 0.62, 0.65];
                    n.material.metallic = 0.05;
                    n.material.roughness = 0.78;
                    n.physics.enabled = true;
                    n.physics.is_static = true;
                    n.physics.body_type = BodyType3D::Static;
                    n.collider.enabled = true;
                    n.collider.shape = ColliderShapeKind::Plane;
                }
                let cube = doc.add_node(NodeKind::Cube, Some(1));
                if let Some(n) = doc.node_by_id_mut(cube) {
                    n.name = "HeroCube".to_string();
                    n.transform.position = [0.0, 0.5, 0.0];
                    n.material.base_color = [0.52, 0.74, 0.98];
                    n.material.metallic = 0.20;
                    n.material.roughness = 0.35;
                    n.collider.enabled = true;
                    n.collider.shape = ColliderShapeKind::Box;
                }
            }
        }

        doc.ensure_hierarchy_roots();
        doc
    }

    pub fn environment_id(&self) -> Option<u32> {
        self.nodes
            .iter()
            .find(|n| n.kind == NodeKind::Environment)
            .map(|n| n.id)
    }


    pub fn alloc_id(&mut self) -> u32 {
        let max_existing = self.nodes.iter().map(|n| n.id).max().unwrap_or(0);
        if self.next_node_id <= max_existing {
            self.next_node_id = max_existing + 1;
        }
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    pub fn ensure_hierarchy_roots(&mut self) -> u32 {
        let env_id = if let Some(id) = self.environment_id() {
            if let Some(node) = self.node_by_id_mut(id) {
                node.parent_id = None;
            }
            id
        } else {
            let id = self.alloc_id();
            self.nodes
                .insert(0, SceneNode::new(id, None, NodeKind::Environment, "Environment"));
            id
        };

        let valid_ids: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        for node in &mut self.nodes {
            if node.kind == NodeKind::Environment {
                node.parent_id = None;
            } else {
                let valid_parent = match node.parent_id {
                    None => false,
                    Some(pid) => pid != node.id && valid_ids.contains(&pid),
                };
                if !valid_parent {
                    node.parent_id = Some(env_id);
                }
            }
        }

        let node_ids: Vec<u32> = self.nodes.iter().map(|n| n.id).collect();
        for nid in node_ids {
            if nid == env_id {
                continue;
            }
            let mut visited = HashSet::new();
            visited.insert(nid);
            let mut cur = self.node_by_id(nid).and_then(|n| n.parent_id);
            let mut cyclic = false;
            while let Some(pid) = cur {
                if !visited.insert(pid) {
                    cyclic = true;
                    break;
                }
                cur = self.node_by_id(pid).and_then(|n| n.parent_id);
            }
            if cyclic {
                if let Some(node) = self.node_by_id_mut(nid) {
                    node.parent_id = Some(env_id);
                }
            }
        }

        self.selected_ids.retain(|sid| valid_ids.contains(sid));
        if self.selected_id.is_some_and(|sid| !valid_ids.contains(&sid)) {
            self.selected_id = self.selected_ids.last().copied();
        }

        env_id
    }


    pub fn is_descendant(&self, candidate_id: u32, ancestor_id: u32) -> bool {
        let mut current = Some(candidate_id);
        let mut steps = 0usize;
        while let Some(id) = current {
            if id == ancestor_id {
                return true;
            }
            if steps > self.nodes.len() {
                return false;
            }
            steps += 1;
            current = self.node_by_id(id).and_then(|n| n.parent_id);
        }
        false
    }

    pub fn can_reparent(&self, node_id: u32, new_parent_id: u32) -> bool {
        if node_id == new_parent_id {
            return false;
        }
        let Some(node) = self.node_by_id(node_id) else {
            return false;
        };
        if node.kind == NodeKind::Environment {
            return false;
        }
        if self.node_by_id(new_parent_id).is_none() {
            return false;
        }
        !self.is_descendant(new_parent_id, node_id)
    }

    fn parent_world_transform(&self, parent_id: Option<u32>) -> Transform3DProps {
        match parent_id.and_then(|pid| self.node_by_id(pid)) {
            Some(p) if p.kind != NodeKind::Environment => self.world_transform(p.id),
            _ => Transform3DProps {
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                uniform_scale: false,
                runtime_rotation_quat: None,
            },
        }
    }

    pub fn attach_node_to_bone(
        &mut self,
        node_id: u32,
        bone_id: u32,
        snap_to_bone: bool,
    ) -> bool {
        if !self.can_reparent(node_id, bone_id) {
            return false;
        }
        let is_bone = self
            .node_by_id(bone_id)
            .map(|n| n.kind == NodeKind::Bone3D)
            .unwrap_or(false);
        if !is_bone {
            return false;
        }
        if snap_to_bone {
            let old_world = self.world_transform(node_id);
            let bone_world = self.world_transform(bone_id);
            let local_scale = [
                if bone_world.scale[0].abs() > 1e-5 {
                    old_world.scale[0] / bone_world.scale[0]
                } else {
                    old_world.scale[0]
                },
                if bone_world.scale[1].abs() > 1e-5 {
                    old_world.scale[1] / bone_world.scale[1]
                } else {
                    old_world.scale[1]
                },
                if bone_world.scale[2].abs() > 1e-5 {
                    old_world.scale[2] / bone_world.scale[2]
                } else {
                    old_world.scale[2]
                },
            ];
            if let Some(node) = self.node_by_id_mut(node_id) {
                node.parent_id = Some(bone_id);
                node.transform.position = [0.0, 0.0, 0.0];
                node.transform.rotation_deg = [0.0, 0.0, 0.0];
                node.transform.scale = local_scale;
                return true;
            }
            return false;
        }
        self.reparent_node(node_id, bone_id)
    }

    pub fn reparent_node(&mut self, node_id: u32, new_parent_id: u32) -> bool {
        if !self.can_reparent(node_id, new_parent_id) {
            return false;
        }
        let is_3d = self.node_by_id(node_id).is_some_and(|n| n.kind.is_3d());
        let new_local = if is_3d {
            let old_world = self.world_transform(node_id);
            let parent_world = self.parent_world_transform(Some(new_parent_id));
            Some(world_to_local_transform(&old_world, &parent_world))
        } else {
            None
        };
        if let Some(node) = self.node_by_id_mut(node_id) {
            node.parent_id = Some(new_parent_id);
            if let Some(tf) = new_local {
                node.transform = tf;
            }
            return true;
        }
        false
    }

    pub fn reorder_node(&mut self, id: u32, new_parent_id: u32, mut insert_index: usize) -> bool {
        if !self.can_reparent(id, new_parent_id) {
            return false;
        }
        let current_parent = self.node_by_id(id).and_then(|n| n.parent_id);
        if current_parent == Some(new_parent_id) {
            if let Some(cur_idx) = self
                .nodes
                .iter()
                .filter(|n| n.parent_id == Some(new_parent_id))
                .position(|n| n.id == id)
            {
                if cur_idx < insert_index {
                    insert_index -= 1;
                }
            }
        } else if !self.reparent_node(id, new_parent_id) {
            return false;
        }
        let Some(cur_pos) = self.nodes.iter().position(|n| n.id == id) else {
            return false;
        };
        let node = self.nodes.remove(cur_pos);
        let sibling_positions: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, n)| (n.parent_id == Some(new_parent_id)).then_some(idx))
            .collect();
        let target_idx = if sibling_positions.is_empty() {
            self.nodes.len()
        } else if insert_index >= sibling_positions.len() {
            sibling_positions[sibling_positions.len() - 1] + 1
        } else {
            sibling_positions[insert_index]
        };
        self.nodes.insert(target_idx, node);
        self.ensure_hierarchy_roots();
        true
    }

    pub fn unique_name(&self, base: &str) -> String {
        if !self.nodes.iter().any(|n| n.name == base) {
            return base.to_string();
        }
        let mut idx = 2u32;
        loop {
            let candidate = format!("{base}_{idx}");
            if !self.nodes.iter().any(|n| n.name == candidate) {
                return candidate;
            }
            idx += 1;
        }
    }

    pub fn add_node(&mut self, kind: NodeKind, selected_id: Option<u32>) -> u32 {
        let env_id = self.ensure_hierarchy_roots();
        if kind == NodeKind::Environment {
            return env_id;
        }

        let parent_id = selected_id
            .filter(|pid| self.node_by_id(*pid).is_some())
            .or(Some(env_id));

        let id = self.alloc_id();
        let name = self.unique_name(kind.display_name());
        let node = SceneNode::new(id, parent_id, kind, name);
        self.nodes.push(node);
        self.ensure_hierarchy_roots();
        id
    }

    pub fn add_node_with_defaults(
        &mut self,
        kind: NodeKind,
        parent_id: Option<u32>,
        default_colliders: bool,
        ccd_default: bool,
    ) -> u32 {
        let id = self.add_node(kind, parent_id);
        if let Some(node) = self.node_by_id_mut(id) {
            if !default_colliders && kind.is_3d_mesh() {
                node.collider.enabled = false;
            }
            if ccd_default && (kind.is_3d_mesh() || kind == NodeKind::Node3D) {
                node.physics.ccd_enabled = true;
            }
        }
        id
    }

    pub fn remove_node(&mut self, id: u32) -> bool {
        let Some(node) = self.node_by_id(id) else {
            return false;
        };
        if !node.kind.is_deletable() {
            return false;
        }

        let mut to_remove = HashSet::new();
        to_remove.insert(id);
        loop {
            let mut added = false;
            for n in &self.nodes {
                if !to_remove.contains(&n.id)
                    && n.parent_id.is_some_and(|pid| to_remove.contains(&pid))
                {
                    to_remove.insert(n.id);
                    added = true;
                }
            }
            if !added {
                break;
            }
        }

        self.nodes.retain(|n| !to_remove.contains(&n.id));
        self.selected_ids.retain(|sid| !to_remove.contains(sid));
        if self.selected_id.is_some_and(|sid| to_remove.contains(&sid)) {
            self.selected_id = self.selected_ids.last().copied();
        }
        self.ensure_hierarchy_roots();
        true
    }

    pub fn delete_node(&mut self, id: u32) -> bool {
        self.remove_node(id)
    }

    pub fn select_node(&mut self, id: Option<u32>) {
        self.selected_ids.clear();
        self.selected_id = id.filter(|nid| self.node_by_id(*nid).is_some());
    }

    pub fn toggle_multi_select(&mut self, id: u32) {
        if self.node_by_id(id).is_none() {
            return;
        }
        if self.selected_ids.is_empty() {
            if let Some(primary) = self.selected_id {
                if primary == id {
                    self.selected_id = None;
                    return;
                }
                if self.node_by_id(primary).is_some() {
                    self.selected_ids.push(primary);
                }
            }
            self.selected_ids.push(id);
            self.selected_id = Some(id);
            return;
        }
        if let Some(pos) = self.selected_ids.iter().position(|&nid| nid == id) {
            self.selected_ids.remove(pos);
            if self.selected_id == Some(id) {
                self.selected_id = self.selected_ids.last().copied();
            }
        } else {
            self.selected_ids.push(id);
            self.selected_id = Some(id);
        }
    }

    pub fn clear_multi_select(&mut self) {
        self.selected_ids.clear();
    }

    pub fn effective_selected_ids(&self) -> Vec<u32> {
        if !self.selected_ids.is_empty() {
            self.selected_ids
                .iter()
                .copied()
                .filter(|id| self.node_by_id(*id).is_some())
                .collect()
        } else {
            self.selected_id
                .into_iter()
                .filter(|id| self.node_by_id(*id).is_some())
                .collect()
        }
    }

    pub fn is_selected(&self, id: u32) -> bool {
        if !self.selected_ids.is_empty() {
            self.selected_ids.contains(&id)
        } else {
            self.selected_id == Some(id)
        }
    }

    pub fn duplicate_node(&mut self, id: u32) -> Option<u32> {
        let root = self.node_by_id(id)?.clone();
        if root.kind == NodeKind::Environment {
            return None;
        }

        let mut subtree_ids = vec![id];
        let mut cursor = 0;
        while cursor < subtree_ids.len() {
            let pid = subtree_ids[cursor];
            cursor += 1;
            for n in &self.nodes {
                if n.parent_id == Some(pid) && !subtree_ids.contains(&n.id) {
                    subtree_ids.push(n.id);
                }
            }
        }

        let mut id_map = HashMap::new();
        for old_id in &subtree_ids {
            id_map.insert(*old_id, self.alloc_id());
        }

        let mut used_names: HashSet<String> = self.nodes.iter().map(|n| n.name.clone()).collect();
        let mut clones = Vec::with_capacity(subtree_ids.len());
        for old_id in &subtree_ids {
            if let Some(orig) = self.node_by_id(*old_id) {
                let mut copy = orig.clone();
                copy.id = id_map[old_id];
                let base = &orig.name;
                let mut unique = base.clone();
                if used_names.contains(&unique) {
                    let mut idx = 2u32;
                    loop {
                        let candidate = format!("{base}_{idx}");
                        if !used_names.contains(&candidate) {
                            unique = candidate;
                            break;
                        }
                        idx += 1;
                    }
                }
                used_names.insert(unique.clone());
                copy.name = unique;
                if *old_id != id {
                    copy.parent_id = orig.parent_id.and_then(|p| id_map.get(&p).copied());
                }
                clones.push(copy);
            }
        }

        let new_root_id = id_map[&id];
        self.nodes.extend(clones);
        self.ensure_hierarchy_roots();
        Some(new_root_id)
    }

    pub fn group_nodes(&mut self, ids: &[u32]) -> Option<u32> {
        let env_id = self.ensure_hierarchy_roots();
        let mut valid_ids: Vec<u32> = Vec::new();
        for &id in ids {
            if valid_ids.contains(&id) {
                continue;
            }
            if let Some(node) = self.node_by_id(id) {
                if node.kind != NodeKind::Environment && !self.is_effectively_locked(id) {
                    valid_ids.push(id);
                }
            }
        }
        if valid_ids.is_empty() {
            return None;
        }

        let valid_set: HashSet<u32> = valid_ids.iter().copied().collect();
        let top_ids: Vec<u32> = valid_ids
            .into_iter()
            .filter(|&id| {
                let mut cur = self.node_by_id(id).and_then(|n| n.parent_id);
                let mut steps = 0usize;
                while let Some(pid) = cur {
                    if steps > self.nodes.len() {
                        break;
                    }
                    steps += 1;
                    if valid_set.contains(&pid) {
                        return false;
                    }
                    cur = self.node_by_id(pid).and_then(|n| n.parent_id);
                }
                true
            })
            .collect();

        if top_ids.is_empty() {
            return None;
        }

        let mut centroid = [0.0f32; 3];
        let count = top_ids.len() as f32;
        let mut child_worlds: Vec<(u32, Transform3DProps, bool)> = Vec::with_capacity(top_ids.len());
        for &id in &top_ids {
            let wt = self.world_transform(id);
            let is_3d = self.node_by_id(id).is_some_and(|n| n.kind.is_3d());
            centroid[0] += wt.position[0];
            centroid[1] += wt.position[1];
            centroid[2] += wt.position[2];
            child_worlds.push((id, wt, is_3d));
        }
        centroid[0] /= count;
        centroid[1] /= count;
        centroid[2] /= count;

        let target_parent = self
            .node_by_id(top_ids[0])
            .and_then(|n| n.parent_id)
            .filter(|pid| self.node_by_id(*pid).is_some())
            .or(Some(env_id));

        let group_world = Transform3DProps {
            position: centroid,
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            uniform_scale: false,
            runtime_rotation_quat: None,
        };
        let parent_world = self.parent_world_transform(target_parent);

        let group_id = self.alloc_id();
        let group_name = self.unique_name("Group");
        let mut group_node = SceneNode::new(group_id, target_parent, NodeKind::Node3D, group_name);
        group_node.transform = world_to_local_transform(&group_world, &parent_world);
        self.nodes.push(group_node);

        for (id, wt, is_3d) in child_worlds {
            if let Some(node) = self.node_by_id_mut(id) {
                node.parent_id = Some(group_id);
                if is_3d {
                    node.transform = world_to_local_transform(&wt, &group_world);
                }
            }
        }

        self.ensure_hierarchy_roots();
        self.select_node(Some(group_id));
        Some(group_id)
    }

    pub fn ungroup_node(&mut self, group_id: u32) -> bool {
        let Some(group_node) = self.node_by_id(group_id) else {
            return false;
        };
        if group_node.kind == NodeKind::Environment {
            return false;
        }
        let child_ids = self.children_of(Some(group_id));
        if child_ids.is_empty() {
            return false;
        }
        let group_parent = group_node.parent_id;
        let remove_group = group_node.kind == NodeKind::Node3D;
        let parent_world = self.parent_world_transform(group_parent);
        let child_worlds: Vec<(u32, Transform3DProps, bool)> = child_ids
            .iter()
            .map(|&cid| {
                let wt = self.world_transform(cid);
                let is_3d = self.node_by_id(cid).is_some_and(|n| n.kind.is_3d());
                (cid, wt, is_3d)
            })
            .collect();

        for (cid, wt, is_3d) in child_worlds {
            if let Some(child) = self.node_by_id_mut(cid) {
                child.parent_id = group_parent;
                if is_3d {
                    child.transform = world_to_local_transform(&wt, &parent_world);
                }
            }
        }

        if remove_group {
            self.nodes.retain(|n| n.id != group_id);
        }

        self.ensure_hierarchy_roots();
        if child_ids.len() == 1 {
            self.select_node(Some(child_ids[0]));
        } else {
            self.selected_id = child_ids.first().copied();
            self.selected_ids = child_ids;
        }
        true
    }

    pub fn extract_prefab_subtree(&self, root_id: u32) -> Option<PrefabSubtree> {
        let root = self.node_by_id(root_id)?;
        if root.kind == NodeKind::Environment {
            return None;
        }
        let mut subtree_ids = vec![root_id];
        let mut cursor = 0;
        while cursor < subtree_ids.len() {
            let pid = subtree_ids[cursor];
            cursor += 1;
            for n in &self.nodes {
                if n.parent_id == Some(pid) && !subtree_ids.contains(&n.id) {
                    subtree_ids.push(n.id);
                }
            }
        }
        let mut nodes = Vec::with_capacity(subtree_ids.len());
        for old_id in subtree_ids {
            if let Some(orig) = self.node_by_id(old_id) {
                let mut copy = orig.clone();
                if old_id == root_id {
                    copy.parent_id = None;
                }
                nodes.push(copy);
            }
        }
        Some(PrefabSubtree { root_id, nodes })
    }

    pub fn insert_prefab_subtree(
        &mut self,
        subtree: PrefabSubtree,
        selected_id: Option<u32>,
        prefab_source: Option<String>,
    ) -> Option<u32> {
        if subtree.nodes.is_empty() {
            return None;
        }
        let env_id = self.ensure_hierarchy_roots();
        let root_orig = subtree
            .nodes
            .iter()
            .find(|n| n.id == subtree.root_id)
            .unwrap_or(&subtree.nodes[0]);
        let root_old_id = root_orig.id;
        let root_parent = selected_id
            .filter(|pid| self.node_by_id(*pid).is_some())
            .or(Some(env_id));

        let mut id_map = HashMap::new();
        for n in &subtree.nodes {
            id_map.insert(n.id, self.alloc_id());
        }
        let mut used_names: HashSet<String> = self.nodes.iter().map(|n| n.name.clone()).collect();
        let mut instantiated = Vec::with_capacity(subtree.nodes.len());
        for orig in subtree.nodes {
            let mut copy = orig.clone();
            copy.id = id_map[&orig.id];
            let base = orig.name.clone();
            let mut unique = base.clone();
            if used_names.contains(&unique) {
                let mut idx = 2u32;
                loop {
                    let candidate = format!("{base}_{idx}");
                    if !used_names.contains(&candidate) {
                        unique = candidate;
                        break;
                    }
                    idx += 1;
                }
            }
            used_names.insert(unique.clone());
            copy.name = unique;
            if orig.id == root_old_id {
                copy.parent_id = root_parent;
                if prefab_source.is_some() {
                    copy.prefab_source = prefab_source.clone();
                }
            } else {
                copy.parent_id = orig
                    .parent_id
                    .and_then(|p| id_map.get(&p).copied())
                    .or_else(|| id_map.get(&root_old_id).copied());
            }
            instantiated.push(copy);
        }

        let new_root_id = id_map[&root_old_id];
        self.nodes.extend(instantiated);
        self.ensure_hierarchy_roots();
        Some(new_root_id)
    }

    pub fn insert_prefab(&mut self, mut node: SceneNode, selected_id: Option<u32>) -> u32 {
        let env_id = self.ensure_hierarchy_roots();
        let id = self.alloc_id();
        node.id = id;
        node.name = self.unique_name(&node.name);
        node.parent_id = selected_id
            .filter(|pid| self.node_by_id(*pid).is_some())
            .or(Some(env_id));
        self.nodes.push(node);
        self.ensure_hierarchy_roots();
        id
    }

    pub fn node_by_id(&self, id: u32) -> Option<&SceneNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_by_id_mut(&mut self, id: u32) -> Option<&mut SceneNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn children_of(&self, parent_id: Option<u32>) -> Vec<u32> {
        self.nodes
            .iter()
            .filter(|n| n.parent_id == parent_id)
            .map(|n| n.id)
            .collect()
    }

    pub fn world_matrix(&self, node_id: u32) -> Mat4 {
        let mut chain = [Mat4::IDENTITY; 128];
        let mut chain_len = 0usize;
        let mut cur = Some(node_id);
        let mut guard = 0usize;
        while let Some(nid) = cur {
            if guard >= 128 {
                break;
            }
            guard += 1;
            let Some(node) = self.node_by_id(nid) else {
                break;
            };
            if node.kind != NodeKind::Environment {
                let local_mat = if node.kind == NodeKind::Bone3D {
                    if let Some(rest_m) = node.bone.rest_local_matrix {
                        let t = &node.transform;
                        let bp = node.bone.bind_position;
                        let br = node.bone.bind_rotation_deg;
                        let bs = node.bone.bind_scale;
                        let at_rest = t.runtime_rotation_quat.is_none()
                            && (t.position[0] - bp[0]).abs() < 1e-5
                            && (t.position[1] - bp[1]).abs() < 1e-5
                            && (t.position[2] - bp[2]).abs() < 1e-5
                            && (t.rotation_deg[0] - br[0]).abs() < 1e-4
                            && (t.rotation_deg[1] - br[1]).abs() < 1e-4
                            && (t.rotation_deg[2] - br[2]).abs() < 1e-4
                            && (t.scale[0] - bs[0]).abs() < 1e-5
                            && (t.scale[1] - bs[1]).abs() < 1e-5
                            && (t.scale[2] - bs[2]).abs() < 1e-5;
                        if at_rest {
                            Mat4::from_cols_array(&rest_m)
                        } else {
                            local_transform_matrix(t)
                        }
                    } else {
                        local_transform_matrix(&node.transform)
                    }
                } else {
                    local_transform_matrix(&node.transform)
                };
                chain[chain_len] = local_mat;
                chain_len += 1;
            }
            cur = node.parent_id;
        }
        let mut mat = Mat4::IDENTITY;
        for i in (0..chain_len).rev() {
            mat *= chain[i];
        }
        mat
    }

    pub fn world_transform(&self, node_id: u32) -> Transform3DProps {
        let Some(node) = self.node_by_id(node_id) else {
            return Transform3DProps::default();
        };
        if node.kind == NodeKind::Environment {
            return Transform3DProps::default();
        }
        let has_non_env_parent = node
            .parent_id
            .and_then(|pid| self.node_by_id(pid))
            .is_some_and(|p| p.kind != NodeKind::Environment);
        if !has_non_env_parent
            && (node.kind != NodeKind::Bone3D || node.bone.rest_local_matrix.is_none())
        {
            return node.transform.clone();
        }
        decompose_world_matrix(self.world_matrix(node_id))
    }

    pub fn descendant_mesh_ids(&self, root_id: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut stack = vec![root_id];
        let mut guard = 0usize;
        while let Some(cur) = stack.pop() {
            if guard >= 1024 {
                break;
            }
            guard += 1;
            if let Some(node) = self.node_by_id(cur) {
                if node.kind.is_3d_mesh() && self.is_effectively_visible(cur) {
                    out.push(cur);
                }
            }
            for child in &self.nodes {
                if child.parent_id == Some(cur) {
                    stack.push(child.id);
                }
            }
        }
        out
    }

    pub fn is_effectively_visible(&self, node_id: u32) -> bool {
        let mut current = Some(node_id);
        let mut steps = 0usize;
        while let Some(id) = current {
            if steps > self.nodes.len() {
                return false;
            }
            steps += 1;
            let Some(node) = self.node_by_id(id) else {
                return false;
            };
            if !node.visible {
                return false;
            }
            current = node.parent_id;
        }
        true
    }

    pub fn is_effectively_locked(&self, id: u32) -> bool {
        let mut current = Some(id);
        let mut steps = 0usize;
        while let Some(cur_id) = current {
            if steps > self.nodes.len() {
                return false;
            }
            steps += 1;
            let Some(node) = self.node_by_id(cur_id) else {
                return false;
            };
            if node.locked {
                return true;
            }
            current = node.parent_id;
        }
        false
    }

    pub fn collect_effectively_locked_ids(&self, out: &mut std::collections::HashSet<u64>) {
        out.clear();
        if !self.nodes.iter().any(|n| n.locked) {
            return;
        }
        let n = self.nodes.len();
        let mut idx_by_id = std::collections::HashMap::with_capacity(n);
        for (i, node) in self.nodes.iter().enumerate() {
            idx_by_id.insert(node.id, i);
        }
        let mut state = vec![0u8; n];
        let mut path = Vec::with_capacity(16);
        for start in 0..n {
            if state[start] != 0 {
                continue;
            }
            path.clear();
            let mut cur = Some(start);
            let mut is_locked = false;
            while let Some(i) = cur {
                match state[i] {
                    3 => {
                        is_locked = true;
                        break;
                    }
                    2 | 1 => {
                        break;
                    }
                    _ => {}
                }
                state[i] = 1;
                path.push(i);
                let node = &self.nodes[i];
                if node.locked {
                    is_locked = true;
                    break;
                }
                cur = node.parent_id.and_then(|pid| idx_by_id.get(&pid).copied());
            }
            let resolved = if is_locked { 3u8 } else { 2u8 };
            for &i in &path {
                state[i] = resolved;
            }
        }
        for (i, &s) in state.iter().enumerate() {
            if s == 3 {
                out.insert(self.nodes[i].id as u64);
            }
        }
    }

    pub fn active_camera_3d(&self) -> Option<&SceneNode> {
        self.nodes
            .iter()
            .find(|n| {
                self.is_effectively_visible(n.id)
                    && n.kind == NodeKind::Camera
                    && n.camera.is_active
            })
            .or_else(|| {
                self.nodes
                    .iter()
                    .find(|n| self.is_effectively_visible(n.id) && n.kind == NodeKind::Camera)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabSubtree {
    pub root_id: u32,
    pub nodes: Vec<SceneNode>,
}

fn scene_content_eq(a: &SceneDocument, b: &SceneDocument) -> bool {
    a.name == b.name
        && a.next_node_id == b.next_node_id
        && a.main_script == b.main_script
        && a.environment == b.environment
        && a.post_process == b.post_process
        && a.nodes == b.nodes
        && a.occupied_anim_ids == b.occupied_anim_ids
}

#[derive(Clone, Debug, Default)]
pub struct SceneDelta {
    pub added_nodes: Vec<SceneNode>,
    pub removed_nodes: Vec<SceneNode>,
    pub modified_nodes: Vec<(SceneNode, SceneNode)>,
    pub node_order: Option<(Vec<u32>, Vec<u32>)>,
    pub name: Option<(String, String)>,
    pub next_node_id: Option<(u32, u32)>,
    pub main_script: Option<(String, String)>,
    pub environment: Option<(EnvironmentSettings, EnvironmentSettings)>,
    pub post_process: Option<(PostProcessSettings, PostProcessSettings)>,
    pub occupied_anim_ids: Option<(HashSet<String>, HashSet<String>)>,
    pub selected_id: Option<(Option<u32>, Option<u32>)>,
    pub selected_ids: Option<(Vec<u32>, Vec<u32>)>,
}

impl SceneDelta {
    pub fn diff(before: &SceneDocument, after: &SceneDocument) -> Self {
        let before_map: HashMap<u32, &SceneNode> =
            before.nodes.iter().map(|n| (n.id, n)).collect();
        let after_map: HashMap<u32, &SceneNode> =
            after.nodes.iter().map(|n| (n.id, n)).collect();

        let mut removed_nodes = Vec::new();
        for n in &before.nodes {
            if !after_map.contains_key(&n.id) {
                removed_nodes.push(n.clone());
            }
        }

        let mut added_nodes = Vec::new();
        let mut modified_nodes = Vec::new();
        for a in &after.nodes {
            match before_map.get(&a.id) {
                None => added_nodes.push(a.clone()),
                Some(b) => {
                    if *b != a {
                        modified_nodes.push(((*b).clone(), a.clone()));
                    }
                }
            }
        }

        let order_changed = before.nodes.len() != after.nodes.len()
            || before
                .nodes
                .iter()
                .zip(after.nodes.iter())
                .any(|(b, a)| b.id != a.id);
        let node_order = if order_changed {
            Some((
                before.nodes.iter().map(|n| n.id).collect(),
                after.nodes.iter().map(|n| n.id).collect(),
            ))
        } else {
            None
        };

        Self {
            added_nodes,
            removed_nodes,
            modified_nodes,
            node_order,
            name: (before.name != after.name)
                .then(|| (before.name.clone(), after.name.clone())),
            next_node_id: (before.next_node_id != after.next_node_id)
                .then_some((before.next_node_id, after.next_node_id)),
            main_script: (before.main_script != after.main_script)
                .then(|| (before.main_script.clone(), after.main_script.clone())),
            environment: (before.environment != after.environment)
                .then(|| (before.environment.clone(), after.environment.clone())),
            post_process: (before.post_process != after.post_process)
                .then(|| (before.post_process.clone(), after.post_process.clone())),
            occupied_anim_ids: (before.occupied_anim_ids != after.occupied_anim_ids)
                .then(|| (before.occupied_anim_ids.clone(), after.occupied_anim_ids.clone())),
            selected_id: (before.selected_id != after.selected_id)
                .then_some((before.selected_id, after.selected_id)),
            selected_ids: (before.selected_ids != after.selected_ids)
                .then(|| (before.selected_ids.clone(), after.selected_ids.clone())),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.added_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.modified_nodes.is_empty()
            && self.node_order.is_none()
            && self.name.is_none()
            && self.next_node_id.is_none()
            && self.main_script.is_none()
            && self.environment.is_none()
            && self.post_process.is_none()
            && self.occupied_anim_ids.is_none()
            && self.selected_id.is_none()
            && self.selected_ids.is_none()
    }

    pub fn apply_forward(&self, before: &SceneDocument) -> SceneDocument {
        let mut doc = before.clone();
        if let Some((_, ref after)) = self.name {
            doc.name = after.clone();
        }
        if let Some((_, after)) = self.next_node_id {
            doc.next_node_id = after;
        }
        if let Some((_, ref after)) = self.main_script {
            doc.main_script = after.clone();
        }
        if let Some((_, ref after)) = self.environment {
            doc.environment = after.clone();
        }
        if let Some((_, ref after)) = self.post_process {
            doc.post_process = after.clone();
        }
        if let Some((_, ref after)) = self.occupied_anim_ids {
            doc.occupied_anim_ids = after.clone();
        }
        if let Some((_, after)) = self.selected_id {
            doc.selected_id = after;
        }
        if let Some((_, ref after)) = self.selected_ids {
            doc.selected_ids = after.clone();
        }

        if self.removed_nodes.is_empty()
            && self.added_nodes.is_empty()
            && self.node_order.is_none()
        {
            if !self.modified_nodes.is_empty() {
                if self.modified_nodes.len() <= 8 {
                    for (_, after_node) in &self.modified_nodes {
                        if let Some(slot) = doc.nodes.iter_mut().find(|n| n.id == after_node.id) {
                            *slot = after_node.clone();
                        }
                    }
                } else {
                    let mod_map: HashMap<u32, &SceneNode> = self
                        .modified_nodes
                        .iter()
                        .map(|(_, a)| (a.id, a))
                        .collect();
                    for slot in &mut doc.nodes {
                        if let Some(after_node) = mod_map.get(&slot.id) {
                            *slot = (*after_node).clone();
                        }
                    }
                }
            }
            return doc;
        }

        let mut node_map: HashMap<u32, SceneNode> =
            doc.nodes.drain(..).map(|n| (n.id, n)).collect();
        for removed in &self.removed_nodes {
            node_map.remove(&removed.id);
        }
        for (_, after_node) in &self.modified_nodes {
            node_map.insert(after_node.id, after_node.clone());
        }
        for added in &self.added_nodes {
            node_map.insert(added.id, added.clone());
        }
        if let Some((_, ref after_order)) = self.node_order {
            doc.nodes.reserve(after_order.len());
            for id in after_order {
                if let Some(node) = node_map.remove(id) {
                    doc.nodes.push(node);
                }
            }
        }
        for (_, leftover) in node_map {
            doc.nodes.push(leftover);
        }
        doc
    }

    pub fn apply_backward(&self, after: &SceneDocument) -> SceneDocument {
        let mut doc = after.clone();
        if let Some((ref before, _)) = self.name {
            doc.name = before.clone();
        }
        if let Some((before, _)) = self.next_node_id {
            doc.next_node_id = before;
        }
        if let Some((ref before, _)) = self.main_script {
            doc.main_script = before.clone();
        }
        if let Some((ref before, _)) = self.environment {
            doc.environment = before.clone();
        }
        if let Some((ref before, _)) = self.post_process {
            doc.post_process = before.clone();
        }
        if let Some((ref before, _)) = self.occupied_anim_ids {
            doc.occupied_anim_ids = before.clone();
        }
        if let Some((before, _)) = self.selected_id {
            doc.selected_id = before;
        }
        if let Some((ref before, _)) = self.selected_ids {
            doc.selected_ids = before.clone();
        }

        if self.removed_nodes.is_empty()
            && self.added_nodes.is_empty()
            && self.node_order.is_none()
        {
            if !self.modified_nodes.is_empty() {
                if self.modified_nodes.len() <= 8 {
                    for (before_node, _) in &self.modified_nodes {
                        if let Some(slot) = doc.nodes.iter_mut().find(|n| n.id == before_node.id) {
                            *slot = before_node.clone();
                        }
                    }
                } else {
                    let mod_map: HashMap<u32, &SceneNode> = self
                        .modified_nodes
                        .iter()
                        .map(|(b, _)| (b.id, b))
                        .collect();
                    for slot in &mut doc.nodes {
                        if let Some(before_node) = mod_map.get(&slot.id) {
                            *slot = (*before_node).clone();
                        }
                    }
                }
            }
            return doc;
        }

        let mut node_map: HashMap<u32, SceneNode> =
            doc.nodes.drain(..).map(|n| (n.id, n)).collect();
        for added in &self.added_nodes {
            node_map.remove(&added.id);
        }
        for (before_node, _) in &self.modified_nodes {
            node_map.insert(before_node.id, before_node.clone());
        }
        for removed in &self.removed_nodes {
            node_map.insert(removed.id, removed.clone());
        }
        if let Some((ref before_order, _)) = self.node_order {
            doc.nodes.reserve(before_order.len());
            for id in before_order {
                if let Some(node) = node_map.remove(id) {
                    doc.nodes.push(node);
                }
            }
        }
        for (_, leftover) in node_map {
            doc.nodes.push(leftover);
        }
        doc
    }
}

#[derive(Clone, Debug)]
pub struct UndoStack {
    undo: Vec<SceneDelta>,
    redo: Vec<SceneDelta>,
    tip: Option<SceneDocument>,
    undo_revisions: Vec<u64>,
    redo_revisions: Vec<u64>,
    pub max_steps: usize,
    pub saved_revision: u64,
    pub current_revision: u64,
    next_revision: u64,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::with_max_steps(MAX_UNDO_STEPS)
    }
}

impl UndoStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_max_steps(max_steps: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            tip: None,
            undo_revisions: Vec::new(),
            redo_revisions: Vec::new(),
            max_steps: max_steps.max(1),
            saved_revision: 0,
            current_revision: 0,
            next_revision: 0,
        }
    }

    pub fn trim_to(&mut self, max_steps: usize) {
        let keep = max_steps.max(1);
        if self.undo.len() > keep {
            let overflow = self.undo.len() - keep;
            self.undo.drain(0..overflow);
            self.undo_revisions.drain(0..overflow);
            if let Some(first) = self.undo.first_mut() {
                *first = SceneDelta::default();
            }
        }
        if self.redo.len() > keep {
            let overflow = self.redo.len() - keep;
            self.redo.drain(0..overflow);
            self.redo_revisions.drain(0..overflow);
        }
    }

    pub fn set_max_steps(&mut self, max_steps: usize) {
        self.max_steps = max_steps.max(1);
        if self.undo.len() > self.max_steps {
            let overflow = self.undo.len() - self.max_steps;
            self.undo.drain(0..overflow);
            self.undo_revisions.drain(0..overflow);
            if let Some(first) = self.undo.first_mut() {
                *first = SceneDelta::default();
            }
        }
        if self.redo.len() > self.max_steps {
            let overflow = self.redo.len() - self.max_steps;
            self.redo.drain(0..overflow);
            self.redo_revisions.drain(0..overflow);
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.current_revision;
    }

    pub fn is_dirty(&self) -> bool {
        self.current_revision != self.saved_revision
    }

    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    pub fn push(&mut self, snapshot: SceneDocument) {
        if self
            .tip
            .as_ref()
            .is_some_and(|last| scene_content_eq(last, &snapshot))
        {
            return;
        }
        let delta = match self.tip.as_ref() {
            Some(prev_tip) => SceneDelta::diff(prev_tip, &snapshot),
            None => SceneDelta::default(),
        };
        self.undo.push(delta);
        self.tip = Some(snapshot);
        self.undo_revisions.push(self.current_revision);
        self.next_revision += 1;
        self.current_revision = self.next_revision;
        let limit = self.max_steps.max(1);
        if self.undo.len() > limit {
            let overflow = self.undo.len() - limit;
            self.undo.drain(0..overflow);
            self.undo_revisions.drain(0..overflow);
            if let Some(first) = self.undo.first_mut() {
                *first = SceneDelta::default();
            }
        }
        self.redo.clear();
        self.redo_revisions.clear();
    }

    pub fn undo(&mut self, current: SceneDocument) -> Option<SceneDocument> {
        let delta = self.undo.pop()?;
        let prev = self.tip.take()?;
        let prev_rev = self.undo_revisions.pop().unwrap_or(0);
        if !self.undo.is_empty() {
            self.tip = Some(delta.apply_backward(&prev));
        }
        let redo_delta = SceneDelta::diff(&prev, &current);
        self.redo.push(redo_delta);
        self.redo_revisions.push(self.current_revision);
        self.current_revision = prev_rev;
        let limit = self.max_steps.max(1);
        if self.redo.len() > limit {
            self.redo.remove(0);
            self.redo_revisions.remove(0);
        }
        Some(prev)
    }

    pub fn redo(&mut self, current: SceneDocument) -> Option<SceneDocument> {
        let redo_delta = self.redo.pop()?;
        let next_rev = self.redo_revisions.pop().unwrap_or(self.current_revision);
        let next = redo_delta.apply_forward(&current);
        let undo_delta = match self.tip.as_ref() {
            Some(prev_tip) => SceneDelta::diff(prev_tip, &current),
            None => SceneDelta::default(),
        };
        self.undo.push(undo_delta);
        self.tip = Some(current);
        self.undo_revisions.push(self.current_revision);
        self.current_revision = next_rev;
        let limit = self.max_steps.max(1);
        if self.undo.len() > limit {
            self.undo.remove(0);
            self.undo_revisions.remove(0);
            if let Some(first) = self.undo.first_mut() {
                *first = SceneDelta::default();
            }
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.tip = None;
        self.undo_revisions.clear();
        self.redo_revisions.clear();
        self.saved_revision = 0;
        self.current_revision = 0;
        self.next_revision = 0;
    }
}

pub const PROJECT_MANIFEST_FILE: &str = "project.bbe";
pub const PROJECT_MANIFEST_FORMAT: &str = "bbe-project";
pub const PROJECT_MANIFEST_VERSION: u32 = 1;

fn default_manifest_format() -> String {
    PROJECT_MANIFEST_FORMAT.to_string()
}

fn default_manifest_version() -> u32 {
    PROJECT_MANIFEST_VERSION
}

fn default_manifest_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn default_manifest_dimension() -> String {
    "3D".to_string()
}

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectManifest {
    #[serde(default = "default_manifest_format")]
    pub format: String,
    #[serde(default = "default_manifest_version")]
    pub format_version: u32,
    #[serde(default = "default_manifest_app_version")]
    pub app_version: String,
    pub name: String,
    #[serde(default = "default_manifest_dimension")]
    pub dimension: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub favorite: bool,
}

impl Default for ProjectManifest {
    fn default() -> Self {
        let now = now_unix_secs();
        Self {
            format: default_manifest_format(),
            format_version: default_manifest_version(),
            app_version: default_manifest_app_version(),
            name: "Untitled".to_string(),
            dimension: default_manifest_dimension(),
            created_at: now,
            updated_at: now,
            favorite: false,
        }
    }
}

impl ProjectManifest {
    pub fn is_valid(&self) -> bool {
        self.format == PROJECT_MANIFEST_FORMAT
            && self.format_version >= 1
            && !self.name.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEntry {
    pub dir_name: String,
    pub manifest: ProjectManifest,
    pub scene_count: usize,
    pub primary_scene: String,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum ProjectSortMode {
    #[default]
    LastModified,
    Name,
    Created,
}

impl ProjectSortMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::LastModified => "Last Modified",
            Self::Name => "Name",
            Self::Created => "Created",
        }
    }
}

#[derive(Clone, Debug)]
pub struct StorageManager {
    storage_root: PathBuf,
}

impl StorageManager {
    pub fn new(storage_root: PathBuf) -> Self {
        Self { storage_root }
    }

    pub fn root(&self) -> &Path {
        &self.storage_root
    }

    pub fn set_root(&mut self, root: PathBuf) {
        self.storage_root = root;
    }

    fn sanitize_name(raw: &str) -> String {
        let cleaned: String = raw
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
            .collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            "Untitled".to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn projects_dir(&self) -> PathBuf {
        self.storage_root.join("projects")
    }

    pub fn default_projects_dir(&self) -> PathBuf {
        self.projects_dir()
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.storage_root.join("templates")
    }

    pub fn exports_dir(&self, project: &str) -> PathBuf {
        self.project_dir(project).join("exports")
    }

    fn project_locations_path(&self) -> PathBuf {
        self.storage_root.join("project_locations.json")
    }

    fn load_project_locations(&self) -> std::collections::BTreeMap<String, String> {
        fs::read_to_string(self.project_locations_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_project_locations(&self, map: &std::collections::BTreeMap<String, String>) {
        if let Ok(json) = serde_json::to_string_pretty(map) {
            let _ = Self::write_atomic(&self.project_locations_path(), &json);
        }
    }

    pub fn project_dir(&self, project: &str) -> PathBuf {
        let safe = Self::sanitize_name(project);
        let locs = self.load_project_locations();
        if let Some(custom) = locs.get(&safe).or_else(|| locs.get(project)) {
            let p = PathBuf::from(custom);
            if !custom.trim().is_empty() {
                return p;
            }
        }
        self.projects_dir().join(safe)
    }

    pub fn validate_new_project_name(
        &self,
        raw_name: &str,
        custom_parent_dir: Option<&Path>,
    ) -> Result<String, String> {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return Err("Project name cannot be empty.".to_string());
        }
        if trimmed.contains("..")
            || trimmed.starts_with('.')
            || trimmed.ends_with('.')
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
        {
            return Err(
                "Invalid name: use letters, numbers, spaces, '-' or '_' only.".to_string(),
            );
        }
        let lower = trimmed.to_ascii_lowercase();
        let existing = self.list_projects();
        if existing.iter().any(|p| p.to_ascii_lowercase() == lower) {
            return Err(format!("A project named '{trimmed}' already exists."));
        }
        let parent = custom_parent_dir
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.projects_dir());
        let candidate = parent.join(trimmed);
        if candidate.exists() {
            return Err(format!(
                "Directory '{}' already exists in target location.",
                trimmed
            ));
        }
        Ok(trimmed.to_string())
    }

    fn scenes_dir(&self, project: &str) -> PathBuf {
        self.project_dir(project).join("scenes")
    }

    fn prefabs_dir(&self, project: &str) -> PathBuf {
        self.project_dir(project).join("prefabs")
    }

    pub fn animations_dir(&self, project: &str) -> PathBuf {
        self.project_dir(project).join("assets").join("animations")
    }

    fn is_excluded_project_dir(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        name.starts_with('.') || lower == "crashes" || lower == "trash"
    }

    fn load_manifest_from_dir(dir: &Path) -> Option<ProjectManifest> {
        let raw = fs::read_to_string(dir.join(PROJECT_MANIFEST_FILE)).ok()?;
        let manifest: ProjectManifest = serde_json::from_str(&raw).ok()?;
        if manifest.is_valid() {
            Some(manifest)
        } else {
            None
        }
    }

    fn write_manifest_to_dir(dir: &Path, manifest: &ProjectManifest) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
        Self::write_atomic(&dir.join(PROJECT_MANIFEST_FILE), &json)
    }

    fn dir_mtime_secs(dir: &Path) -> u64 {
        fs::metadata(dir)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or_else(now_unix_secs)
    }

    fn dir_has_scene_files(dir: &Path) -> bool {
        let scenes_path = dir.join("scenes");
        let Ok(entries) = fs::read_dir(scenes_path) else {
            return false;
        };
        entries.flatten().any(|e| {
            let p = e.path();
            p.is_file()
                && matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("json") | Some("scene")
                )
        })
    }

    fn try_migrate_legacy_project(&self, dir: &Path, dir_name: &str) -> Option<ProjectManifest> {
        let raw_settings = fs::read_to_string(dir.join("project.json")).ok()?;
        let settings: ProjectSettings = serde_json::from_str(&raw_settings).ok()?;
        if !Self::dir_has_scene_files(dir) {
            return None;
        }
        let mtime = Self::dir_mtime_secs(dir);
        let display_name = if settings.app_name.trim().is_empty() {
            dir_name.to_string()
        } else {
            settings.app_name
        };
        let dimension = if self.project_is_2d(dir_name) {
            "2D".to_string()
        } else {
            "3D".to_string()
        };
        let manifest = ProjectManifest {
            format: PROJECT_MANIFEST_FORMAT.to_string(),
            format_version: PROJECT_MANIFEST_VERSION,
            app_version: default_manifest_app_version(),
            name: display_name,
            dimension,
            created_at: mtime,
            updated_at: mtime,
            favorite: false,
        };
        if Self::write_manifest_to_dir(dir, &manifest).is_ok() {
            Some(manifest)
        } else {
            None
        }
    }

    pub fn list_project_entries(&self) -> Vec<ProjectEntry> {
        let dir = self.projects_dir();
        let mut results = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Ok(dir_name) = entry.file_name().into_string() else {
                continue;
            };
            if Self::is_excluded_project_dir(&dir_name) {
                continue;
            }
            let path = entry.path();
            let manifest = match Self::load_manifest_from_dir(&path) {
                Some(m) => m,
                None => match self.try_migrate_legacy_project(&path, &dir_name) {
                    Some(m) => m,
                    None => continue,
                },
            };
            let scenes = self.list_scenes(&dir_name);
            let scene_count = scenes.len().max(1);
            let preferred = if scenes.iter().any(|s| s == "Main") {
                "Main".to_string()
            } else {
                scenes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Main".to_string())
            };
            let primary_scene = format!("{}.scene", preferred.to_ascii_lowercase());
            results.push(ProjectEntry {
                dir_name,
                manifest,
                scene_count,
                primary_scene,
            });
        }
        }
        for (proj_name, custom_path_str) in self.load_project_locations() {
            if results.iter().any(|r| r.dir_name == proj_name) {
                continue;
            }
            let path = PathBuf::from(&custom_path_str);
            if !path.is_dir() {
                continue;
            }
            let manifest = match Self::load_manifest_from_dir(&path) {
                Some(m) => m,
                None => match self.try_migrate_legacy_project(&path, &proj_name) {
                    Some(m) => m,
                    None => continue,
                },
            };
            let scenes = self.list_scenes(&proj_name);
            let scene_count = scenes.len().max(1);
            let preferred = if scenes.iter().any(|s| s == "Main") {
                "Main".to_string()
            } else {
                scenes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Main".to_string())
            };
            let primary_scene = format!("{}.scene", preferred.to_ascii_lowercase());
            results.push(ProjectEntry {
                dir_name: proj_name,
                manifest,
                scene_count,
                primary_scene,
            });
        }
        results.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
        results
    }

    pub fn list_projects(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .list_project_entries()
            .into_iter()
            .map(|e| e.dir_name)
            .collect();
        names.sort();
        names
    }

    pub fn set_project_favorite(&self, project: &str, fav: bool) -> bool {
        let dir = self.project_dir(project);
        let Some(mut manifest) = Self::load_manifest_from_dir(&dir) else {
            return false;
        };
        manifest.favorite = fav;
        Self::write_manifest_to_dir(&dir, &manifest).is_ok()
    }

    pub fn touch_project_updated(&self, project: &str) {
        let dir = self.project_dir(project);
        if let Some(mut manifest) = Self::load_manifest_from_dir(&dir) {
            manifest.updated_at = now_unix_secs();
            let _ = Self::write_manifest_to_dir(&dir, &manifest);
        }
    }

    pub fn import_project_from_dir(
        &self,
        staging_dir: &Path,
        suggested_name: &str,
    ) -> Result<String, String> {
        if !staging_dir.is_dir() {
            return Err("Selected import path is not a directory.".to_string());
        }
        let now = now_unix_secs();
        let mut manifest = if let Some(existing) = Self::load_manifest_from_dir(staging_dir) {
            existing
        } else {
            let parsed_settings = fs::read_to_string(staging_dir.join("project.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<ProjectSettings>(&s).ok());
            let has_scenes = Self::dir_has_scene_files(staging_dir);
            let has_main_scene = staging_dir.join("main.scene").is_file();
            let has_main_script = staging_dir.join("scripts").join("main.bb").is_file();
            if parsed_settings.is_none() && !has_scenes && !has_main_scene && !has_main_script {
                return Err(
                    "Folder is not a valid BludosBitten project (missing project.bbe or valid project structure)."
                        .to_string(),
                );
            }
            let base_name = if !suggested_name.trim().is_empty() {
                suggested_name.trim().to_string()
            } else if let Some(ref s) = parsed_settings {
                if !s.app_name.trim().is_empty() {
                    s.app_name.clone()
                } else {
                    "ImportedProject".to_string()
                }
            } else {
                "ImportedProject".to_string()
            };
            ProjectManifest {
                format: PROJECT_MANIFEST_FORMAT.to_string(),
                format_version: PROJECT_MANIFEST_VERSION,
                app_version: default_manifest_app_version(),
                name: Self::sanitize_name(&base_name),
                dimension: "3D".to_string(),
                created_at: now,
                updated_at: now,
                favorite: false,
            }
        };

        let raw_target = if !suggested_name.trim().is_empty() {
            suggested_name
        } else {
            &manifest.name
        };
        let base_safe = Self::sanitize_name(raw_target);
        let projects_root = self.projects_dir();
        fs::create_dir_all(&projects_root).map_err(|e| e.to_string())?;
        let mut final_name = base_safe.clone();
        let mut idx = 2u32;
        while projects_root.join(&final_name).exists() {
            final_name = format!("{base_safe} {idx}");
            idx += 1;
        }
        let dst_dir = projects_root.join(&final_name);
        Self::copy_dir_recursive(staging_dir, &dst_dir)?;
        manifest.name = final_name.clone();
        manifest.updated_at = now;
        if self.project_is_2d(&final_name) {
            manifest.dimension = "2D".to_string();
        }
        Self::write_manifest_to_dir(&dst_dir, &manifest)?;
        Ok(final_name)
    }

    fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
        bbe_engine::write_atomic_bytes(path, content.as_bytes())
    }

    pub fn create_project(&self, name: &str, template: &str) -> Result<ProjectSettings, String> {
        self.create_project_with_options(name, template, None, true, true)
    }

    pub fn create_project_with_options(
        &self,
        name: &str,
        template: &str,
        custom_parent_dir: Option<&Path>,
        target_desktop: bool,
        target_android: bool,
    ) -> Result<ProjectSettings, String> {
        let safe_name = Self::sanitize_name(name);
        let default_parent = self.projects_dir();
        let chosen_parent = custom_parent_dir
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_parent.clone());
        let pdir = chosen_parent.join(&safe_name);
        if pdir.exists() {
            return Err(format!("Project '{safe_name}' already exists"));
        }
        if chosen_parent != default_parent {
            let mut locs = self.load_project_locations();
            locs.insert(safe_name.clone(), pdir.to_string_lossy().to_string());
            self.save_project_locations(&locs);
        }
        fs::create_dir_all(self.scenes_dir(&safe_name)).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.prefabs_dir(&safe_name)).map_err(|e| e.to_string())?;

        let pkg_slug: String = safe_name
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let settings = ProjectSettings {
            app_name: safe_name.clone(),
            package_id: format!(
                "com.bbe.{}",
                if pkg_slug.is_empty() { "game" } else { &pkg_slug }
            ),
            target_desktop,
            target_android,
            ..ProjectSettings::default()
        };
        self.save_project_settings(&safe_name, &settings)?;

        let doc = SceneDocument::from_template("Main", template);
        self.save_scene(&safe_name, "Main", &doc)?;

        let now = now_unix_secs();
        let is_2d = template.to_ascii_lowercase().contains("2d") || self.project_is_2d(&safe_name);
        let manifest = ProjectManifest {
            format: PROJECT_MANIFEST_FORMAT.to_string(),
            format_version: PROJECT_MANIFEST_VERSION,
            app_version: default_manifest_app_version(),
            name: safe_name.clone(),
            dimension: if is_2d { "2D".to_string() } else { "3D".to_string() },
            created_at: now,
            updated_at: now,
            favorite: false,
        };
        Self::write_manifest_to_dir(&pdir, &manifest)?;

        Ok(settings)
    }

    pub fn delete_project(&self, name: &str) -> Result<(), String> {
        let dir = self.project_dir(name);
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut locs = self.load_project_locations();
        if locs.remove(name).is_some() || locs.remove(&Self::sanitize_name(name)).is_some() {
            self.save_project_locations(&locs);
        }
        Ok(())
    }

    pub fn rename_project(&self, old_name: &str, new_name: &str) -> Result<String, String> {
        let safe_new = Self::sanitize_name(new_name);
        let old_dir = self.project_dir(old_name);
        let new_dir = self.project_dir(&safe_new);
        if !old_dir.exists() {
            return Err(format!("Project '{old_name}' not found"));
        }
        if old_dir == new_dir {
            return Ok(safe_new);
        }
        if new_dir.exists() {
            return Err(format!("Project '{safe_new}' already exists"));
        }
        fs::rename(&old_dir, &new_dir).map_err(|e| e.to_string())?;
        let mut settings = self.load_project_settings(&safe_new);
        settings.app_name = safe_new.clone();
        self.save_project_settings(&safe_new, &settings)?;
        let mut manifest = Self::load_manifest_from_dir(&new_dir).unwrap_or_default();
        manifest.name = safe_new.clone();
        manifest.updated_at = now_unix_secs();
        Self::write_manifest_to_dir(&new_dir, &manifest)?;
        Ok(safe_new)
    }

    pub fn duplicate_project(&self, name: &str) -> Result<String, String> {
        let src_dir = self.project_dir(name);
        if !src_dir.exists() {
            return Err(format!("Project '{name}' not found"));
        }
        let existing = self.list_projects();
        let mut candidate = format!("{name} Copy");
        let mut idx = 2u32;
        while existing.contains(&candidate) {
            candidate = format!("{name} Copy {idx}");
            idx += 1;
        }
        let dst_dir = self.project_dir(&candidate);
        Self::copy_dir_recursive(&src_dir, &dst_dir)?;
        let mut settings = self.load_project_settings(&candidate);
        settings.app_name = candidate.clone();
        self.save_project_settings(&candidate, &settings)?;
        let now = now_unix_secs();
        let mut manifest = Self::load_manifest_from_dir(&dst_dir).unwrap_or_default();
        manifest.name = candidate.clone();
        manifest.created_at = now;
        manifest.updated_at = now;
        manifest.favorite = false;
        Self::write_manifest_to_dir(&dst_dir, &manifest)?;
        Ok(candidate)
    }

    pub fn project_is_2d(&self, project: &str) -> bool {
        let scenes = self.list_scenes(project);
        let target = if scenes.iter().any(|s| s == "Main") {
            "Main"
        } else if let Some(first) = scenes.first() {
            first.as_str()
        } else {
            return false;
        };
        let Ok(doc) = self.load_scene(project, target) else {
            return false;
        };
        let has_2d = doc.nodes.iter().any(|n| n.kind.is_2d());
        let has_3d = doc.nodes.iter().any(|n| n.kind.is_3d_mesh());
        has_2d && !has_3d
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                Self::copy_dir_recursive(&src_path, &dst_path)?;
            } else {
                fs::copy(&src_path, &dst_path).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn load_project_settings(&self, project: &str) -> ProjectSettings {
        let path = self.project_dir(project).join("project.json");
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| ProjectSettings {
                app_name: Self::sanitize_name(project),
                ..ProjectSettings::default()
            })
    }

    pub fn save_project_settings(
        &self,
        project: &str,
        settings: &ProjectSettings,
    ) -> Result<(), String> {
        let dir = self.project_dir(project);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut sanitized = settings.clone();
        sanitized.sanitize_non_finite_floats();
        let json = serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?;
        Self::write_atomic(&dir.join("project.json"), &json)
    }

    pub fn list_scenes(&self, project: &str) -> Vec<String> {
        Self::list_json_stems(&self.scenes_dir(project))
    }

    pub fn save_scene(
        &self,
        project: &str,
        scene_name: &str,
        doc: &SceneDocument,
    ) -> Result<(), String> {
        let dir = self.scenes_dir(project);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe = Self::sanitize_name(scene_name);
        let mut sanitized = doc.clone();
        sanitized.sanitize_non_finite_floats();
        let json = serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?;
        Self::write_atomic(&dir.join(format!("{safe}.json")), &json)?;
        self.touch_project_updated(project);
        Ok(())
    }

    pub fn scene_path(&self, project: &str, scene_name: &str) -> PathBuf {
        let safe = Self::sanitize_name(scene_name);
        self.scenes_dir(project).join(format!("{safe}.json"))
    }

    pub fn load_scene(&self, project: &str, scene_name: &str) -> Result<SceneDocument, String> {
        let path = self.scene_path(project, scene_name);
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut doc_val: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if let Some(nodes) = doc_val.get_mut("nodes").and_then(|v| v.as_array_mut()) {
            nodes.retain(|n| {
                !matches!(
                    n.get("kind").and_then(|k| k.as_str()),
                    Some("ScreenGui" | "UiPanel" | "UiLabel" | "UiButton" | "UiProgressBar" | "UiJoystick" | "Terrain3D")
                )
            });
        }
        let mut doc: SceneDocument =
            serde_json::from_value(doc_val).map_err(|e| e.to_string())?;
        if doc.main_script.contains("fn on_once()")
            || doc.main_script.contains("fn on_repeat(dt: f32)")
        {
            let migrated = doc
                .main_script
                .replace("fn on_once()", "on once")
                .replace("fn on_repeat(dt: f32)", "on repeat(dt: num)");
            doc.main_script = migrated;
        }
        for node in &mut doc.nodes {
            if node.mesh.double_sided
                && node.material.cull_mode_unspecified
                && node.material.cull_mode == CullMode::Back
            {
                node.material.cull_mode = CullMode::Disabled;
                node.material.double_sided = true;
            }
            node.material.cull_mode_unspecified = false;
        }
        doc.ensure_hierarchy_roots();
        Ok(doc)
    }

    pub fn delete_scene(&self, project: &str, scene_name: &str) -> Result<(), String> {
        let safe = Self::sanitize_name(scene_name);
        let path = self.scenes_dir(project).join(format!("{safe}.json"));
        if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn list_prefabs(&self, project: &str) -> Vec<String> {
        Self::list_json_stems(&self.prefabs_dir(project))
    }

    pub fn save_prefab(
        &self,
        project: &str,
        name: &str,
        node: &SceneNode,
    ) -> Result<(), String> {
        let dir = self.prefabs_dir(project);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe = Self::sanitize_name(name);
        let mut sanitized = node.clone();
        sanitized.sanitize_non_finite_floats();
        let json = serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?;
        Self::write_atomic(&dir.join(format!("{safe}.json")), &json)
    }

    pub fn load_prefab(&self, project: &str, name: &str) -> Result<SceneNode, String> {
        let safe = Self::sanitize_name(name);
        let path = self.prefabs_dir(project).join(format!("{safe}.json"));
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        if let Ok(node) = serde_json::from_str::<SceneNode>(&raw) {
            return Ok(node);
        }
        let subtree: PrefabSubtree = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        subtree
            .nodes
            .iter()
            .find(|n| n.id == subtree.root_id)
            .cloned()
            .or_else(|| subtree.nodes.into_iter().next())
            .ok_or_else(|| "Empty prefab subtree".to_string())
    }

    pub fn save_prefab_subtree(
        &self,
        project: &str,
        name: &str,
        scene: &SceneDocument,
        root_id: u32,
    ) -> Result<(), String> {
        let mut subtree = scene
            .extract_prefab_subtree(root_id)
            .ok_or_else(|| "Node not found or cannot be saved as prefab".to_string())?;
        for node in &mut subtree.nodes {
            node.sanitize_non_finite_floats();
        }
        let dir = self.prefabs_dir(project);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe = Self::sanitize_name(name);
        let json = serde_json::to_string_pretty(&subtree).map_err(|e| e.to_string())?;
        Self::write_atomic(&dir.join(format!("{safe}.json")), &json)
    }

    pub fn load_prefab_subtree(&self, project: &str, name: &str) -> Result<PrefabSubtree, String> {
        let safe = Self::sanitize_name(name);
        let path = self.prefabs_dir(project).join(format!("{safe}.json"));
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        if let Ok(subtree) = serde_json::from_str::<PrefabSubtree>(&raw) {
            return Ok(subtree);
        }
        let node: SceneNode = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        Ok(PrefabSubtree {
            root_id: node.id,
            nodes: vec![node],
        })
    }

    pub fn list_project_scripts(&self, project_name: &str) -> Vec<String> {
        let mut out = Vec::new();
        let proj_dir = self.project_dir(project_name);
        if !proj_dir.exists() {
            return out;
        }
        fn walk(root: &std::path::Path, cur: &std::path::Path, depth: usize, out: &mut Vec<String>) {
            if depth > 6 {
                return;
            }
            let Ok(rd) = std::fs::read_dir(cur) else {
                return;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = entry.file_name();
                    let name_s = name.to_string_lossy();
                    if name_s.starts_with('.') || name_s == "scenes" || name_s == "prefabs" {
                        continue;
                    }
                    walk(root, &path, depth + 1, out);
                } else if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("bb")).unwrap_or(false) {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        walk(&proj_dir, &proj_dir, 0, &mut out);
        out.sort();
        out
    }

    pub fn read_project_script(&self, project_name: &str, rel_path: &str) -> Option<String> {
        let clean = rel_path.trim_start_matches('/').replace("..", "");
        let full = self.project_dir(project_name).join(clean);
        std::fs::read_to_string(full).ok()
    }

    pub fn write_project_script(&self, project_name: &str, rel_path: &str, content: &str) -> Result<(), String> {
        let clean = rel_path.trim_start_matches('/').replace("..", "");
        let full = self.project_dir(project_name).join(clean);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create Scripts folder: {e}"))?;
        }
        std::fs::write(&full, content).map_err(|e| format!("Failed to write script: {e}"))
    }

    pub fn delete_project_script(&self, project_name: &str, rel_path: &str) -> Result<(), String> {
        let clean = rel_path.trim_start_matches('/').replace("..", "");
        let full = self.project_dir(project_name).join(clean);
        if full.exists() {
            std::fs::remove_file(&full).map_err(|e| format!("Failed to delete script: {e}"))?;
        }
        Ok(())
    }

    pub fn rename_project_script(
        &self,
        project_name: &str,
        old_rel: &str,
        new_rel: &str,
    ) -> Result<(), String> {
        let dir = self.project_dir(project_name);
        let old_safe = old_rel.trim_start_matches('/').replace("..", "");
        let new_safe = new_rel.trim_start_matches('/').replace("..", "");
        let old_path = dir.join(old_safe);
        let new_path = dir.join(new_safe);
        if let Some(parent) = new_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create Scripts folder: {e}"))?;
        }
        if new_path.exists() && new_path != old_path {
            return Err(format!("Script '{new_rel}' already exists"));
        }
        if old_path.exists() {
            std::fs::rename(&old_path, &new_path).map_err(|e| format!("Failed to rename script: {e}"))?;
        }
        Ok(())
    }

    pub fn delete_prefab(&self, project: &str, name: &str) -> Result<(), String> {
        let safe = Self::sanitize_name(name);
        let path = self.prefabs_dir(project).join(format!("{safe}.json"));
        if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn list_json_stems(dir: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string())
                } else {
                    None
                }
            })
            .collect();
        names.sort();
        names
    }
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn material_props_backward_compatible_json_and_new_fields() {
        let legacy = r#"{"base_color":[0.2,0.4,0.6],"metallic":0.8,"roughness":0.25,"emissive":1.5}"#;
        let parsed: MaterialProps = serde_json::from_str(legacy).expect("legacy material json");
        assert_eq!(parsed.base_color, [0.2, 0.4, 0.6]);
        assert!((parsed.metallic - 0.8).abs() < 1e-6);
        assert!((parsed.roughness - 0.25).abs() < 1e-6);
        assert!((parsed.emissive - 1.5).abs() < 1e-6);
        assert_eq!(parsed.albedo_texture, None);
        assert_eq!(parsed.normal_texture, None);
        assert_eq!(parsed.orm_texture, None);
        assert_eq!(parsed.ao_map, None);
        assert!((parsed.ao_strength - 1.0).abs() < 1e-6);
        assert_eq!(parsed.texture_wrap_u, TextureWrapMode::Repeat);
        assert_eq!(parsed.texture_wrap_v, TextureWrapMode::Repeat);
        assert_eq!(parsed.texture_filter, TextureFilterMode::Linear);
        assert_eq!(parsed.emission_texture, None);
        assert_eq!(parsed.emission_color, [0.0, 0.0, 0.0]);
        assert_eq!(parsed.emission_strength, 0.0);

        let mut full = MaterialProps::default();
        full.albedo_texture = Some("textures/brick_albedo.png".to_string());
        full.normal_texture = Some("textures/brick_normal.png".to_string());
        full.orm_texture = Some("textures/brick_orm.png".to_string());
        full.ao_map = Some("textures/brick_ao.png".to_string());
        full.ao_strength = 0.6;
        full.texture_wrap_u = TextureWrapMode::ClampToEdge;
        full.texture_wrap_v = TextureWrapMode::MirroredRepeat;
        full.texture_filter = TextureFilterMode::Nearest;
        full.emission_texture = Some("textures/brick_emit.png".to_string());
        full.emission_color = [1.0, 0.5, 0.1];
        full.emission_strength = 4.25;

        let encoded = serde_json::to_string(&full).expect("serialize full material");
        let decoded: MaterialProps = serde_json::from_str(&encoded).expect("deserialize full material");
        assert_eq!(decoded, full);
    }

    #[test]
    fn material_props_task4_serde_roundtrip_and_legacy_double_sided_migration() {
        let legacy_ds = r#"{"base_color":[1.0,1.0,1.0],"double_sided":true}"#;
        let migrated: MaterialProps =
            serde_json::from_str(legacy_ds).expect("legacy double_sided json");
        assert_eq!(migrated.cull_mode, CullMode::Disabled);
        assert!(migrated.double_sided);
        assert_eq!(migrated.uv_scale, [1.0, 1.0]);
        assert_eq!(migrated.uv_offset, [0.0, 0.0]);
        assert!((migrated.normal_scale - 1.0).abs() < 1e-6);
        assert_eq!(migrated.metallic_map, None);
        assert_eq!(migrated.metallic_channel, TextureChannel::B);
        assert_eq!(migrated.roughness_map, None);
        assert_eq!(migrated.roughness_channel, TextureChannel::G);
        assert!((migrated.specular - 0.5).abs() < 1e-6);
        assert_eq!(migrated.shading_mode, ShadingMode::PerPixel);
        assert!(!migrated.vertex_color_use_as_albedo);

        let explicit_front = r#"{"cull_mode":"Front","double_sided":true}"#;
        let parsed_front: MaterialProps =
            serde_json::from_str(explicit_front).expect("explicit front cull");
        assert_eq!(parsed_front.cull_mode, CullMode::Front);
        assert!(!parsed_front.double_sided);

        let mut full = MaterialProps::default();
        full.uv_scale = [4.0, 2.5];
        full.uv_offset = [0.1, -0.25];
        full.cull_mode = CullMode::Disabled;
        full.double_sided = true;
        full.normal_scale = 2.75;
        full.metallic_map = Some("textures/metal.png".to_string());
        full.metallic_channel = TextureChannel::R;
        full.roughness_map = Some("textures/rough.png".to_string());
        full.roughness_channel = TextureChannel::A;
        full.specular = 0.85;
        full.shading_mode = ShadingMode::Unshaded;
        full.vertex_color_use_as_albedo = true;

        let json = serde_json::to_string(&full).expect("serialize task4 material");
        let roundtrip: MaterialProps =
            serde_json::from_str(&json).expect("deserialize task4 material");
        assert_eq!(roundtrip, full);
    }

    #[test]
    fn scene_document_multi_select_and_delete_consistency() {
        let mut doc = SceneDocument::from_template("MultiTest", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let a = doc.add_node(NodeKind::Cube, Some(env_id));
        let b = doc.add_node(NodeKind::Sphere, Some(env_id));
        let c = doc.add_node(NodeKind::Cylinder, Some(b));

        doc.select_node(Some(a));
        assert_eq!(doc.selected_id, Some(a));
        assert!(doc.selected_ids.is_empty());
        assert_eq!(doc.effective_selected_ids(), vec![a]);
        assert!(doc.is_selected(a));
        assert!(!doc.is_selected(b));

        doc.toggle_multi_select(b);
        assert_eq!(doc.selected_ids, vec![a, b]);
        assert_eq!(doc.effective_selected_ids(), vec![a, b]);
        assert!(doc.is_selected(a));
        assert!(doc.is_selected(b));

        doc.toggle_multi_select(c);
        assert_eq!(doc.selected_ids, vec![a, b, c]);

        assert!(doc.delete_node(b));
        assert_eq!(doc.selected_ids, vec![a]);
        assert_eq!(doc.selected_id, Some(a));
        assert!(!doc.is_selected(b));
        assert!(!doc.is_selected(c));

        doc.toggle_multi_select(a);
        assert!(doc.selected_ids.is_empty());
        assert_eq!(doc.selected_id, None);
        assert!(doc.effective_selected_ids().is_empty());

        let d = doc.add_node(NodeKind::Cube, Some(env_id));
        doc.toggle_multi_select(a);
        doc.toggle_multi_select(d);
        assert_eq!(doc.selected_ids, vec![a, d]);
        doc.clear_multi_select();
        assert!(doc.selected_ids.is_empty());
        assert_eq!(doc.effective_selected_ids(), vec![d]);

        doc.select_node(Some(a));
        assert!(doc.selected_ids.is_empty());
        assert_eq!(doc.effective_selected_ids(), vec![a]);
    }

    #[test]
    fn duplicate_node_preserves_exact_in_place_position() {
        let mut doc = SceneDocument::from_template("DupInPlace", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let cube = doc.add_node(NodeKind::Cube, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(cube) {
            n.transform.position = [3.5, 1.25, -4.0];
        }
        let dup_cube = doc.duplicate_node(cube).expect("dup cube");
        assert_eq!(
            doc.node_by_id(dup_cube).unwrap().transform.position,
            [3.5, 1.25, -4.0]
        );

        let sprite = doc.add_node(NodeKind::Sprite2D, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(sprite) {
            n.node_2d.position = [120.0, 80.0];
        }
        let dup_sprite = doc.duplicate_node(sprite).expect("dup sprite");
        assert_eq!(
            doc.node_by_id(dup_sprite).unwrap().node_2d.position,
            [120.0, 80.0]
        );

            }

    #[test]
    fn group_and_ungroup_nodes_preserve_world_positions() {
        let mut doc = SceneDocument::from_template("GroupTest", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let a = doc.add_node(NodeKind::Cube, Some(env_id));
        let b = doc.add_node(NodeKind::Sphere, Some(env_id));
        doc.node_by_id_mut(a).unwrap().transform.position = [2.0, 0.0, 4.0];
        doc.node_by_id_mut(b).unwrap().transform.position = [6.0, 2.0, 8.0];

        assert_eq!(doc.group_nodes(&[env_id]), None);

        let group_id = doc.group_nodes(&[env_id, a, b]).expect("group created");
        let group = doc.node_by_id(group_id).expect("group exists");
        assert_eq!(group.kind, NodeKind::Node3D);
        assert_eq!(group.name, "Group");
        assert_eq!(group.transform.position, [4.0, 1.0, 6.0]);
        assert_eq!(group.parent_id, Some(env_id));
        assert_eq!(doc.selected_id, Some(group_id));
        assert!(doc.selected_ids.is_empty());

        let node_a = doc.node_by_id(a).unwrap();
        let node_b = doc.node_by_id(b).unwrap();
        assert_eq!(node_a.parent_id, Some(group_id));
        assert_eq!(node_b.parent_id, Some(group_id));
        assert_eq!(node_a.transform.position, [-2.0, -1.0, -2.0]);
        assert_eq!(node_b.transform.position, [2.0, 1.0, 2.0]);

        assert!(doc.ungroup_node(group_id));
        assert!(doc.node_by_id(group_id).is_none());
        let node_a = doc.node_by_id(a).unwrap();
        let node_b = doc.node_by_id(b).unwrap();
        assert_eq!(node_a.parent_id, Some(env_id));
        assert_eq!(node_b.parent_id, Some(env_id));
        assert_eq!(node_a.transform.position, [2.0, 0.0, 4.0]);
        assert_eq!(node_b.transform.position, [6.0, 2.0, 8.0]);
        assert_eq!(doc.effective_selected_ids(), vec![a, b]);
    }

    #[test]
    fn particle_emitter_flipbook_serde_backward_compatible() {
        let legacy = r#"{"emission_rate":30.0,"lifetime":2.0,"speed":5.0,"size":0.3,"spread_deg":15.0,"gravity":-9.8,"color":[1.0,0.5,0.2,1.0],"burst_count":8,"playing":false}"#;
        let parsed: ParticleEmitterProps =
            serde_json::from_str(legacy).expect("legacy particle emitter json");
        assert!((parsed.emission_rate - 30.0).abs() < 1e-6);
        assert!(!parsed.playing);
        assert!(!parsed.flipbook_enabled);
        assert_eq!(parsed.flipbook_texture, None);
        assert_eq!(parsed.flipbook_columns, 4);
        assert_eq!(parsed.flipbook_rows, 4);
        assert!((parsed.flipbook_fps - 12.0).abs() < 1e-6);
        assert!(parsed.flipbook_loop);

        let mut full = ParticleEmitterProps::default();
        full.flipbook_enabled = true;
        full.flipbook_texture = Some("textures/fire_4x4.png".to_string());
        full.flipbook_columns = 8;
        full.flipbook_rows = 4;
        full.flipbook_fps = 24.0;
        full.flipbook_loop = false;

        let encoded = serde_json::to_string(&full).expect("serialize particle emitter");
        let decoded: ParticleEmitterProps =
            serde_json::from_str(&encoded).expect("deserialize particle emitter");
        assert_eq!(decoded, full);
    }
}

fn local_transform_matrix(t: &Transform3DProps) -> Mat4 {
    let q = t
        .runtime_rotation_quat
        .map(|a| {
            let q = Quat::from_xyzw(a[0], a[1], a[2], a[3]);
            if q.length_squared() > 1e-8 {
                q.normalize()
            } else {
                Quat::IDENTITY
            }
        })
        .unwrap_or_else(|| bbe_engine::gizmo::euler_yxz_deg_to_quat(t.rotation_deg));
    Mat4::from_scale_rotation_translation(
        Vec3::from_array(t.scale),
        q,
        Vec3::from_array(t.position),
    )
}

fn decompose_world_matrix(mat: Mat4) -> Transform3DProps {
    let pos = mat.w_axis.truncate();
    let c0 = mat.x_axis.truncate();
    let c1 = mat.y_axis.truncate();
    let c2 = mat.z_axis.truncate();

    let mut sx = c0.length();
    let mut sy = c1.length();
    let mut sz = c2.length();

    let det = c0.cross(c1).dot(c2);
    let mut r0 = if sx > 1e-7 { c0 / sx } else { Vec3::X };
    if det < 0.0 {
        sx = -sx;
        r0 = -r0;
    }

    let c1_orth = c1 - r0 * c1.dot(r0);
    let r1_len = c1_orth.length();
    let r1 = if r1_len > 1e-7 {
        c1_orth / r1_len
    } else {
        let fallback = if r0.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        r0.cross(fallback).normalize_or_zero()
    };
    if sy <= 1e-7 {
        sy = 0.0;
    }

    let r2 = r0.cross(r1).normalize_or_zero();
    if sz <= 1e-7 {
        sz = 0.0;
    }

    let rot_mat = Mat4::from_cols(
        r0.extend(0.0),
        r1.extend(0.0),
        r2.extend(0.0),
        Vec4::W,
    );
    let q = Quat::from_mat4(&rot_mat).normalize();
    let rot_deg = bbe_engine::gizmo::quat_to_euler_yxz_deg(q);

    Transform3DProps {
        position: pos.to_array(),
        rotation_deg: rot_deg,
        scale: [sx, sy, sz],
        uniform_scale: false,
        runtime_rotation_quat: None,
    }
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len <= 1e-6 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

fn lerp_vec3(u: [f32; 3], v: [f32; 3], t: f32) -> [f32; 3] {
    [
        u[0] + (v[0] - u[0]) * t,
        u[1] + (v[1] - u[1]) * t,
        u[2] + (v[2] - u[2]) * t,
    ]
}

fn normalize_quat_arr(q: [f32; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq.is_finite() && len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn slerp_quat_arr(qa: [f32; 4], mut qb: [f32; 4], t: f32) -> [f32; 4] {
    let qa = normalize_quat_arr(qa);
    qb = normalize_quat_arr(qb);
    let mut dot = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
    if dot < 0.0 {
        dot = -dot;
        qb = [-qb[0], -qb[1], -qb[2], -qb[3]];
    }
    if dot > 0.9995 {
        return normalize_quat_arr([
            qa[0] + (qb[0] - qa[0]) * t,
            qa[1] + (qb[1] - qa[1]) * t,
            qa[2] + (qb[2] - qa[2]) * t,
            qa[3] + (qb[3] - qa[3]) * t,
        ]);
    }
    let theta_0 = dot.clamp(-1.0, 1.0).acos();
    let theta = theta_0 * t;
    let sin_theta = theta.sin();
    let sin_theta_0 = theta_0.sin().max(1e-6);
    let s0 = theta.cos() - dot * sin_theta / sin_theta_0;
    let s1 = sin_theta / sin_theta_0;
    normalize_quat_arr([
        s0 * qa[0] + s1 * qb[0],
        s0 * qa[1] + s1 * qb[1],
        s0 * qa[2] + s1 * qb[2],
        s0 * qa[3] + s1 * qb[3],
    ])
}

fn cubic_hermite_vec3(
    v0: [f32; 3],
    out_t0: [f32; 3],
    v1: [f32; 3],
    in_t1: [f32; 3],
    dt: f32,
    s: f32,
) -> [f32; 3] {
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = (s3 - 2.0 * s2 + s) * dt;
    let h01 = -2.0 * s3 + 3.0 * s2;
    let h11 = (s3 - s2) * dt;
    [
        h00 * v0[0] + h10 * out_t0[0] + h01 * v1[0] + h11 * in_t1[0],
        h00 * v0[1] + h10 * out_t0[1] + h01 * v1[1] + h11 * in_t1[1],
        h00 * v0[2] + h10 * out_t0[2] + h01 * v1[2] + h11 * in_t1[2],
    ]
}

fn cubic_hermite_quat(
    q0: [f32; 4],
    out_t0: [f32; 4],
    q1: [f32; 4],
    in_t1: [f32; 4],
    dt: f32,
    s: f32,
) -> [f32; 4] {
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = (s3 - 2.0 * s2 + s) * dt;
    let h01 = -2.0 * s3 + 3.0 * s2;
    let h11 = (s3 - s2) * dt;
    normalize_quat_arr([
        h00 * q0[0] + h10 * out_t0[0] + h01 * q1[0] + h11 * in_t1[0],
        h00 * q0[1] + h10 * out_t0[1] + h01 * q1[1] + h11 * in_t1[1],
        h00 * q0[2] + h10 * out_t0[2] + h01 * q1[2] + h11 * in_t1[2],
        h00 * q0[3] + h10 * out_t0[3] + h01 * q1[3] + h11 * in_t1[3],
    ])
}

#[allow(dead_code)]
fn slerp_euler_yxz_deg(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let qa = euler_yxz_deg_to_quat(a);
    let mut qb = euler_yxz_deg_to_quat(b);
    let mut dot = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
    if dot < 0.0 {
        dot = -dot;
        qb = [-qb[0], -qb[1], -qb[2], -qb[3]];
    }
    let out = if dot > 0.9995 {
        let q = [
            qa[0] + (qb[0] - qa[0]) * t,
            qa[1] + (qb[1] - qa[1]) * t,
            qa[2] + (qb[2] - qa[2]) * t,
            qa[3] + (qb[3] - qa[3]) * t,
        ];
        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
            .sqrt()
            .max(1e-6);
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        let theta_0 = dot.clamp(-1.0, 1.0).acos();
        let theta = theta_0 * t;
        let sin_theta = theta.sin();
        let sin_theta_0 = theta_0.sin().max(1e-6);
        let s0 = theta.cos() - dot * sin_theta / sin_theta_0;
        let s1 = sin_theta / sin_theta_0;
        let q = [
            s0 * qa[0] + s1 * qb[0],
            s0 * qa[1] + s1 * qb[1],
            s0 * qa[2] + s1 * qb[2],
            s0 * qa[3] + s1 * qb[3],
        ];
        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
            .sqrt()
            .max(1e-6);
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    };
    quat_to_euler_yxz_deg(out)
}

fn euler_yxz_deg_to_quat(rot_deg: [f32; 3]) -> [f32; 4] {
    let (sx, cx) = (rot_deg[0].to_radians() * 0.5).sin_cos();
    let (sy, cy) = (rot_deg[1].to_radians() * 0.5).sin_cos();
    let (sz, cz) = (rot_deg[2].to_radians() * 0.5).sin_cos();
    let qx = [sx, 0.0, 0.0, cx];
    let qy = [0.0, sy, 0.0, cy];
    let qz = [0.0, 0.0, sz, cz];
    quat_normalize(quat_mul(quat_mul(qy, qx), qz))
}

pub(crate) fn quat_to_euler_yxz_deg(q: [f32; 4]) -> [f32; 3] {
    let q = quat_normalize(q);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let m00 = 1.0 - 2.0 * (y * y + z * z);
    let m02 = 2.0 * (x * z + w * y);
    let m10 = 2.0 * (x * y + w * z);
    let m11 = 1.0 - 2.0 * (x * x + z * z);
    let m12 = 2.0 * (y * z - w * x);
    let m20 = 2.0 * (x * z - w * y);
    let m22 = 1.0 - 2.0 * (x * x + y * y);
    let sin_x = (-m12).clamp(-1.0, 1.0);
    let rx = sin_x.asin();
    let (ry, rz) = if sin_x.abs() < 0.99999 {
        (m02.atan2(m22), m10.atan2(m11))
    } else {
        ((-m20).atan2(m00), 0.0)
    };
    let clean = |v: f32| if v.abs() < 1e-5 { 0.0 } else { v };
    [
        clean(rx.to_degrees()),
        clean(ry.to_degrees()),
        clean(rz.to_degrees()),
    ]
}

pub fn rotate_vec_by_euler_deg(rot_deg: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    quat_rotate_vec(euler_yxz_deg_to_quat(rot_deg), v)
}

fn quat_rotate_vec(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}

fn world_to_local_transform(
    world: &Transform3DProps,
    parent_world: &Transform3DProps,
) -> Transform3DProps {
    let pq = euler_yxz_deg_to_quat(parent_world.rotation_deg);
    let pq_inv = quat_conj(pq);
    let dp = [
        world.position[0] - parent_world.position[0],
        world.position[1] - parent_world.position[1],
        world.position[2] - parent_world.position[2],
    ];
    let unrot = quat_rotate_vec(pq_inv, dp);
    let safe_div = |a: f32, b: f32| if b.abs() > 1e-6 { a / b } else { a };
    let local_pos = [
        safe_div(unrot[0], parent_world.scale[0]),
        safe_div(unrot[1], parent_world.scale[1]),
        safe_div(unrot[2], parent_world.scale[2]),
    ];
    let wq = euler_yxz_deg_to_quat(world.rotation_deg);
    let lq = quat_normalize(quat_mul(pq_inv, wq));
    let local_rot = quat_to_euler_yxz_deg(lq);
    let local_scale = [
        safe_div(world.scale[0], parent_world.scale[0]),
        safe_div(world.scale[1], parent_world.scale[1]),
        safe_div(world.scale[2], parent_world.scale[2]),
    ];
    Transform3DProps {
        position: local_pos,
        rotation_deg: local_rot,
        scale: local_scale,
        uniform_scale: world.uniform_scale,
        runtime_rotation_quat: None,
    }
}

#[cfg(test)]
mod wave1d_tests {
    use super::*;

    #[test]
    fn post_process_defaults_and_empty_scripts() {
        let pp = PostProcessSettings::default();
        assert_eq!(pp.tonemap_mode, 0);
        assert!((pp.exposure - 1.00).abs() < 1e-5);
        assert!((pp.contrast - 1.00).abs() < 1e-5);
        assert!((pp.saturation - 1.00).abs() < 1e-5);
        assert!(pp.bloom_enabled);
        assert!((pp.bloom_intensity - 0.25).abs() < 1e-5);
        assert!((pp.bloom_threshold - 0.90).abs() < 1e-5);
        assert!(pp.vignette_enabled);
        assert!((pp.vignette_intensity - 0.48).abs() < 1e-5);
        assert!((pp.vignette_smoothness - 0.45).abs() < 1e-5);
        assert!(pp.ao_enabled);
        assert!((pp.ao_intensity - 0.65).abs() < 1e-5);
        assert!((pp.ao_radius - 0.75).abs() < 1e-5);
        assert!((pp.ao_bias - 0.03).abs() < 1e-5);
        assert!((pp.ao_power - 1.25).abs() < 1e-5);
        assert!(pp.custom_passes.is_empty());

        assert!(SceneDocument::default_main_script().is_empty());
        let script_node = SceneNode::new(99, None, NodeKind::Script, "MyScript");
        assert!(script_node.script_source.is_empty());
    }

    #[test]
    fn quaternion_reparent_group_ungroup_and_reorder() {
        let mut scene = SceneDocument::from_template("Test", "3D");
        let parent_id = scene.add_node(NodeKind::Node3D, None);
        {
            let p = scene.node_by_id_mut(parent_id).unwrap();
            p.transform.position = [4.0, 2.0, -3.0];
            p.transform.rotation_deg = [0.0, 90.0, 0.0];
            p.transform.scale = [2.0, 2.0, 2.0];
        }
        let child_id = scene.add_node(NodeKind::Cube, None);
        {
            let c = scene.node_by_id_mut(child_id).unwrap();
            c.transform.position = [1.0, 0.0, 0.0];
            c.transform.rotation_deg = [15.0, 30.0, 0.0];
            c.transform.scale = [1.0, 1.0, 1.0];
        }
        let before = scene.world_transform(child_id);
        assert!(scene.reparent_node(child_id, parent_id));
        let after = scene.world_transform(child_id);
        for i in 0..3 {
            assert!((before.position[i] - after.position[i]).abs() < 1e-3);
            assert!((before.scale[i] - after.scale[i]).abs() < 1e-3);
        }

        let extra_id = scene.add_node(NodeKind::Sphere, None);
        let group_id = scene.group_nodes(&[child_id, extra_id]).expect("group");
        assert!(scene.ungroup_node(group_id));
        let after_ungroup = scene.world_transform(child_id);
        for i in 0..3 {
            assert!((before.position[i] - after_ungroup.position[i]).abs() < 1e-2);
        }

        let env_id = scene.environment_id().unwrap();
        assert!(scene.reorder_node(extra_id, env_id, 0));
        let siblings = scene.children_of(Some(env_id));
        assert_eq!(siblings[0], extra_id);
    }

    #[test]
    fn undo_stack_ignores_selection_only_and_tracks_dirty() {
        let mut stack = UndoStack::with_max_steps(8);
        let mut s1 = SceneDocument::from_template("UndoTest", "3D");
        assert!(!stack.is_dirty());
        stack.push(s1.clone());
        assert!(stack.is_dirty());

        let mut s2 = s1.clone();
        s2.select_node(Some(999));
        stack.push(s2);
        assert_eq!(stack.undo.len(), 1);

        s1.add_node(NodeKind::Mesh3D, None);
        stack.push(s1.clone());
        assert_eq!(stack.undo.len(), 2);
        stack.mark_saved();
        assert!(!stack.is_dirty());
    }

    #[test]
    fn prefab_subtree_extract_and_insert() {
        let mut scene = SceneDocument::from_template("PrefabTest", "3D");
        let root_id = scene.add_node(NodeKind::Node3D, None);
        let child_id = scene.add_node(NodeKind::Mesh3D, None);
        assert!(scene.reparent_node(child_id, root_id));
        let subtree = scene.extract_prefab_subtree(root_id).expect("extract");
        assert_eq!(subtree.nodes.len(), 2);

        let before_count = scene.nodes.len();
        let new_root = scene
            .insert_prefab_subtree(subtree, None, Some("prefabs/test.json".to_string()))
            .expect("insert");
        assert_eq!(scene.nodes.len(), before_count + 2);
        let nr = scene.node_by_id(new_root).unwrap();
        assert_eq!(nr.prefab_source.as_deref(), Some("prefabs/test.json"));
        assert_eq!(scene.children_of(Some(new_root)).len(), 1);
    }

    #[test]
    fn world_transform_mat4_non_uniform_and_negative_parent_scale_and_depth_128() {
        let mut scene = SceneDocument::from_template("Mat4Test", "3D");
        let p1 = scene.add_node(NodeKind::Node3D, None);
        {
            let p = scene.node_by_id_mut(p1).unwrap();
            p.transform.position = [1.0, 2.0, 3.0];
            p.transform.rotation_deg = [0.0, 0.0, 0.0];
            p.transform.scale = [2.0, 1.0, 1.0];
        }
        let c1 = scene.add_node(NodeKind::Cube, Some(p1));
        {
            let c = scene.node_by_id_mut(c1).unwrap();
            c.transform.position = [1.0, 0.0, 0.0];
            c.transform.rotation_deg = [0.0, 90.0, 0.0];
            c.transform.scale = [1.0, 1.0, 1.0];
        }
        let wt1 = scene.world_transform(c1);
        assert!((wt1.position[0] - 3.0).abs() < 1e-4);
        assert!((wt1.position[1] - 2.0).abs() < 1e-4);
        assert!((wt1.position[2] - 3.0).abs() < 1e-4);
        assert!((wt1.scale[0] - 1.0).abs() < 1e-4);
        assert!((wt1.scale[1] - 1.0).abs() < 1e-4);
        assert!((wt1.scale[2] - 2.0).abs() < 1e-4);

        let wm1 = scene.world_matrix(c1);
        let expected_tip = wm1.transform_point3(Vec3::new(0.0, 0.0, 1.0));
        assert!((expected_tip.x - 5.0).abs() < 1e-4);

        let mirror_p = scene.add_node(NodeKind::Node3D, None);
        {
            let p = scene.node_by_id_mut(mirror_p).unwrap();
            p.transform.position = [0.0, 0.0, 0.0];
            p.transform.rotation_deg = [0.0, 0.0, 0.0];
            p.transform.scale = [-1.0, 1.0, 1.0];
        }
        let mirror_c = scene.add_node(NodeKind::Cube, Some(mirror_p));
        {
            let c = scene.node_by_id_mut(mirror_c).unwrap();
            c.transform.position = [2.0, 0.5, 0.0];
            c.transform.rotation_deg = [0.0, 0.0, 0.0];
            c.transform.scale = [3.0, 4.0, 5.0];
        }
        let wt_mirror = scene.world_transform(mirror_c);
        assert!((wt_mirror.position[0] - (-2.0)).abs() < 1e-4);
        assert!((wt_mirror.scale[0] - (-3.0)).abs() < 1e-4);
        assert!((wt_mirror.scale[1] - 4.0).abs() < 1e-4);
        assert!((wt_mirror.scale[2] - 5.0).abs() < 1e-4);

        let mut parent = None;
        let mut last = 0u32;
        for _ in 0..48 {
            let nid = scene.add_node(NodeKind::Node3D, parent);
            let n = scene.node_by_id_mut(nid).unwrap();
            n.transform.position = [1.0, 0.0, 0.0];
            n.transform.rotation_deg = [0.0, 0.0, 0.0];
            n.transform.scale = [1.0, 1.0, 1.0];
            parent = Some(nid);
            last = nid;
        }
        let deep_wt = scene.world_transform(last);
        assert!((deep_wt.position[0] - 48.0).abs() < 1e-3);
        let deep_mat = scene.world_matrix(last);
        assert!((deep_mat.w_axis.x - 48.0).abs() < 1e-3);
    }

    #[test]
    fn project_manifest_lifecycle_and_crashes_exclusion() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("bbe_manifest_test_{nanos}"));
        let _ = fs::create_dir_all(&root);
        let storage = StorageManager::new(root.clone());

        storage.create_project("OrbitalSim", "empty_3d").unwrap();
        assert!(storage.project_dir("OrbitalSim").join(PROJECT_MANIFEST_FILE).is_file());

        let crashes_dir = root.join("projects").join("crashes");
        fs::create_dir_all(&crashes_dir).unwrap();
        fs::write(crashes_dir.join("crash_001.log"), "stack trace").unwrap();

        let dot_trash = root.join("projects").join(".trash");
        fs::create_dir_all(&dot_trash).unwrap();

        let random_dir = root.join("projects").join("RandomJunk");
        fs::create_dir_all(&random_dir).unwrap();
        fs::write(random_dir.join("notes.txt"), "hello").unwrap();

        let entries = storage.list_project_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].dir_name, "OrbitalSim");
        assert_eq!(entries[0].manifest.format, PROJECT_MANIFEST_FORMAT);
        assert_eq!(entries[0].manifest.format_version, PROJECT_MANIFEST_VERSION);
        assert!(!entries[0].manifest.favorite);

        assert!(storage.set_project_favorite("OrbitalSim", true));
        let entries_fav = storage.list_project_entries();
        assert!(entries_fav[0].manifest.favorite);

        let renamed = storage.rename_project("OrbitalSim", "OrbitalSimV2").unwrap();
        assert_eq!(renamed, "OrbitalSimV2");
        let dup = storage.duplicate_project("OrbitalSimV2").unwrap();
        assert_eq!(dup, "OrbitalSimV2 Copy");
        let list = storage.list_projects();
        assert!(list.contains(&"OrbitalSimV2".to_string()));
        assert!(list.contains(&"OrbitalSimV2 Copy".to_string()));
        assert!(!list.contains(&"crashes".to_string()));
        assert!(!list.contains(&".trash".to_string()));
        assert!(!list.contains(&"RandomJunk".to_string()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_project_auto_migrates_only_when_valid() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("bbe_legacy_mig_test_{nanos}"));
        let _ = fs::create_dir_all(&root);
        let storage = StorageManager::new(root.clone());

        let legacy_dir = root.join("projects").join("OldGame");
        fs::create_dir_all(legacy_dir.join("scenes")).unwrap();
        let settings = ProjectSettings {
            app_name: "OldGame".to_string(),
            ..ProjectSettings::default()
        };
        fs::write(
            legacy_dir.join("project.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .unwrap();
        let doc = SceneDocument::from_template("Main", "empty_3d");
        fs::write(
            legacy_dir.join("scenes").join("Main.json"),
            serde_json::to_string_pretty(&doc).unwrap(),
        )
        .unwrap();

        let partial_dir = root.join("projects").join("NoScenesDir");
        fs::create_dir_all(&partial_dir).unwrap();
        fs::write(
            partial_dir.join("project.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .unwrap();

        let entries = storage.list_project_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].dir_name, "OldGame");
        assert!(legacy_dir.join(PROJECT_MANIFEST_FILE).is_file());
        assert!(!partial_dir.join(PROJECT_MANIFEST_FILE).is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_project_from_dir_validates_and_copies() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("bbe_import_test_{nanos}"));
        let staging_invalid = root.join("staging_invalid");
        let staging_valid_manifest = root.join("staging_manifest");
        let staging_valid_legacy = root.join("staging_legacy");
        fs::create_dir_all(&staging_invalid).unwrap();
        fs::write(staging_invalid.join("readme.txt"), "not a project").unwrap();

        fs::create_dir_all(staging_valid_manifest.join("scenes")).unwrap();
        let manifest = ProjectManifest {
            name: "ImportedOne".to_string(),
            ..ProjectManifest::default()
        };
        fs::write(
            staging_valid_manifest.join(PROJECT_MANIFEST_FILE),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        fs::create_dir_all(staging_valid_legacy.join("scripts")).unwrap();
        fs::write(
            staging_valid_legacy.join("scripts").join("main.bb"),
            "on once { }
",
        )
        .unwrap();

        let storage = StorageManager::new(root.join("storage"));
        assert!(storage.import_project_from_dir(&staging_invalid, "Bad").is_err());

        let imported1 = storage
            .import_project_from_dir(&staging_valid_manifest, "ImportedOne")
            .unwrap();
        assert_eq!(imported1, "ImportedOne");
        let imported1_dup = storage
            .import_project_from_dir(&staging_valid_manifest, "ImportedOne")
            .unwrap();
        assert_eq!(imported1_dup, "ImportedOne 2");

        let imported2 = storage
            .import_project_from_dir(&staging_valid_legacy, "LegacyScriptProj")
            .unwrap();
        assert_eq!(imported2, "LegacyScriptProj");
        assert!(storage
            .project_dir("LegacyScriptProj")
            .join(PROJECT_MANIFEST_FILE)
            .is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lite_lights_and_point_spot_shadow_defaults() {
        let mut doc = SceneDocument::default_3d();
        let p = doc.add_node(NodeKind::PointLight, None);
        let s = doc.add_node(NodeKind::SpotLight, None);
        let pl = doc.add_node(NodeKind::PointLightLite, None);
        let sl = doc.add_node(NodeKind::SpotLightLite, None);

        let pn = doc.node_by_id(p).unwrap();
        assert!(!pn.light.cast_shadows);
        assert!(!pn.light.is_lite);
        assert_eq!(pn.light.shadow_resolution, 512);
        assert!(pn.kind.is_point_light());
        assert!(!pn.kind.is_lite_light());

        let sn = doc.node_by_id(s).unwrap();
        assert!(!sn.light.cast_shadows);
        assert!(!sn.light.is_lite);
        assert!(sn.kind.is_spot_light());

        let pln = doc.node_by_id(pl).unwrap();
        assert!(!pln.light.cast_shadows);
        assert!(pln.light.is_lite);
        assert!(pln.kind.is_point_light());
        assert!(pln.kind.is_lite_light());

        let sln = doc.node_by_id(sl).unwrap();
        assert!(!sln.light.cast_shadows);
        assert!(sln.light.is_lite);
        assert!(sln.kind.is_spot_light());
        assert!(sln.kind.is_lite_light());

        let legacy_json = r#"{"color":[1.0,1.0,1.0],"intensity":2.0,"range":10.0,"cast_shadows":false,"spot_angle_deg":30.0,"enabled":true}"#;
        let parsed: LightProps = serde_json::from_str(legacy_json).unwrap();
        assert!(!parsed.is_lite);
        assert_eq!(parsed.shadow_resolution, 512);
    }

    #[test]
    fn parity_pass_legacy_json_deserializes_with_defaults() {
        let legacy_scene_json = r#"{
            "name": "LegacyScene",
            "next_node_id": 6,
            "main_script": "",
            "nodes": [
                {
                    "id": 1,
                    "parent_id": null,
                    "name": "Environment",
                    "kind": "Environment",
                    "visible": true,
                    "script_source": "",
                    "transform": { "position": [0.0, 0.0, 0.0], "rotation_deg": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0] }
                },
                {
                    "id": 2,
                    "parent_id": 1,
                    "name": "LegacyCam",
                    "kind": "Camera",
                    "visible": true,
                    "script_source": "",
                    "transform": { "position": [0.0, 2.0, 5.0], "rotation_deg": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0] },
                    "camera": { "fov_deg": 75.0, "near_clip": 0.2, "far_clip": 400.0, "is_active": true }
                },
                {
                    "id": 3,
                    "parent_id": 1,
                    "name": "LegacyAudio",
                    "kind": "AudioSource",
                    "visible": true,
                    "script_source": "",
                    "audio": { "clip_name": "boom.wav", "volume": 0.9, "pitch": 1.1, "looping": true, "spatial": true, "max_distance": 30.0 }
                },
                {
                    "id": 4,
                    "parent_id": 1,
                    "name": "LegacyParticles",
                    "kind": "ParticleEmitter",
                    "visible": true,
                    "script_source": "",
                    "particles": { "emission_rate": 40.0, "lifetime": 2.0, "speed": 4.0, "size": 0.3, "spread_deg": 30.0, "gravity": -9.8, "color": [1.0, 0.5, 0.0, 1.0], "burst_count": 20, "playing": true }
                },
                {
                    "id": 5,
                    "parent_id": 1,
                    "name": "LegacyCube",
                    "kind": "Cube",
                    "visible": true,
                    "script_source": "",
                    "physics": { "enabled": true, "is_static": false, "body_type": "Dynamic", "mass": 2.0, "restitution": 0.4, "gravity_scale": 1.0, "linear_damping": 0.1, "angular_damping": 0.1, "ccd_enabled": false, "lock_rotation": false }
                }
            ]
        }"#;

        let doc: SceneDocument = serde_json::from_str(legacy_scene_json).unwrap();
        assert_eq!(doc.nodes.len(), 5);

        let cam = doc.node_by_id(2).unwrap();
        assert!(!cam.transform.uniform_scale);
        assert!(!cam.camera.orthographic);
        assert!((cam.camera.ortho_size - 5.0).abs() < 1e-5);
        assert_eq!(cam.camera.clear_color, [0.08, 0.10, 0.14]);
        assert_eq!(cam.camera.priority, 0);
        assert_eq!(cam.decal, DecalProps::default());
        assert_eq!(cam.reflection_probe, ReflectionProbeProps::default());

        let aud = doc.node_by_id(3).unwrap();
        assert!((aud.audio.min_distance - 1.0).abs() < 1e-5);
        assert_eq!(aud.audio.rolloff_mode, 0);
        assert!((aud.audio.spatial_blend - 1.0).abs() < 1e-5);

        let vfx = doc.node_by_id(4).unwrap();
        assert_eq!(vfx.particles.emitter_shape, 0);
        assert!(!vfx.particles.local_space);
        assert_eq!(vfx.particles.blend_mode, 0);
        assert_eq!(vfx.particles.max_particles, 256);

        let cube = doc.node_by_id(5).unwrap();
        assert_eq!(cube.physics.freeze_position, [false, false, false]);
        assert_eq!(cube.physics.freeze_rotation, [false, false, false]);
    }

    #[test]
    fn parity_pass_new_fields_serde_roundtrip() {
        let mut doc = SceneDocument::default_3d();
        let env_id = doc.environment_id().unwrap();

        let decal_id = doc.add_node(NodeKind::Decal, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(decal_id) {
            n.transform.uniform_scale = true;
            n.decal.albedo_map = Some("textures/graffiti.png".to_string());
            n.decal.normal_map = Some("textures/graffiti_n.png".to_string());
            n.decal.color = [0.9, 0.4, 0.2];
            n.decal.opacity = 0.75;
            n.decal.size = [2.5, 0.5, 2.5];
            n.decal.fade_angle_deg = 60.0;
            n.decal.cull_mask = 0b10101;
        }

        let probe_id = doc.add_node(NodeKind::ReflectionProbe, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(probe_id) {
            n.reflection_probe.box_size = [12.0, 6.0, 10.0];
            n.reflection_probe.intensity = 1.75;
            n.reflection_probe.box_projection = true;
            n.reflection_probe.interior = true;
            n.reflection_probe.update_mode = 1;
            n.reflection_probe.resolution = 512;
            n.reflection_probe.blend_distance = 2.5;
        }

        let cam_id = doc.add_node(NodeKind::Camera, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(cam_id) {
            n.camera.orthographic = true;
            n.camera.ortho_size = 12.5;
            n.camera.clear_color = [0.2, 0.3, 0.4];
            n.camera.priority = 7;
        }

        let aud_id = doc.add_node(NodeKind::AudioSource, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(aud_id) {
            n.audio.min_distance = 3.5;
            n.audio.rolloff_mode = 2;
            n.audio.spatial_blend = 0.45;
        }

        let vfx_id = doc.add_node(NodeKind::ParticleEmitter, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(vfx_id) {
            n.particles.emitter_shape = 3;
            n.particles.local_space = true;
            n.particles.blend_mode = 1;
            n.particles.max_particles = 1024;
        }

        let cube_id = doc.add_node(NodeKind::Cube, Some(env_id));
        if let Some(n) = doc.node_by_id_mut(cube_id) {
            n.physics.freeze_position = [true, false, true];
            n.physics.freeze_rotation = [false, true, true];
        }

        let json = serde_json::to_string_pretty(&doc).unwrap();
        let restored: SceneDocument = serde_json::from_str(&json).unwrap();

        let rd = restored.node_by_id(decal_id).unwrap();
        assert!(rd.transform.uniform_scale);
        assert_eq!(rd.decal.albedo_map.as_deref(), Some("textures/graffiti.png"));
        assert_eq!(rd.decal.normal_map.as_deref(), Some("textures/graffiti_n.png"));
        assert_eq!(rd.decal.color, [0.9, 0.4, 0.2]);
        assert!((rd.decal.opacity - 0.75).abs() < 1e-5);
        assert_eq!(rd.decal.size, [2.5, 0.5, 2.5]);
        assert!((rd.decal.fade_angle_deg - 60.0).abs() < 1e-5);
        assert_eq!(rd.decal.cull_mask, 0b10101);

        let rp = restored.node_by_id(probe_id).unwrap();
        assert_eq!(rp.reflection_probe.box_size, [12.0, 6.0, 10.0]);
        assert!((rp.reflection_probe.intensity - 1.75).abs() < 1e-5);
        assert!(rp.reflection_probe.box_projection);
        assert!(rp.reflection_probe.interior);
        assert_eq!(rp.reflection_probe.update_mode, 1);
        assert_eq!(rp.reflection_probe.resolution, 512);
        assert!((rp.reflection_probe.blend_distance - 2.5).abs() < 1e-5);

        let rc = restored.node_by_id(cam_id).unwrap();
        assert!(rc.camera.orthographic);
        assert!((rc.camera.ortho_size - 12.5).abs() < 1e-5);
        assert_eq!(rc.camera.clear_color, [0.2, 0.3, 0.4]);
        assert_eq!(rc.camera.priority, 7);

        let ra = restored.node_by_id(aud_id).unwrap();
        assert!((ra.audio.min_distance - 3.5).abs() < 1e-5);
        assert_eq!(ra.audio.rolloff_mode, 2);
        assert!((ra.audio.spatial_blend - 0.45).abs() < 1e-5);

        let rv = restored.node_by_id(vfx_id).unwrap();
        assert_eq!(rv.particles.emitter_shape, 3);
        assert!(rv.particles.local_space);
        assert_eq!(rv.particles.blend_mode, 1);
        assert_eq!(rv.particles.max_particles, 1024);

        let rcb = restored.node_by_id(cube_id).unwrap();
        assert_eq!(rcb.physics.freeze_position, [true, false, true]);
        assert_eq!(rcb.physics.freeze_rotation, [false, true, true]);
    }

    #[test]
    fn legacy_environment_settings_with_gi_fields_deserializes_cleanly() {
        let json = r#"{"sky_mode":1,"time_of_day":12.0,"sun_angle":45.0,"turbidity":2.0,"atmosphere":0.5,"gi_intensity":1.5,"sdfgi":{"enabled":true,"preset":3},"sdf":{"enabled":true},"exposure":1.0,"fog_enabled":false,"fog_color":[0.7,0.8,0.9],"fog_density":0.01}"#;
        let parsed: EnvironmentSettings = serde_json::from_str(json).expect("legacy json");
        assert_eq!(parsed.sky_mode, 1);
        assert!((parsed.exposure - 1.0).abs() < 1e-6);
        assert!(!parsed.volumetric_fog.enabled);
    }

    #[test]
    fn reorder_node_handles_upward_and_downward_sibling_drops() {
        let mut doc = SceneDocument::from_template("ReorderTest", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let parent = doc.add_node(NodeKind::Node3D, Some(env_id));
        let a = doc.add_node(NodeKind::Cube, Some(parent));
        let b = doc.add_node(NodeKind::Sphere, Some(parent));
        let c = doc.add_node(NodeKind::Cylinder, Some(parent));
        let d = doc.add_node(NodeKind::Capsule, Some(parent));
        assert_eq!(doc.children_of(Some(parent)), vec![a, b, c, d]);

        assert!(doc.reorder_node(a, parent, 2));
        assert_eq!(doc.children_of(Some(parent)), vec![b, a, c, d]);

        assert!(doc.reorder_node(b, parent, 4));
        assert_eq!(doc.children_of(Some(parent)), vec![a, c, d, b]);

        assert!(doc.reorder_node(a, parent, 1));
        assert_eq!(doc.children_of(Some(parent)), vec![a, c, d, b]);

        assert!(doc.reorder_node(b, parent, 0));
        assert_eq!(doc.children_of(Some(parent)), vec![b, a, c, d]);

        assert!(doc.reorder_node(d, parent, 1));
        assert_eq!(doc.children_of(Some(parent)), vec![b, d, a, c]);
    }

    #[test]
    fn is_effectively_locked_walks_ancestors_and_guards_cycles() {
        let mut doc = SceneDocument::from_template("LockTest", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let grandparent = doc.add_node(NodeKind::Node3D, Some(env_id));
        let parent = doc.add_node(NodeKind::Node3D, Some(grandparent));
        let child = doc.add_node(NodeKind::Cube, Some(parent));

        assert!(!doc.is_effectively_locked(grandparent));
        assert!(!doc.is_effectively_locked(parent));
        assert!(!doc.is_effectively_locked(child));
        assert!(!doc.is_effectively_locked(999_999));

        doc.node_by_id_mut(child).unwrap().locked = true;
        assert!(doc.is_effectively_locked(child));
        assert!(!doc.is_effectively_locked(parent));

        doc.node_by_id_mut(child).unwrap().locked = false;
        doc.node_by_id_mut(grandparent).unwrap().locked = true;
        assert!(doc.is_effectively_locked(grandparent));
        assert!(doc.is_effectively_locked(parent));
        assert!(doc.is_effectively_locked(child));

        doc.node_by_id_mut(grandparent).unwrap().locked = false;
        doc.node_by_id_mut(grandparent).unwrap().parent_id = Some(child);
        assert!(!doc.is_effectively_locked(child));
    }

    #[test]
    fn load_scene_preserves_explicit_back_cull_mode_over_stale_mesh_double_sided() {
        let unique = format!(
            "bbe_cull_mode_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let storage = StorageManager::new(root.clone());
        let proj = "CullProject";

        let mut doc = SceneDocument::from_template("CullScene", "empty_3d");
        let env_id = doc.environment_id().expect("env");
        let cube_id = doc.add_node(NodeKind::Cube, Some(env_id));
        {
            let cube = doc.node_by_id_mut(cube_id).unwrap();
            cube.mesh.double_sided = true;
            cube.material.cull_mode = CullMode::Back;
            cube.material.double_sided = false;
        }
        storage.save_scene(proj, "explicit_back", &doc).unwrap();
        let loaded = storage.load_scene(proj, "explicit_back").unwrap();
        let loaded_cube = loaded.node_by_id(cube_id).unwrap();
        assert_eq!(loaded_cube.material.cull_mode, CullMode::Back);
        assert!(!loaded_cube.material.double_sided);

        let scene_path = storage.scene_path(proj, "legacy_missing_cull");
        let mut raw_val: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        for node_val in raw_val["nodes"].as_array_mut().unwrap() {
            if node_val["id"].as_u64() == Some(cube_id as u64) {
                node_val["material"].as_object_mut().unwrap().remove("cull_mode");
            }
        }
        std::fs::write(&scene_path, serde_json::to_string_pretty(&raw_val).unwrap()).unwrap();
        let migrated = storage.load_scene(proj, "legacy_missing_cull").unwrap();
        let migrated_cube = migrated.node_by_id(cube_id).unwrap();
        assert_eq!(migrated_cube.material.cull_mode, CullMode::Disabled);
        assert!(migrated_cube.material.double_sided);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn collider_props_default_collision_mask_matches_physics() {
        assert_eq!(ColliderProps::default().collision_mask, 0xFFFF_FFFF);
    }

    #[test]
    fn project_settings_physics_layer_matrix_is_symmetric_and_backward_compatible() {
        let legacy: ProjectSettings =
            serde_json::from_str(r#"{"app_name":"Legacy","gravity_y":-9.81}"#).unwrap();
        assert_eq!(legacy.layer_name(1), "Default");
        assert_eq!(legacy.layer_name(3), "Player");
        assert!(legacy.layers_collide(2, 3));
        assert_eq!(legacy.collision_matrix_mask_for_layer(3), 0xFFFF_FFFF);

        let mut ps = ProjectSettings::default();
        ps.set_layers_collide(2, 3, false);
        assert!(!ps.layers_collide(2, 3));
        assert!(!ps.layers_collide(3, 2));
        assert_eq!(ps.collision_matrix_mask_for_layer(3) & (1 << 3), 0);
        assert_eq!(ps.collision_matrix_mask_for_layer(4) & (1 << 2), 0);

        ps.set_all_layer_collisions(false);
        assert!(!ps.layers_collide(0, 0));
        assert_eq!(ps.collision_matrix_mask_for_layer(1), 0);

        ps.set_all_layer_collisions(true);
        assert!(ps.layers_collide(0, 0));
        assert!(ps.layers_collide(2, 3));
    }

    #[test]
    fn bone_props_inverse_bind_matrix_defaults_and_roundtrips() {
        let legacy_json = r#"{"bone_index":2,"parent_bone_index":1,"length":0.5,"bind_position":[1.0,2.0,3.0],"bind_rotation_deg":[0.0,90.0,0.0],"bind_scale":[1.0,1.0,1.0]}"#;
        let legacy: BoneProps = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy.inverse_bind_matrix, default_identity_mat4());
        assert_eq!(legacy.bone_index, 2);
        assert_eq!(legacy.parent_bone_index, 1);

        let custom_mat = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 2.0, 0.0, 0.0,
            0.0, 0.0, 3.0, 0.0,
            4.0, 5.0, 6.0, 1.0,
        ];
        let mut custom = BoneProps::default();
        custom.bone_index = 4;
        custom.inverse_bind_matrix = custom_mat;

        let encoded = serde_json::to_string(&custom).unwrap();
        let decoded: BoneProps = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);
        assert_eq!(decoded.inverse_bind_matrix, custom_mat);
    }

    #[test]
    fn project_settings_empty_json_matches_default() {
        let parsed: ProjectSettings = serde_json::from_str("{}").unwrap();
        let expected = ProjectSettings::default();
        assert_eq!(parsed, expected);
        assert!((parsed.gravity_y - (-9.81)).abs() < 1e-6);
        assert_eq!(parsed.solver_iterations, 8);
        assert_eq!(parsed.fixed_timestep_hz, 60);
        assert!(parsed.default_colliders_on_primitives);
        assert!(!parsed.ccd_default);
        assert_eq!(parsed.target_fps, 60);
        assert!(parsed.shadows_enabled);
        assert_eq!(parsed.shadow_resolution, 1024);
    }

    #[test]
    fn scene_delta_undo_stack_multi_step_round_trip() {
        let mut stack = UndoStack::with_max_steps(16);
        assert!(stack.is_empty());
        assert_eq!(stack.len(), 0);

        let s0 = SceneDocument::from_template("DeltaUndoTest", "3D");

        let mut s1 = s0.clone();
        let added_id = s1.add_node(NodeKind::Cube, None);
        stack.push(s0.clone());
        assert_eq!(stack.len(), 1);
        assert!(stack.can_undo());
        assert!(!stack.can_redo());
        assert!(stack.is_dirty());

        let mut s2 = s1.clone();
        {
            let node = s2.node_by_id_mut(added_id).unwrap();
            node.transform.position = [3.5, 1.25, -4.0];
            node.material.base_color = [0.9, 0.2, 0.1];
            node.material.roughness = 0.2;
        }
        let edit_delta = SceneDelta::diff(&s1, &s2);
        assert!(edit_delta.added_nodes.is_empty());
        assert!(edit_delta.removed_nodes.is_empty());
        assert_eq!(edit_delta.modified_nodes.len(), 1);
        assert!(edit_delta.node_order.is_none());
        assert_eq!(edit_delta.apply_forward(&s1), s2);
        assert_eq!(edit_delta.apply_backward(&s2), s1);
        stack.push(s1.clone());

        let mut s3 = s2.clone();
        s3.environment.fog_enabled = true;
        s3.environment.fog_density = 0.04;
        s3.environment.sky_mode = 2;
        s3.environment.exposure = 1.25;
        stack.push(s2.clone());

        let mut s4 = s3.clone();
        assert!(s4.delete_node(added_id));
        stack.push(s3.clone());
        assert_eq!(stack.len(), 4);

        let cur = stack.undo(s4.clone()).unwrap();
        assert_eq!(cur, s3);
        let cur = stack.undo(cur).unwrap();
        assert_eq!(cur, s2);
        let cur = stack.undo(cur).unwrap();
        assert_eq!(cur, s1);
        let cur = stack.undo(cur).unwrap();
        assert_eq!(cur, s0);
        assert!(!stack.can_undo());
        assert!(stack.can_redo());

        let cur = stack.redo(cur).unwrap();
        assert_eq!(cur, s1);
        let cur = stack.redo(cur).unwrap();
        assert_eq!(cur, s2);
        let cur = stack.redo(cur).unwrap();
        assert_eq!(cur, s3);
        let cur = stack.redo(cur).unwrap();
        assert_eq!(cur, s4);
        assert!(stack.can_undo());
        assert!(!stack.can_redo());
    }

    #[test]
    fn atomic_save_and_load_scene_round_trip() {
        let unique = format!(
            "bbe_atomic_scene_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let storage = StorageManager::new(root.clone());
        let proj = "AtomicProject";

        let mut doc = SceneDocument::from_template("AtomicScene", "3D");
        let cube_id = doc.add_node(NodeKind::Cube, None);
        {
            let cube = doc.node_by_id_mut(cube_id).unwrap();
            cube.transform.position = [2.0, 4.0, 6.0];
            cube.material.base_color = [0.2, 0.6, 0.9];
            cube.custom_properties
                .insert("tag".to_string(), "hero".to_string());
        }
        doc.environment.fog_enabled = true;

        storage.save_scene(proj, "main", &doc).unwrap();
        let raw_json = std::fs::read_to_string(storage.scene_path(proj, "main")).unwrap();
        assert!(!raw_json.contains("\"wind_zone\""));
        assert!(!raw_json.contains("\"decal\""));

        let loaded = storage.load_scene(proj, "main").unwrap();
        assert_eq!(loaded.name, doc.name);
        assert_eq!(loaded.next_node_id, doc.next_node_id);
        assert_eq!(loaded.environment, doc.environment);
        assert_eq!(loaded.post_process, doc.post_process);
        assert_eq!(loaded.nodes, doc.nodes);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn non_finite_float_sanitization_round_trips_json() {
        let mut doc = SceneDocument::from_template("SanitizeScene", "3D");
        let bone_id = doc.add_node(NodeKind::Bone3D, None);
        {
            let node = doc.node_by_id_mut(bone_id).unwrap();
            node.transform.position = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
            node.transform.scale = [f32::NAN, 2.0, f32::INFINITY];
            node.bone.inverse_bind_matrix[0] = f32::NAN;
            node.bone.inverse_bind_matrix[1] = f32::INFINITY;
            node.bone.inverse_bind_matrix[15] = f32::NEG_INFINITY;
            let mut clip = AnimationClipEntry::new_empty("anm_01".to_string(), "Walk");
            clip.duration_secs = f32::NAN;
            clip.tracks.push(AnimTrackData {
                target_node_id: Some(bone_id),
                target_name: node.name.clone(),
                keyframes: vec![AnimKeyframeData {
                    frame: 0,
                    position: [f32::INFINITY, 1.0, f32::NAN],
                    rotation_deg: [f32::NEG_INFINITY, 0.0, 0.0],
                    scale: [f32::NAN, f32::INFINITY, 1.0],
                    easing: AnimEasing::Linear,
                    ..Default::default()
                }],
                expanded: true,
            });
            node.animation_player.clips.push(clip);
        }
        doc.environment.exposure = f32::NAN;
        doc.post_process.bloom_intensity = f32::INFINITY;

        let encoded = doc.to_json_pretty().expect("serialize sanitized scene");
        let decoded: SceneDocument =
            serde_json::from_str(&encoded).expect("round-trip sanitized scene");
        let decoded_node = decoded.node_by_id(bone_id).unwrap();
        assert_eq!(decoded_node.transform.position, [0.0, 0.0, 0.0]);
        assert_eq!(decoded_node.transform.scale, [1.0, 2.0, 1.0]);
        assert_eq!(decoded_node.bone.inverse_bind_matrix[0], 1.0);
        assert_eq!(decoded_node.bone.inverse_bind_matrix[1], 0.0);
        assert_eq!(decoded_node.bone.inverse_bind_matrix[15], 1.0);
        assert_eq!(decoded_node.animation_player.clips[0].duration_secs, 0.0);
        assert_eq!(
            decoded_node.animation_player.clips[0].tracks[0].keyframes[0].scale,
            [1.0, 1.0, 1.0]
        );
        assert!(decoded.environment.exposure.is_finite());
        assert!(decoded.post_process.bloom_intensity.is_finite());

        let mut settings = ProjectSettings::default();
        settings.shadow_distance = f32::NAN;
        settings.gravity_y = f32::NEG_INFINITY;
        settings.sanitize_non_finite_floats();
        assert!(settings.shadow_distance.is_finite());
        assert!(settings.gravity_y.is_finite());
    }

    #[test]
    fn occupied_anim_ids_triggers_undo_push() {
        let mut stack = UndoStack::new();
        let s0 = SceneDocument::from_template("AnimUndo", "3D");
        stack.push(s0.clone());
        assert_eq!(stack.len(), 1);

        let mut s1 = s0.clone();
        s1.occupied_anim_ids.insert("anm_deadbeef".to_string());
        stack.push(s1.clone());
        assert_eq!(stack.len(), 2);

        let mut s2 = s1.clone();
        s2.occupied_anim_ids.insert("anm_cafebabe".to_string());
        let restored = stack.undo(s2).expect("undo occupied_anim_ids change");
        assert!(restored.occupied_anim_ids.contains("anm_deadbeef"));
        assert!(!restored.occupied_anim_ids.contains("anm_cafebabe"));
    }

    #[test]
    fn bone_rest_local_matrix_preserves_shear_and_step_easing_switches_at_boundary() {
        let mut doc = SceneDocument::from_template("ShearRig", "3D");
        let skel_id = doc.add_node(NodeKind::Skeleton3D, None);
        let bone_id = doc.add_node(NodeKind::Bone3D, Some(skel_id));
        let sheared = Mat4::from_cols(
            Vec4::new(1.0, 0.35, 0.0, 0.0),
            Vec4::new(0.25, 1.2, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 0.9, 0.0),
            Vec4::new(0.5, 1.0, -0.2, 1.0),
        );
        let (bt, br, bs) = ([0.5, 1.0, -0.2], [0.0, 0.0, 15.0], [1.0, 1.2, 0.9]);
        if let Some(b) = doc.node_by_id_mut(bone_id) {
            b.transform.position = bt;
            b.transform.rotation_deg = br;
            b.transform.scale = bs;
            b.bone.bind_position = bt;
            b.bone.bind_rotation_deg = br;
            b.bone.bind_scale = bs;
            b.bone.rest_local_matrix = Some(sheared.to_cols_array());
        }
        let wm_rest = doc.world_matrix(bone_id);
        for (a, b) in wm_rest.to_cols_array().iter().zip(sheared.to_cols_array().iter()) {
            assert!((a - b).abs() < 1e-5);
        }
        if let Some(b) = doc.node_by_id_mut(bone_id) {
            b.transform.position = [2.0, 3.0, 4.0];
        }
        let wm_anim = doc.world_matrix(bone_id);
        assert!((wm_anim.w_axis.x - 2.0).abs() < 1e-5);
        assert!((wm_anim.w_axis.y - 3.0).abs() < 1e-5);

        let track = AnimTrackData {
            target_node_id: Some(bone_id),
            target_name: "Bone".to_string(),
            keyframes: vec![
                AnimKeyframeData {
                    frame: 0,
                    position: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    easing: AnimEasing::Step,
                    ..Default::default()
                },
                AnimKeyframeData {
                    frame: 10,
                    position: [1.0, 2.0, 3.0],
                    rotation_deg: [0.0, 45.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    easing: AnimEasing::Step,
                    ..Default::default()
                },
                AnimKeyframeData {
                    frame: 20,
                    position: [4.0, 5.0, 6.0],
                    rotation_deg: [0.0, 90.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    easing: AnimEasing::Step,
                    ..Default::default()
                },
            ],
            expanded: true,
        };
        let (p_mid, _, _) = track.sample_at_frame(5.0).unwrap();
        assert!((p_mid[0] - 0.0).abs() < 1e-5);
        let (p_b, _, _) = track.sample_at_frame(10.0).unwrap();
        assert!((p_b[0] - 1.0).abs() < 1e-5);
        assert!((p_b[1] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn attach_node_to_bone_snap_preserves_world_scale_on_scaled_rig() {
        let mut doc = SceneDocument::default();
        let env = doc.add_node(NodeKind::Environment, None);
        let rig = doc.add_node(NodeKind::Node3D, Some(env));
        if let Some(r) = doc.node_by_id_mut(rig) {
            r.transform.scale = [21.102, 21.102, 21.102];
        }
        let skel = doc.add_node(NodeKind::Skeleton3D, Some(rig));
        let hand = doc.add_node(NodeKind::Bone3D, Some(skel));
        if let Some(b) = doc.node_by_id_mut(hand) {
            b.name = "Bip01 R Hand".to_string();
            b.transform.position = [0.02, 0.04, 0.01];
        }
        let bat = doc.add_node(NodeKind::Mesh3D, Some(env));
        if let Some(n) = doc.node_by_id_mut(bat) {
            n.name = "BaseballBat".to_string();
            n.transform.position = [5.0, 2.0, -3.0];
            n.transform.scale = [1.0, 1.0, 1.0];
        }
        assert!(doc.attach_node_to_bone(bat, hand, true));
        let bat_world = doc.world_transform(bat);
        let hand_world = doc.world_transform(hand);
        for axis in 0..3 {
            assert!((bat_world.position[axis] - hand_world.position[axis]).abs() < 1e-3);
            assert!((bat_world.scale[axis] - 1.0).abs() < 1e-3);
        }
    }
    #[test]
    fn anim_track_sample_at_time_preserves_native_slerp_and_cubic_spline() {
        let q0 = [0.0f32, 0.0, 0.0, 1.0];
        let half_angle = std::f32::consts::FRAC_PI_4;
        let q1_neg = [0.0f32, -half_angle.sin(), 0.0, -half_angle.cos()];
        let track = AnimTrackData {
            target_node_id: Some(7),
            target_name: "Bone".to_string(),
            keyframes: vec![
                AnimKeyframeData {
                    frame: 0,
                    position: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    easing: AnimEasing::Linear,
                    time_secs: Some(0.0),
                    rotation_quat: Some(q0),
                    ..Default::default()
                },
                AnimKeyframeData {
                    frame: 4,
                    position: [1.0, 0.0, 0.0],
                    rotation_deg: [0.0, 90.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    easing: AnimEasing::Linear,
                    time_secs: Some(0.125),
                    rotation_quat: Some(q1_neg),
                    ..Default::default()
                },
            ],
            expanded: true,
        };
        let (pos_mid, q_mid, _) = track.sample_at_time(0.0625, 30).unwrap();
        assert!((pos_mid[0] - 0.5).abs() < 1e-5);
        let expected_half = (std::f32::consts::FRAC_PI_4 * 0.5).sin();
        assert!((q_mid[1].abs() - expected_half).abs() < 1e-4);

        let cubic_track = AnimTrackData {
            target_node_id: Some(8),
            target_name: "SplineBone".to_string(),
            keyframes: vec![
                AnimKeyframeData {
                    frame: 0,
                    position: [0.0, 0.0, 0.0],
                    easing: AnimEasing::CubicSpline,
                    time_secs: Some(0.0),
                    out_tangent_pos: Some([0.0, 4.0, 0.0]),
                    ..Default::default()
                },
                AnimKeyframeData {
                    frame: 30,
                    position: [1.0, 0.0, 0.0],
                    easing: AnimEasing::CubicSpline,
                    time_secs: Some(1.0),
                    in_tangent_pos: Some([0.0, -4.0, 0.0]),
                    ..Default::default()
                },
            ],
            expanded: true,
        };
        let (p_cubic, _, _) = cubic_track.sample_at_time(0.5, 30).unwrap();
        assert!((p_cubic[0] - 0.5).abs() < 1e-5);
        assert!((p_cubic[1] - 1.0).abs() < 1e-5);
    }


    #[test]
    fn pbr_surface_presets_and_depth_fields_roundtrip_and_sanitize() {
        for preset in PbrSurfacePreset::ALL {
            let mut m = MaterialProps::default();
            m.apply_surface_preset(preset);
            let json = serde_json::to_string(&m).expect("serialize");
            let back: MaterialProps = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(m, back);
        }
        let mut foliage = MaterialProps::default();
        foliage.apply_surface_preset(PbrSurfacePreset::FoliageCutout);
        assert_eq!(foliage.alpha_mode, 1);
        assert!(foliage.foliage_wind_sway > 0.5);
        assert!(foliage.subsurface > 0.4);
        assert_eq!(foliage.cull_mode, CullMode::Disabled);

        let mut glass = MaterialProps::default();
        glass.apply_surface_preset(PbrSurfacePreset::Glass);
        assert!(glass.transmission > 0.8);
        assert_eq!(glass.alpha_mode, 2);

        let mut node = SceneNode::new(1, None, NodeKind::Cube, "Probe");
        node.material.clearcoat = f32::NAN;
        node.material.clearcoat_roughness = f32::INFINITY;
        node.material.subsurface = f32::NAN;
        node.material.transmission = f32::NEG_INFINITY;
        node.material.anisotropy = f32::NAN;
        node.material.foliage_wind_sway = f32::NAN;
        node.material.detail_scale = f32::NAN;
        node.material.detail_strength = f32::NAN;
        node.sanitize_non_finite_floats();
        assert_eq!(node.material.clearcoat, 0.0);
        assert_eq!(node.material.clearcoat_roughness, 0.1);
        assert_eq!(node.material.subsurface, 0.0);
        assert_eq!(node.material.transmission, 0.0);
        assert_eq!(node.material.anisotropy, 0.0);
        assert_eq!(node.material.foliage_wind_sway, 0.0);
        assert_eq!(node.material.detail_scale, 8.0);
        assert_eq!(node.material.detail_strength, 0.0);
    }

    #[test]
    fn volumetric_clouds_and_smoke_node_serde_and_presets() {
        let env: EnvironmentSettings = serde_json::from_str("{}").unwrap();
        assert!(!env.volumetric_clouds.enabled);
        assert!((env.volumetric_clouds.object_interaction - 1.0).abs() < 1e-5);

        let mut vc = env.volumetric_clouds.clone();
        vc.apply_preset(1);
        assert_eq!(vc.preset, 1);
        assert!(vc.base_altitude < 2.0);
        assert!(vc.object_interaction > 1.2);

        let mut node = SceneNode::new(99, None, NodeKind::VolumetricCloud3D, "Smoke".to_string());
        assert_eq!(node.kind, NodeKind::VolumetricCloud3D);
        assert_eq!(node.volumetric_cloud.shape, 0);
        node.volumetric_cloud.apply_preset(2);
        assert_eq!(node.volumetric_cloud.shape, 1);
        let json = serde_json::to_string(&node).unwrap();
        let parsed: SceneNode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.volumetric_cloud, node.volumetric_cloud);
    }
    #[test]
    fn custom_dir_validation_and_platform_targets_persist() {
        let root = std::env::temp_dir().join(format!(
            "bbe_tier_a_model_test_{}",
            std::process::id()
        ));
        let custom_parent = root.join("custom_games");
        let _ = std::fs::remove_dir_all(&root);
        let storage = StorageManager::new(root.clone());

        assert!(storage.validate_new_project_name("", None).is_err());
        assert!(storage.validate_new_project_name("bad/name", None).is_err());
        assert!(storage.validate_new_project_name("HotelHorror", Some(&custom_parent)).is_ok());

        let settings = storage
            .create_project_with_options("HotelHorror", "empty_3d", Some(&custom_parent), true, false)
            .expect("create custom dir project");
        assert!(settings.target_desktop);
        assert!(!settings.target_android);
        assert!(!settings.input_map.is_empty());

        // Duplicate name (case-insensitive) must fail validation
        assert!(storage.validate_new_project_name("hotelhorror", Some(&custom_parent)).is_err());
        assert!(storage.validate_new_project_name("HotelHorror", None).is_err());

        // Custom directory project appears in list_projects and resolves to custom_parent
        assert_eq!(storage.project_dir("HotelHorror"), custom_parent.join("HotelHorror"));
        assert!(storage.list_projects().contains(&"HotelHorror".to_string()));
        let reloaded = storage.load_project_settings("HotelHorror");
        assert!(reloaded.target_desktop);
        assert!(!reloaded.target_android);

        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn gi_preset_apply_and_detect_round_trip() {
        let mut gi = GlobalIlluminationSettings::default();
        for &preset in GiPreset::SELECTABLE {
            gi.apply_preset(preset);
            assert!(gi.enabled, "preset {:?} should enable GI", preset);
            assert_eq!(
                gi.detect_preset(),
                preset,
                "detect_preset should match applied preset {:?}",
                preset
            );
        }
        gi.intensity = 1.77;
        assert_eq!(gi.detect_preset(), GiPreset::Custom);
    }
}
