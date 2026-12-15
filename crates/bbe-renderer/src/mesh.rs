use bbe_core::{Mat3, Mat4, Quat, Vec3};

#[repr(u32)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum PrimitiveShape {
    Cube = 0,
    Sphere = 1,
    Plane = 2,
}

impl PrimitiveShape {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Sphere,
            2 => Self::Plane,
            _ => Self::Cube,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveSceneObject {
    pub id: u64,
    pub shape: PrimitiveShape,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveLight {
    pub id: u64,
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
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
}

pub struct SplitMesh {
    pub positions: Vec<PositionVertex>,
    pub attributes: Vec<AttributeVertex>,
    pub indices: Vec<u32>,
}

fn object_transform_matrices(obj: &LiveSceneObject) -> (Mat4, Mat3) {
    let scale = Vec3::new(
        obj.scale[0].max(0.01),
        obj.scale[1].max(0.01),
        obj.scale[2].max(0.01),
    );
    let rot = Quat::from_rotation_z(obj.rotation_deg[2].to_radians())
        * Quat::from_rotation_y(obj.rotation_deg[1].to_radians())
        * Quat::from_rotation_x(obj.rotation_deg[0].to_radians());
    let trans = Vec3::from_array(obj.position);
    let model = Mat4::from_scale_rotation_translation(scale, rot, trans);
    let normal_mat = Mat3::from_mat4(model).inverse().transpose();
    (model, normal_mat)
}

impl SplitMesh {
    pub fn new() -> Self {
        Self {
            positions: Vec::new(),
            attributes: Vec::new(),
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
            for c in corners {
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
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    pub fn append_transformed_cube(&mut self, obj: &LiveSceneObject) {
        let (model, normal_mat) = object_transform_matrices(obj);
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
            for c in corners {
                let wp = model.transform_point3(Vec3::from_array(c));
                self.positions.push(PositionVertex {
                    pos: wp.to_array(),
                });
                self.attributes.push(AttributeVertex {
                    normal: wn.to_array(),
                    base_color: obj.base_color,
                    metallic: obj.metallic,
                    roughness: obj.roughness,
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    pub fn append_transformed_sphere(&mut self, obj: &LiveSceneObject, rings: u32, sectors: u32) {
        let (model, normal_mat) = object_transform_matrices(obj);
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
                    base_color: obj.base_color,
                    metallic: obj.metallic,
                    roughness: obj.roughness,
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

    pub fn append_transformed_plane(&mut self, obj: &LiveSceneObject) {
        let (model, normal_mat) = object_transform_matrices(obj);
        let base = self.positions.len() as u32;
        let wn = (normal_mat * Vec3::Y).normalize_or_zero();
        let corners = [
            Vec3::new(-0.5, 0.0, -0.5),
            Vec3::new(-0.5, 0.0, 0.5),
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::new(0.5, 0.0, -0.5),
        ];
        for c in corners {
            let wp = model.transform_point3(c);
            self.positions.push(PositionVertex {
                pos: wp.to_array(),
            });
            self.attributes.push(AttributeVertex {
                normal: wn.to_array(),
                base_color: obj.base_color,
                metallic: obj.metallic,
                roughness: obj.roughness,
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub fn build_from_objects(objects: &[LiveSceneObject]) -> Self {
        let mut mesh = Self::new();
        for obj in objects {
            match obj.shape {
                PrimitiveShape::Cube => mesh.append_transformed_cube(obj),
                PrimitiveShape::Sphere => mesh.append_transformed_sphere(obj, 24, 36),
                PrimitiveShape::Plane => mesh.append_transformed_plane(obj),
            }
        }
        mesh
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
    use super::{LiveSceneObject, PrimitiveShape, SplitMesh};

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
            },
        ];

        let mesh = SplitMesh::build_from_objects(&objects);
        assert_eq!(mesh.positions.len(), mesh.attributes.len());
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        let max_idx = mesh.indices.iter().copied().max().unwrap() as usize;
        assert!(max_idx < mesh.positions.len());
    }
}
