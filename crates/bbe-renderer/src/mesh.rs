use bbe_core::Vec3;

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
            self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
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
