use bbe_core::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) fn srgb_to_linear_channel(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn srgb_to_linear_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        srgb_to_linear_channel(rgb[0]),
        srgb_to_linear_channel(rgb[1]),
        srgb_to_linear_channel(rgb[2]),
    ]
}

#[repr(u32)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum PrimitiveShape {
    Cube = 0,
    Sphere = 1,
    Plane = 2,
    Cylinder = 5,
    Capsule = 6,
}

impl PrimitiveShape {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Sphere,
            2 => Self::Plane,
            5 => Self::Cylinder,
            6 => Self::Capsule,
            _ => Self::Cube,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum MaterialCullMode {
    #[default]
    Back,
    Front,
    Disabled,
}

impl MaterialCullMode {
    pub fn sort_key(self) -> u8 {
        match self {
            Self::Back => 0,
            Self::Front => 1,
            Self::Disabled => 2,
        }
    }

    pub fn flipped_for_negative_scale(self) -> Self {
        match self {
            Self::Back => Self::Front,
            Self::Front => Self::Back,
            Self::Disabled => Self::Disabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CpuMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[u8; 4]>,
    pub bind_positions: Vec<[f32; 3]>,
    pub bind_normals: Vec<[f32; 3]>,
}

impl CpuMesh {
    pub fn has_skin(&self) -> bool {
        !self.skin_joints.is_empty()
            && self.skin_joints.len() == self.positions.len()
            && self.skin_weights.len() == self.positions.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveSceneObject {
    pub id: u64,
    pub shape: PrimitiveShape,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub world_matrix: Option<[[f32; 4]; 4]>,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub mesh_path: Option<String>,
    pub opacity: f32,
    pub alpha_mode: u32,
    pub alpha_cutoff: f32,
    pub cull_mode: MaterialCullMode,
    pub double_sided: bool,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
    pub transparency: f32,
    pub visibility_range_begin: f32,
    pub visibility_range_end: f32,
    pub lod_bias: f32,
    pub extra_cull_margin: f32,
    pub render_layers: u32,
    pub skeleton_id: Option<u32>,
    pub water_wave_height: f32,
    pub water_phase: f32,
}

impl LiveSceneObject {
    pub fn effective_cull_mode(&self) -> MaterialCullMode {
        if self.cull_mode != MaterialCullMode::Back {
            self.cull_mode
        } else if self.double_sided {
            MaterialCullMode::Disabled
        } else {
            MaterialCullMode::Back
        }
    }

    pub fn effective_opacity(&self) -> f32 {
        self.opacity.clamp(0.0, 1.0) * (1.0 - self.transparency.clamp(0.0, 1.0))
    }

    pub fn is_fully_transparent(&self) -> bool {
        self.transparency >= 0.999
    }

    pub fn effective_alpha_mode(&self) -> u32 {
        let base = self.alpha_mode.min(2);
        if self.transparency > 0.001 && base == 0 {
            2
        } else {
            base
        }
    }
}

impl Default for LiveSceneObject {
    fn default() -> Self {
        Self {
            id: 0,
            shape: PrimitiveShape::Cube,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            world_matrix: None,
            base_color: [0.8, 0.8, 0.8],
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0, 0.0, 0.0],
            mesh_path: None,
            opacity: 1.0,
            alpha_mode: 0,
            alpha_cutoff: 0.5,
            cull_mode: MaterialCullMode::Back,
            double_sided: false,
            cast_shadows: true,
            receive_shadows: true,
            transparency: 0.0,
            visibility_range_begin: 0.0,
            visibility_range_end: 0.0,
            lod_bias: 1.0,
            extra_cull_margin: 0.0,
            render_layers: 1,
            skeleton_id: None,
            water_wave_height: 0.0,
            water_phase: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveLight {
    pub id: u64,
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub direction: [f32; 3],
    pub spot_angle_deg: f32,
    pub inner_cone_cos: f32,
    pub is_lite: bool,
    pub cast_shadows: bool,
    pub shadow_bias: f32,
    pub shadow_range: f32,
    pub shadow_resolution: u16,
    pub area_shape: u8,
    pub area_width: f32,
    pub area_height: f32,
    pub area_two_sided: bool,
    pub area_specular_scale: f32,
    pub area_right: [f32; 3],
}

impl Default for LiveLight {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 2.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            range: 10.0,
            direction: [0.0, -1.0, 0.0],
            spot_angle_deg: 0.0,
            inner_cone_cos: -1.0,
            is_lite: false,
            cast_shadows: false,
            shadow_bias: 0.002,
            shadow_range: 0.0,
            shadow_resolution: 512,
            area_shape: 0,
            area_width: 2.0,
            area_height: 1.0,
            area_two_sided: false,
            area_specular_scale: 1.0,
            area_right: [1.0, 0.0, 0.0],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveReflectionProbe {
    pub id: u64,
    pub position: [f32; 3],
    pub box_size: [f32; 3],
    pub intensity: f32,
    pub box_projection: bool,
    pub interior: bool,
    pub blend_distance: f32,
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
}

impl Default for LiveReflectionProbe {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 2.0, 0.0],
            box_size: [10.0, 6.0, 10.0],
            intensity: 1.0,
            box_projection: true,
            interior: false,
            blend_distance: 1.5,
            sky_color: [0.65, 0.78, 0.95],
            ground_color: [0.22, 0.21, 0.20],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveFogVolume {
    pub id: u64,
    pub position: [f32; 3],
    pub extents: [f32; 3],
    pub density: f32,
    pub albedo: [f32; 3],
    pub emission: [f32; 3],
    pub edge_fade: f32,
}

impl Default for LiveFogVolume {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 2.0, 0.0],
            extents: [8.0, 4.0, 8.0],
            density: 0.35,
            albedo: [0.82, 0.88, 0.96],
            emission: [0.0, 0.0, 0.0],
            edge_fade: 0.25,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveVolumetricCloudVolume {
    pub id: u64,
    pub position: [f32; 3],
    pub extents: [f32; 3],
    pub shape: u32,
    pub density: f32,
    pub coverage: f32,
    pub scale: f32,
    pub edge_softness: f32,
    pub swirl_speed: f32,
    pub swirl_phase: f32,
    pub form_progress: f32,
    pub object_interaction: f32,
    pub color: [f32; 3],
}

impl Default for LiveVolumetricCloudVolume {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 1.8, 0.0],
            extents: [3.6, 2.6, 3.6],
            shape: 0,
            density: 2.2,
            coverage: 0.72,
            scale: 0.42,
            edge_softness: 0.35,
            swirl_speed: 1.4,
            swirl_phase: 0.0,
            form_progress: 1.0,
            object_interaction: 1.45,
            color: [0.88, 0.90, 0.93],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveDecal {
    pub id: u64,
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub size: [f32; 3],
    pub color: [f32; 3],
    pub opacity: f32,
    pub fade_angle_deg: f32,
    pub pattern: u8,
}

impl Default for LiveDecal {
    fn default() -> Self {
        Self {
            id: 0,
            position: [0.0, 0.0, 0.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            size: [2.0, 1.0, 2.0],
            color: [0.95, 0.85, 0.25],
            opacity: 0.9,
            fade_angle_deg: 45.0,
            pattern: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct PositionVertex {
    pub pos: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AttributeVertex {
    pub normal: [f32; 3],
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub uv: [f32; 2],
    pub flags: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct SkinVertex {
    pub joints: [u16; 4],
    pub weights: [u8; 4],
}

pub struct SplitMesh {
    pub positions: Vec<PositionVertex>,
    pub attributes: Vec<AttributeVertex>,
    pub skin_vertices: Vec<SkinVertex>,
    pub indices: Vec<u32>,
}

pub fn encode_vertex_flags(receive_shadows: bool, has_uv: bool) -> f32 {
    let mut bits = 0u32;
    if receive_shadows {
        bits |= 1;
    }
    if has_uv {
        bits |= 2;
    }
    bits as f32
}

fn safe_scale_axis(v: f32) -> f32 {
    if v.abs() < 1e-6 {
        if v < 0.0 { -1e-6 } else { 1e-6 }
    } else {
        v
    }
}

pub fn euler_deg_to_quat_yxz(rotation_deg: [f32; 3]) -> Quat {
    Quat::from_rotation_y(rotation_deg[1].to_radians())
        * Quat::from_rotation_x(rotation_deg[0].to_radians())
        * Quat::from_rotation_z(rotation_deg[2].to_radians())
}

pub(crate) fn object_transform_matrices(obj: &LiveSceneObject) -> (Mat4, Mat3, bool) {
    if let Some(cols) = obj.world_matrix {
        let model = Mat4::from_cols_array_2d(&cols);
        let m3 = Mat3::from_mat4(model);
        let det = m3.determinant();
        let normal_mat = if det.is_finite() && det.abs() > 1e-10 {
            m3.inverse().transpose()
        } else {
            Mat3::IDENTITY
        };
        let flip_winding = det.is_finite() && det < 0.0;
        return (model, normal_mat, flip_winding);
    }
    let sx = safe_scale_axis(obj.scale[0]);
    let sy = safe_scale_axis(obj.scale[1]);
    let sz = safe_scale_axis(obj.scale[2]);
    let scale = Vec3::new(sx, sy, sz);
    let rot = euler_deg_to_quat_yxz(obj.rotation_deg);
    let trans = Vec3::from_array(obj.position);
    let model = Mat4::from_scale_rotation_translation(scale, rot, trans);
    let normal_mat = Mat3::from_mat4(model).inverse().transpose();
    let flip_winding = (sx * sy * sz) < 0.0;
    (model, normal_mat, flip_winding)
}

fn push_tri(indices: &mut Vec<u32>, a: u32, b: u32, c: u32, flip_winding: bool) {
    if flip_winding {
        indices.extend_from_slice(&[a, c, b]);
    } else {
        indices.extend_from_slice(&[a, b, c]);
    }
}

impl SplitMesh {
    pub fn new() -> Self {
        Self {
            positions: Vec::new(),
            attributes: Vec::new(),
            skin_vertices: Vec::new(),
            indices: Vec::new(),
        }
    }

    pub fn append_sphere(
        &mut self,
        center: Vec3,
        radius: f32,
        rings: u32,
        sectors: u32,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
    ) {
        let base_vertex = self.positions.len() as u32;
        let flags = encode_vertex_flags(true, true);
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * core::f32::consts::PI;
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for s in 0..=sectors {
                let u = s as f32 / sectors as f32;
                let theta = u * core::f32::consts::TAU;
                let nx = sin_phi * theta.cos();
                let ny = cos_phi;
                let nz = sin_phi * theta.sin();
                let px = center.x + radius * nx;
                let py = center.y + radius * ny;
                let pz = center.z + radius * nz;

                self.positions.push(PositionVertex { pos: [px, py, pz] });
                self.attributes.push(AttributeVertex {
                    normal: [nx, ny, nz],
                    base_color,
                    metallic,
                    roughness,
                    emissive: [0.0, 0.0, 0.0],
                    uv: [u, v],
                    flags,
                });
            }
        }

        let stride = sectors + 1;
        for r in 0..rings {
            for s in 0..sectors {
                let i0 = base_vertex + r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                self.indices.push(i0);
                self.indices.push(i1);
                self.indices.push(i2);
                self.indices.push(i1);
                self.indices.push(i3);
                self.indices.push(i2);
            }
        }
    }

    pub fn append_box(
        &mut self,
        center: Vec3,
        half_extents: Vec3,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
    ) {
        let face_uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let flags = encode_vertex_flags(true, true);
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 1.0, 0.0],
                [
                    [-1.0, 1.0, -1.0],
                    [-1.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0],
                    [1.0, 1.0, -1.0],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [-1.0, -1.0, 1.0],
                    [-1.0, -1.0, -1.0],
                    [1.0, -1.0, -1.0],
                    [1.0, -1.0, 1.0],
                ],
            ),
            (
                [0.0, 0.0, 1.0],
                [
                    [-1.0, -1.0, 1.0],
                    [1.0, -1.0, 1.0],
                    [1.0, 1.0, 1.0],
                    [-1.0, 1.0, 1.0],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [1.0, -1.0, -1.0],
                    [-1.0, -1.0, -1.0],
                    [-1.0, 1.0, -1.0],
                    [1.0, 1.0, -1.0],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [1.0, -1.0, 1.0],
                    [1.0, -1.0, -1.0],
                    [1.0, 1.0, -1.0],
                    [1.0, 1.0, 1.0],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [-1.0, -1.0, -1.0],
                    [-1.0, -1.0, 1.0],
                    [-1.0, 1.0, 1.0],
                    [-1.0, 1.0, -1.0],
                ],
            ),
        ];

        for (normal, corners) in faces {
            let base = self.positions.len() as u32;
            for (ci, c) in corners.iter().enumerate() {
                self.positions.push(PositionVertex {
                    pos: [
                        center.x + c[0] * half_extents.x,
                        center.y + c[1] * half_extents.y,
                        center.z + c[2] * half_extents.z,
                    ],
                });
                self.attributes.push(AttributeVertex {
                    normal,
                    base_color,
                    metallic,
                    roughness,
                    emissive: [0.0, 0.0, 0.0],
                    uv: face_uvs[ci],
                    flags,
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    pub fn append_transformed_cube(&mut self, obj: &LiveSceneObject) {
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let flags = encode_vertex_flags(obj.receive_shadows, true);
        let face_uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 1.0, 0.0],
                [
                    [-0.5, 0.5, -0.5],
                    [-0.5, 0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [0.5, 0.5, -0.5],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [-0.5, -0.5, 0.5],
                    [-0.5, -0.5, -0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, -0.5, 0.5],
                ],
            ),
            (
                [0.0, 0.0, 1.0],
                [
                    [-0.5, -0.5, 0.5],
                    [0.5, -0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [0.5, -0.5, -0.5],
                    [-0.5, -0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                    [0.5, 0.5, -0.5],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [0.5, -0.5, 0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, 0.5, -0.5],
                    [0.5, 0.5, 0.5],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [-0.5, -0.5, -0.5],
                    [-0.5, -0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                    [-0.5, 0.5, -0.5],
                ],
            ),
        ];

        for (normal, corners) in faces {
            let base = self.positions.len() as u32;
            let wn = (normal_mat * Vec3::from_array(normal)).normalize_or_zero();
            for (ci, c) in corners.iter().enumerate() {
                let wp = model.transform_point3(Vec3::from_array(*c));
                self.positions.push(PositionVertex {
                    pos: wp.to_array(),
                });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: srgb_to_linear_rgb(obj.base_color),
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emissive: srgb_to_linear_rgb(obj.emissive),
                    uv: face_uvs[ci],
                    flags,
                });
            }
            push_tri(&mut self.indices, base, base + 1, base + 2, flip_winding);
            push_tri(&mut self.indices, base, base + 2, base + 3, flip_winding);
        }
    }

    pub fn append_transformed_sphere(&mut self, obj: &LiveSceneObject, rings: u32, sectors: u32) {
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let flags = encode_vertex_flags(obj.receive_shadows, true);
        let base_vertex = self.positions.len() as u32;
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * core::f32::consts::PI;
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for s in 0..=sectors {
                let u = s as f32 / sectors as f32;
                let theta = u * core::f32::consts::TAU;
                let local_n = Vec3::new(sin_phi * theta.cos(), cos_phi, sin_phi * theta.sin());
                let local_p = local_n * 0.5;
                let wp = model.transform_point3(local_p);
                let wn = (normal_mat * local_n).normalize_or_zero();

                self.positions.push(PositionVertex {
                    pos: wp.to_array(),
                });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: srgb_to_linear_rgb(obj.base_color),
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emissive: srgb_to_linear_rgb(obj.emissive),
                    uv: [u, v],
                    flags,
                });
            }
        }

        let stride = sectors + 1;
        for r in 0..rings {
            for s in 0..sectors {
                let i0 = base_vertex + r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                push_tri(&mut self.indices, i0, i1, i2, flip_winding);
                push_tri(&mut self.indices, i1, i3, i2, flip_winding);
            }
        }
    }

    pub fn append_transformed_plane(&mut self, obj: &LiveSceneObject) {
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let flags = encode_vertex_flags(obj.receive_shadows, true);
        let base = self.positions.len() as u32;
        let wn = (normal_mat * Vec3::Y).normalize_or_zero();
        let corners = [
            (Vec3::new(-0.5, 0.0, -0.5), [0.0, 0.0]),
            (Vec3::new(-0.5, 0.0, 0.5), [0.0, 1.0]),
            (Vec3::new(0.5, 0.0, 0.5), [1.0, 1.0]),
            (Vec3::new(0.5, 0.0, -0.5), [1.0, 0.0]),
        ];
        for (c, uv) in corners {
            let wp = model.transform_point3(c);
            self.positions.push(PositionVertex {
                pos: wp.to_array(),
            });
            self.attributes.push(AttributeVertex {
                normal: wn.to_array(),
                base_color: srgb_to_linear_rgb(obj.base_color),
                metallic: obj.metallic,
                roughness: obj.roughness,
                emissive: srgb_to_linear_rgb(obj.emissive),
                uv,
                flags,
            });
        }
        push_tri(&mut self.indices, base, base + 1, base + 2, flip_winding);
        push_tri(&mut self.indices, base, base + 2, base + 3, flip_winding);
    }

    pub fn append_transformed_cylinder(&mut self, obj: &LiveSceneObject, sectors: u32) {
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let flags = encode_vertex_flags(obj.receive_shadows, true);
        let radius = 0.5f32;
        let half_h = 0.5f32;

        let side_base = self.positions.len() as u32;
        for s_idx in 0..=sectors {
            let u = s_idx as f32 / sectors as f32;
            let theta = u * core::f32::consts::TAU;
            let cx = theta.cos();
            let cz = theta.sin();
            let wn = (normal_mat * Vec3::new(cx, 0.0, cz)).normalize_or_zero();
            for &(y, v) in &[(-half_h, 1.0f32), (half_h, 0.0f32)] {
                let wp = model.transform_point3(Vec3::new(cx * radius, y, cz * radius));
                self.positions.push(PositionVertex { pos: wp.to_array() });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: srgb_to_linear_rgb(obj.base_color),
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emissive: srgb_to_linear_rgb(obj.emissive),
                    uv: [u, v],
                    flags,
                });
            }
        }
        for s_idx in 0..sectors {
            let i0 = side_base + s_idx * 2;
            let i1 = i0 + 1;
            let i2 = i0 + 2;
            let i3 = i2 + 1;
            push_tri(&mut self.indices, i0, i1, i2, flip_winding);
            push_tri(&mut self.indices, i1, i3, i2, flip_winding);
        }

        for &(y, ny) in &[(half_h, 1.0f32), (-half_h, -1.0f32)] {
            let center_idx = self.positions.len() as u32;
            let wn = (normal_mat * Vec3::new(0.0, ny, 0.0)).normalize_or_zero();
            let wc = model.transform_point3(Vec3::new(0.0, y, 0.0));
            self.positions.push(PositionVertex { pos: wc.to_array() });
            self.attributes.push(AttributeVertex {
                normal: wn.to_array(),
                base_color: srgb_to_linear_rgb(obj.base_color),
                metallic: obj.metallic,
                roughness: obj.roughness,
                emissive: srgb_to_linear_rgb(obj.emissive),
                uv: [0.5, 0.5],
                flags,
            });
            for s_idx in 0..=sectors {
                let theta = (s_idx as f32 / sectors as f32) * core::f32::consts::TAU;
                let ct = theta.cos();
                let st = theta.sin();
                let wp = model.transform_point3(Vec3::new(ct * radius, y, st * radius));
                self.positions.push(PositionVertex { pos: wp.to_array() });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: srgb_to_linear_rgb(obj.base_color),
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emissive: srgb_to_linear_rgb(obj.emissive),
                    uv: [0.5 + ct * 0.5, 0.5 + st * 0.5],
                    flags,
                });
            }
            for s_idx in 0..sectors {
                let a = center_idx + 1 + s_idx;
                let b = center_idx + 2 + s_idx;
                if ny > 0.0 {
                    push_tri(&mut self.indices, center_idx, b, a, flip_winding);
                } else {
                    push_tri(&mut self.indices, center_idx, a, b, flip_winding);
                }
            }
        }
    }

    pub fn append_transformed_capsule(&mut self, obj: &LiveSceneObject, hemi_rings: u32, sectors: u32) {
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let flags = encode_vertex_flags(obj.receive_shadows, true);
        let radius = 0.35f32;
        let cyl_half = 0.35f32;
        let base_vertex = self.positions.len() as u32;
        let total_rings = hemi_rings * 2 + 1;

        for r in 0..=total_rings {
            let v_uv = r as f32 / total_rings as f32;
            let (ny, ring_r, y_offset) = if r <= hemi_rings {
                let v = r as f32 / hemi_rings as f32;
                let phi = v * core::f32::consts::FRAC_PI_2;
                (phi.cos(), phi.sin(), cyl_half + phi.cos() * radius)
            } else {
                let v = (r - hemi_rings - 1) as f32 / hemi_rings as f32;
                let phi = core::f32::consts::FRAC_PI_2 + v * core::f32::consts::FRAC_PI_2;
                (phi.cos(), phi.sin(), -cyl_half + phi.cos() * radius)
            };

            for s_idx in 0..=sectors {
                let u_uv = s_idx as f32 / sectors as f32;
                let theta = u_uv * core::f32::consts::TAU;
                let nx = ring_r * theta.cos();
                let nz = ring_r * theta.sin();
                let wp = model.transform_point3(Vec3::new(nx * radius, y_offset, nz * radius));
                let wn = (normal_mat * Vec3::new(nx, ny, nz)).normalize_or_zero();
                self.positions.push(PositionVertex { pos: wp.to_array() });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: srgb_to_linear_rgb(obj.base_color),
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                    emissive: srgb_to_linear_rgb(obj.emissive),
                    uv: [u_uv, v_uv],
                    flags,
                });
            }
        }

        let stride = sectors + 1;
        for r in 0..total_rings {
            for s_idx in 0..sectors {
                let i0 = base_vertex + r * stride + s_idx;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                push_tri(&mut self.indices, i0, i1, i2, flip_winding);
                push_tri(&mut self.indices, i1, i3, i2, flip_winding);
            }
        }
    }

    pub fn append_transformed_custom(&mut self, obj: &LiveSceneObject, custom: &CpuMesh) {
        if custom.positions.is_empty() || custom.indices.len() < 3 {
            return;
        }
        let (model, normal_mat, flip_winding) = object_transform_matrices(obj);
        let vert_count = custom.positions.len();
        let has_normals = custom.normals.len() == vert_count;
        let has_uvs = custom.uvs.len() == vert_count;
        let has_colors = custom.colors.len() == vert_count;
        let obj_lin_base = srgb_to_linear_rgb(obj.base_color);
        let flags = encode_vertex_flags(obj.receive_shadows, has_uvs);
        let mut computed_normals = if has_normals {
            Vec::new()
        } else {
            vec![Vec3::ZERO; vert_count]
        };
        if !has_normals {
            for tri in custom.indices.chunks_exact(3) {
                let i0 = tri[0] as usize;
                let i1 = tri[1] as usize;
                let i2 = tri[2] as usize;
                if i0 >= vert_count || i1 >= vert_count || i2 >= vert_count {
                    continue;
                }
                let p0 = Vec3::from_array(custom.positions[i0]);
                let p1 = Vec3::from_array(custom.positions[i1]);
                let p2 = Vec3::from_array(custom.positions[i2]);
                let fn_vec = (p1 - p0).cross(p2 - p0);
                computed_normals[i0] += fn_vec;
                computed_normals[i1] += fn_vec;
                computed_normals[i2] += fn_vec;
            }
        }
        let base_vertex = self.positions.len() as u32;
        for i in 0..vert_count {
            let wp = model.transform_point3(Vec3::from_array(custom.positions[i]));
            let local_n = if has_normals {
                Vec3::from_array(custom.normals[i])
            } else {
                computed_normals[i]
            };
            let wn = (normal_mat * local_n).normalize_or_zero();
            let final_n = if wn.length_squared() > 1e-8 {
                wn
            } else {
                Vec3::Y
            };
            let uv = if has_uvs {
                custom.uvs[i]
            } else {
                [0.0, 0.0]
            };
            self.positions.push(PositionVertex { pos: wp.to_array() });
            self.attributes.push(AttributeVertex {
                normal: final_n.to_array(),
                base_color: if has_colors {
                    let vc = custom.colors[i];
                    [
                        obj_lin_base[0] * vc[0],
                        obj_lin_base[1] * vc[1],
                        obj_lin_base[2] * vc[2],
                    ]
                } else {
                    obj_lin_base
                },
                metallic: obj.metallic,
                roughness: obj.roughness,
                emissive: srgb_to_linear_rgb(obj.emissive),
                uv,
                flags,
            });
        }
        for tri in custom.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 < vert_count && i1 < vert_count && i2 < vert_count {
                push_tri(
                    &mut self.indices,
                    base_vertex + tri[0],
                    base_vertex + tri[1],
                    base_vertex + tri[2],
                    flip_winding,
                );
            }
        }
    }

    pub fn build_local_custom(custom: &CpuMesh) -> Self {
        let mut mesh = Self::new();
        if custom.positions.is_empty() || custom.indices.len() < 3 {
            return mesh;
        }
        let vert_count = custom.positions.len();
        let is_skinned = custom.has_skin();
        let use_bind_positions = is_skinned
            && !custom.skin_joints.is_empty()
            && custom.bind_positions.len() == vert_count;
        let use_bind_normals = is_skinned
            && !custom.skin_joints.is_empty()
            && custom.bind_normals.len() == vert_count;
        let src_positions: &[[f32; 3]] = if use_bind_positions {
            &custom.bind_positions
        } else {
            &custom.positions
        };
        let src_normals: Option<&[[f32; 3]]> = if use_bind_normals {
            Some(&custom.bind_normals)
        } else if custom.normals.len() == vert_count {
            Some(&custom.normals)
        } else {
            None
        };
        let has_normals = src_normals.is_some();
        let has_uvs = custom.uvs.len() == vert_count;
        let has_colors = custom.colors.len() == vert_count;
        let flags = encode_vertex_flags(true, has_uvs);
        let mut computed_normals = if has_normals {
            Vec::new()
        } else {
            vec![Vec3::ZERO; vert_count]
        };
        if !has_normals {
            for tri in custom.indices.chunks_exact(3) {
                let i0 = tri[0] as usize;
                let i1 = tri[1] as usize;
                let i2 = tri[2] as usize;
                if i0 >= vert_count || i1 >= vert_count || i2 >= vert_count {
                    continue;
                }
                let p0 = Vec3::from_array(src_positions[i0]);
                let p1 = Vec3::from_array(src_positions[i1]);
                let p2 = Vec3::from_array(src_positions[i2]);
                let fn_vec = (p1 - p0).cross(p2 - p0);
                computed_normals[i0] += fn_vec;
                computed_normals[i1] += fn_vec;
                computed_normals[i2] += fn_vec;
            }
        }
        mesh.positions.reserve(vert_count);
        mesh.attributes.reserve(vert_count);
        if is_skinned {
            mesh.skin_vertices.reserve(vert_count);
        }
        for i in 0..vert_count {
            let local_n = if let Some(normals) = src_normals {
                Vec3::from_array(normals[i]).normalize_or_zero()
            } else {
                computed_normals[i].normalize_or_zero()
            };
            let final_n = if local_n.length_squared() > 1e-8 {
                local_n
            } else {
                Vec3::Y
            };
            let uv = if has_uvs {
                custom.uvs[i]
            } else {
                [0.0, 0.0]
            };
            mesh.positions.push(PositionVertex {
                pos: src_positions[i],
            });
            let vcol = if has_colors {
                custom.colors[i]
            } else {
                [1.0, 1.0, 1.0]
            };
            mesh.attributes.push(AttributeVertex {
                normal: final_n.to_array(),
                base_color: vcol,
                metallic: 1.0,
                roughness: 1.0,
                emissive: [0.0, 0.0, 0.0],
                uv,
                flags,
            });
            if is_skinned {
                mesh.skin_vertices.push(SkinVertex {
                    joints: custom.skin_joints[i],
                    weights: custom.skin_weights[i],
                });
            }
        }
        mesh.indices.reserve(custom.indices.len());
        for tri in custom.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 < vert_count && i1 < vert_count && i2 < vert_count {
                mesh.indices.extend_from_slice(&[tri[0], tri[1], tri[2]]);
            }
        }
        mesh
    }

    pub fn append_object_with_meshes(
        &mut self,
        obj: &LiveSceneObject,
        custom_meshes: &HashMap<String, Arc<CpuMesh>>,
    ) {
        if let Some(ref path) = obj.mesh_path {
            if let Some(custom) = custom_meshes.get(path) {
                if !custom.positions.is_empty() && custom.indices.len() >= 3 {
                    self.append_transformed_custom(obj, custom);
                    return;
                }
            }
        }
        match obj.shape {
            PrimitiveShape::Cube => self.append_transformed_cube(obj),
            PrimitiveShape::Sphere => self.append_transformed_sphere(obj, 24, 36),
            PrimitiveShape::Plane => self.append_transformed_plane(obj),
            PrimitiveShape::Cylinder => self.append_transformed_cylinder(obj, 28),
            PrimitiveShape::Capsule => self.append_transformed_capsule(obj, 10, 28),
        }
    }

    pub fn build_from_objects_with_meshes(
        objects: &[LiveSceneObject],
        custom_meshes: &HashMap<String, Arc<CpuMesh>>,
    ) -> Self {
        let mut mesh = Self::new();
        for obj in objects {
            mesh.append_object_with_meshes(obj, custom_meshes);
        }
        mesh
    }

    pub fn build_from_objects(objects: &[LiveSceneObject]) -> Self {
        let empty = HashMap::new();
        Self::build_from_objects_with_meshes(objects, &empty)
    }

    pub fn build_pbr_showcase() -> Self {
        let mut mesh = Self::new();

        mesh.append_box(
            Vec3::new(0.0, -0.25, 0.0),
            Vec3::new(14.0, 0.25, 14.0),
            [0.34, 0.36, 0.39],
            0.0,
            0.78,
        );

        mesh.append_box(
            Vec3::new(0.0, 0.35, -1.65),
            Vec3::new(5.2, 0.35, 0.85),
            [0.20, 0.22, 0.26],
            0.0,
            0.55,
        );

        let metals: [([f32; 3], f32); 5] = [
            ([1.00, 0.78, 0.34], 0.09),
            ([0.95, 0.56, 0.38], 0.22),
            ([0.91, 0.92, 0.94], 0.36),
            ([0.62, 0.66, 0.72], 0.54),
            ([0.48, 0.35, 0.24], 0.76),
        ];

        for (i, (color, roughness)) in metals.iter().enumerate() {
            let x = (i as f32 - 2.0) * 1.95;
            mesh.append_sphere(
                Vec3::new(x, 1.52, -1.65),
                0.82,
                40,
                64,
                *color,
                1.0,
                *roughness,
            );
        }

        let dielectrics: [([f32; 3], f32); 5] = [
            ([0.78, 0.11, 0.14], 0.10),
            ([0.10, 0.52, 0.30], 0.24),
            ([0.12, 0.30, 0.72], 0.40),
            ([0.86, 0.83, 0.76], 0.62),
            ([0.11, 0.12, 0.15], 0.85),
        ];

        for (i, (color, roughness)) in dielectrics.iter().enumerate() {
            let x = (i as f32 - 2.0) * 1.95;
            mesh.append_sphere(
                Vec3::new(x, 0.82, 1.15),
                0.82,
                40,
                64,
                *color,
                0.0,
                *roughness,
            );
        }

        mesh
    }
}

impl Default for SplitMesh {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AttributeVertex, CpuMesh, LiveLight, LiveSceneObject, PrimitiveShape, SkinVertex,
        SplitMesh, encode_vertex_flags, euler_deg_to_quat_yxz, srgb_to_linear_channel,
        srgb_to_linear_rgb,
    };
    use bbe_core::Vec3;
    use std::collections::HashMap;
    use std::sync::Arc;

    #[test]
    fn build_from_objects_generates_transformed_cube_sphere_and_plane() {
        let objects = [
            LiveSceneObject {
                id: 1,
                shape: PrimitiveShape::Plane,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [20.0, 1.0, 20.0],
                base_color: [0.3, 0.3, 0.3],
                metallic: 0.0,
                roughness: 0.8,
                emissive: [0.0, 0.0, 0.0],
                mesh_path: None,
                ..LiveSceneObject::default()
            },
            LiveSceneObject {
                id: 2,
                shape: PrimitiveShape::Cube,
                position: [2.0, 0.5, 0.0],
                rotation_deg: [0.0, 45.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                base_color: [0.8, 0.2, 0.2],
                metallic: 0.2,
                roughness: 0.4,
                emissive: [1.5, 0.3, 0.0],
                mesh_path: None,
                ..LiveSceneObject::default()
            },
            LiveSceneObject {
                id: 3,
                shape: PrimitiveShape::Sphere,
                position: [-2.0, 1.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.5, 1.5, 1.5],
                base_color: [0.2, 0.6, 0.9],
                metallic: 0.9,
                roughness: 0.2,
                emissive: [0.0, 0.0, 0.0],
                mesh_path: None,
                ..LiveSceneObject::default()
            },
        ];

        let mesh = SplitMesh::build_from_objects(&objects);
        assert_eq!(mesh.positions.len(), mesh.attributes.len());
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        let max_idx = mesh.indices.iter().copied().max().unwrap() as usize;
        assert!(max_idx < mesh.positions.len());
        assert_eq!(std::mem::size_of::<AttributeVertex>(), 56);
        let expected_emissive = srgb_to_linear_rgb([1.5, 0.3, 0.0]);
        assert!(mesh.attributes.iter().any(|a| a.emissive == expected_emissive));
        assert!(mesh.attributes.iter().any(|a| a.uv[0] > 0.5 && a.uv[1] > 0.5));
    }

    #[test]
    fn build_from_objects_generates_transformed_cylinder_and_capsule() {
        let objects = [
            LiveSceneObject {
                id: 10,
                shape: PrimitiveShape::Cylinder,
                position: [0.0, 1.0, 0.0],
                rotation_deg: [15.0, 30.0, 0.0],
                scale: [1.0, 2.0, 1.0],
                base_color: [0.7, 0.7, 0.75],
                metallic: 0.85,
                roughness: 0.25,
                emissive: [0.0, 0.0, 0.0],
                mesh_path: None,
                ..LiveSceneObject::default()
            },
            LiveSceneObject {
                id: 11,
                shape: PrimitiveShape::Capsule,
                position: [2.5, 1.0, -1.0],
                rotation_deg: [0.0, 0.0, 10.0],
                scale: [1.0, 1.5, 1.0],
                base_color: [0.3, 0.7, 0.5],
                metallic: 0.0,
                roughness: 0.5,
                emissive: [0.0, 2.0, 1.0],
                mesh_path: None,
                ..LiveSceneObject::default()
            },
        ];

        let mesh = SplitMesh::build_from_objects(&objects);
        assert_eq!(mesh.positions.len(), mesh.attributes.len());
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        let max_idx = mesh.indices.iter().copied().max().unwrap() as usize;
        assert!(max_idx < mesh.positions.len());
        let expected_emissive = srgb_to_linear_rgb([0.0, 2.0, 1.0]);
        assert!(mesh.attributes.iter().any(|a| a.emissive == expected_emissive));

        let def_obj = LiveSceneObject::default();
        assert_eq!(def_obj.emissive, [0.0, 0.0, 0.0]);
        assert_eq!(def_obj.mesh_path, None);
        assert_eq!(def_obj.opacity, 1.0);
        assert_eq!(def_obj.alpha_mode, 0);
        assert_eq!(def_obj.alpha_cutoff, 0.5);
        assert!(!def_obj.double_sided);
        assert!(def_obj.cast_shadows);
        assert!(def_obj.receive_shadows);
        let def_light = LiveLight::default();
        assert_eq!(def_light.direction, [0.0, -1.0, 0.0]);
        assert_eq!(def_light.spot_angle_deg, 0.0);
        assert_eq!(def_light.inner_cone_cos, -1.0);
    }

    #[test]
    fn all_five_primitives_have_valid_uvs_and_outward_winding() {
        for shape in [
            PrimitiveShape::Cylinder,
            PrimitiveShape::Sphere,
            PrimitiveShape::Capsule,
            PrimitiveShape::Cube,
            PrimitiveShape::Plane,
        ] {
            let obj = LiveSceneObject {
                id: 1,
                shape,
                ..LiveSceneObject::default()
            };
            let mesh = SplitMesh::build_from_objects(&[obj]);
            assert!(!mesh.indices.is_empty());
            assert!(mesh.attributes.iter().any(|a| a.uv[0] > 0.0 || a.uv[1] > 0.0));
            for attr in &mesh.attributes {
                assert!(attr.uv[0] >= 0.0 && attr.uv[0] <= 1.0001);
                assert!(attr.uv[1] >= 0.0 && attr.uv[1] <= 1.0001);
                assert_eq!(attr.flags, encode_vertex_flags(true, true));
            }
            for tri in mesh.indices.chunks_exact(3) {
                let v0 = Vec3::from_array(mesh.positions[tri[0] as usize].pos);
                let v1 = Vec3::from_array(mesh.positions[tri[1] as usize].pos);
                let v2 = Vec3::from_array(mesh.positions[tri[2] as usize].pos);
                let cross = (v1 - v0).cross(v2 - v0);
                if cross.length_squared() < 1e-10 {
                    continue;
                }
                let n0 = Vec3::from_array(mesh.attributes[tri[0] as usize].normal);
                let n1 = Vec3::from_array(mesh.attributes[tri[1] as usize].normal);
                let n2 = Vec3::from_array(mesh.attributes[tri[2] as usize].normal);
                let avg_normal = (n0 + n1 + n2).normalize_or_zero();
                assert!(
                    cross.dot(avg_normal) > 0.0,
                    "shape {:?} has inverted triangle winding: dot={}",
                    shape,
                    cross.dot(avg_normal)
                );
            }
        }
    }

    #[test]
    fn negative_scale_preserves_mirroring_and_outward_winding_and_yxz_euler() {
        let obj = LiveSceneObject {
            id: 7,
            shape: PrimitiveShape::Cube,
            scale: [-2.0, 1.0, 1.0],
            rotation_deg: [30.0, 45.0, 15.0],
            receive_shadows: false,
            ..LiveSceneObject::default()
        };
        let mesh = SplitMesh::build_from_objects(&[obj.clone()]);
        assert!(mesh.positions.iter().any(|p| p.pos[0].abs() > 0.9));
        assert!(mesh.attributes.iter().all(|a| a.flags == encode_vertex_flags(false, true)));
        for tri in mesh.indices.chunks_exact(3) {
            let v0 = Vec3::from_array(mesh.positions[tri[0] as usize].pos);
            let v1 = Vec3::from_array(mesh.positions[tri[1] as usize].pos);
            let v2 = Vec3::from_array(mesh.positions[tri[2] as usize].pos);
            let cross = (v1 - v0).cross(v2 - v0);
            let n0 = Vec3::from_array(mesh.attributes[tri[0] as usize].normal);
            assert!(cross.dot(n0) > 0.0);
        }
        let q = euler_deg_to_quat_yxz([90.0, 90.0, 0.0]);
        let v = q * Vec3::Z;
        assert!((v - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn custom_mesh_path_renders_imported_geometry_and_handles_missing_or_present_uvs() {
        let mut custom_meshes = HashMap::new();
        custom_meshes.insert(
            "models/pyramid.obj".to_string(),
            Arc::new(CpuMesh {
                positions: vec![
                    [0.0, 1.0, 0.0],
                    [-1.0, 0.0, 1.0],
                    [1.0, 0.0, 1.0],
                ],
                normals: Vec::new(),
                uvs: Vec::new(),
                colors: Vec::new(),
                indices: vec![0, 1, 2],
                ..CpuMesh::default()
            }),
        );
        let obj = LiveSceneObject {
            id: 42,
            shape: PrimitiveShape::Cube,
            position: [5.0, 0.0, 0.0],
            mesh_path: Some("models/pyramid.obj".to_string()),
            ..LiveSceneObject::default()
        };
        let mesh = SplitMesh::build_from_objects_with_meshes(&[obj], &custom_meshes);
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert!((mesh.positions[0].pos[0] - 5.0).abs() < 1e-5);
        assert!((mesh.positions[0].pos[1] - 1.0).abs() < 1e-5);
        assert!(Vec3::from_array(mesh.attributes[0].normal).length() > 0.99);
        assert_eq!(mesh.attributes[0].uv, [0.0, 0.0]);
        assert_eq!(mesh.attributes[0].flags, encode_vertex_flags(true, false));

        custom_meshes.insert(
            "models/uv_tri.obj".to_string(),
            Arc::new(CpuMesh {
                positions: vec![
                    [0.0, 1.0, 0.0],
                    [-1.0, 0.0, 1.0],
                    [1.0, 0.0, 1.0],
                ],
                normals: vec![[0.0, 0.0, 1.0]; 3],
                uvs: vec![[0.5, 0.0], [0.0, 1.0], [1.0, 1.0]],
                colors: Vec::new(),
                indices: vec![0, 1, 2],
                ..CpuMesh::default()
            }),
        );
        let uv_obj = LiveSceneObject {
            id: 43,
            mesh_path: Some("models/uv_tri.obj".to_string()),
            ..LiveSceneObject::default()
        };
        let uv_mesh = SplitMesh::build_from_objects_with_meshes(&[uv_obj], &custom_meshes);
        assert_eq!(uv_mesh.attributes[0].uv, [0.5, 0.0]);
        assert_eq!(uv_mesh.attributes[0].flags, encode_vertex_flags(true, true));
    }

    #[test]
    fn world_matrix_preserves_shear_and_negative_determinant_mirroring() {
        let sheared = bbe_core::Mat4::from_cols_array_2d(&[
            [-2.0, 0.0, 0.0, 0.0],
            [0.5, 1.5, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [3.0, 4.0, 5.0, 1.0],
        ]);
        let obj = LiveSceneObject {
            world_matrix: Some(sheared.to_cols_array_2d()),
            ..LiveSceneObject::default()
        };
        let (model, normal_mat, flip_winding) = super::object_transform_matrices(&obj);
        assert!(flip_winding);
        assert!((model.y_axis.x - 0.5).abs() < 1e-5);
        assert!((model.w_axis.x - 3.0).abs() < 1e-5);
        assert!(normal_mat.determinant().is_finite());
    }

    #[test]
    fn skin_vertex_layout_and_default_skeleton_id() {
        assert_eq!(std::mem::size_of::<SkinVertex>(), 12);
        assert_eq!(std::mem::align_of::<SkinVertex>(), 2);
        assert_eq!(LiveSceneObject::default().skeleton_id, None);
    }

    #[test]
    fn cpu_mesh_has_skin_and_build_local_custom_uses_bind_pose_and_skin_vertices() {
        let mut unskinned = CpuMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            ..CpuMesh::default()
        };
        assert!(!unskinned.has_skin());
        let unskinned_split = SplitMesh::build_local_custom(&unskinned);
        assert!(unskinned_split.skin_vertices.is_empty());
        assert_eq!(unskinned_split.positions[1].pos, [1.0, 0.0, 0.0]);

        unskinned.skin_joints = vec![[1, 2, 0, 0]; 2];
        unskinned.skin_weights = vec![[200, 55, 0, 0]; 3];
        assert!(!unskinned.has_skin());

        let skinned = CpuMesh {
            positions: vec![[9.0, 9.0, 9.0], [8.0, 8.0, 8.0], [7.0, 7.0, 7.0]],
            normals: vec![[1.0, 0.0, 0.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            colors: Vec::new(),
            indices: vec![0, 1, 2],
            skin_joints: vec![[0, 1, 0, 0], [2, 3, 4, 5], [1, 0, 0, 0]],
            skin_weights: vec![[255, 0, 0, 0], [128, 127, 0, 0], [200, 55, 0, 0]],
            bind_positions: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]],
            bind_normals: vec![[0.0, 1.0, 0.0]; 3],
        };
        assert!(skinned.has_skin());
        let split = SplitMesh::build_local_custom(&skinned);
        assert_eq!(split.skin_vertices.len(), 3);
        assert_eq!(
            split.skin_vertices[1],
            SkinVertex {
                joints: [2, 3, 4, 5],
                weights: [128, 127, 0, 0],
            }
        );
        assert_eq!(split.positions[0].pos, [0.0, 0.0, 0.0]);
        assert_eq!(split.positions[1].pos, [2.0, 0.0, 0.0]);
        assert_eq!(split.positions[2].pos, [0.0, 3.0, 0.0]);
        assert_eq!(split.attributes[0].normal, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn unskinned_mesh_ignores_bind_positions_and_bind_normals() {
        let unskinned_with_bind = CpuMesh {
            positions: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            bind_positions: vec![[99.0, 99.0, 99.0]; 3],
            bind_normals: vec![[1.0, 0.0, 0.0]; 3],
            ..CpuMesh::default()
        };
        assert!(!unskinned_with_bind.has_skin());
        let split = SplitMesh::build_local_custom(&unskinned_with_bind);
        assert!(split.skin_vertices.is_empty());
        assert_eq!(split.positions[0].pos, [1.0, 2.0, 3.0]);
        assert_eq!(split.attributes[0].normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn srgb_to_linear_matches_iec_61966_2_1() {
        assert_eq!(srgb_to_linear_channel(-0.5), 0.0);
        assert_eq!(srgb_to_linear_channel(0.0), 0.0);
        assert!((srgb_to_linear_channel(0.04045) - (0.04045 / 12.92)).abs() < 1e-6);
        assert!((srgb_to_linear_channel(0.5) - 0.21404114).abs() < 1e-5);
        assert!((srgb_to_linear_channel(1.0) - 1.0).abs() < 1e-6);
        let rgb = srgb_to_linear_rgb([0.0, 0.5, 1.0]);
        assert_eq!(rgb[0], 0.0);
        assert!((rgb[1] - 0.21404114).abs() < 1e-5);
        assert!((rgb[2] - 1.0).abs() < 1e-6);
    }
}
