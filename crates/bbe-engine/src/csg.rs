//! Real 3D BSP-tree Constructive Solid Geometry (CSG) engine.
//!
//! Supports Boolean `Union`, `Subtract`, and `Intersect` on arbitrary closed
//! polygon meshes (primitives and imported/previously-baked `.obj` meshes),
//! and bakes results into standalone Wavefront `.obj` files with normals & UVs.

use bbe_core::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

const PLANE_EPS: f32 = 1e-4;
const MAX_BSP_DEPTH: usize = 64;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CsgOperation {
    #[default]
    None,
    Union,
    Subtract,
    Intersect,
}

impl CsgOperation {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Union => "Union",
            Self::Subtract => "Subtract",
            Self::Intersect => "Intersect",
        }
    }

    pub const ALL: [Self; 4] = [Self::None, Self::Union, Self::Subtract, Self::Intersect];
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CsgVertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

impl CsgVertex {
    pub fn new(pos: Vec3, normal: Vec3, uv: [f32; 2]) -> Self {
        Self { pos, normal, uv }
    }

    pub fn flipped(self) -> Self {
        Self {
            pos: self.pos,
            normal: -self.normal,
            uv: self.uv,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let pos = self.pos.lerp(other.pos, t);
        let normal = self.normal.lerp(other.normal, t).normalize_or_zero();
        let uv = [
            self.uv[0] + (other.uv[0] - self.uv[0]) * t,
            self.uv[1] + (other.uv[1] - self.uv[1]) * t,
        ];
        Self { pos, normal, uv }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CsgPlane {
    pub normal: Vec3,
    pub w: f32,
}

impl CsgPlane {
    pub fn from_points(a: Vec3, b: Vec3, c: Vec3) -> Option<Self> {
        let n = (b - a).cross(c - a);
        let len = n.length();
        if len < 1e-6 {
            return None;
        }
        let normal = n / len;
        let w = normal.dot(a);
        Some(Self { normal, w })
    }

    pub fn flip(&mut self) {
        self.normal = -self.normal;
        self.w = -self.w;
    }

    pub fn classify_and_split(&self, poly: CsgPolygon) -> SplitPolygon {
        const COPLANAR: u8 = 0;
        const FRONT: u8 = 1;
        const BACK: u8 = 2;
        const SPANNING: u8 = 3;

        let mut polygon_type = COPLANAR;
        let mut types = Vec::with_capacity(poly.vertices.len());
        for v in &poly.vertices {
            let t = self.normal.dot(v.pos) - self.w;
            let vtype = if t < -PLANE_EPS {
                BACK
            } else if t > PLANE_EPS {
                FRONT
            } else {
                COPLANAR
            };
            polygon_type |= vtype;
            types.push(vtype);
        }

        match polygon_type {
            COPLANAR => {
                if self.normal.dot(poly.plane.normal) > 0.0 {
                    SplitPolygon::CoplanarFront(poly)
                } else {
                    SplitPolygon::CoplanarBack(poly)
                }
            }
            FRONT => SplitPolygon::Front(poly),
            BACK => SplitPolygon::Back(poly),
            SPANNING => {
                let mut f_verts = Vec::new();
                let mut b_verts = Vec::new();
                let n = poly.vertices.len();
                for i in 0..n {
                    let j = (i + 1) % n;
                    let ti = types[i];
                    let tj = types[j];
                    let vi = poly.vertices[i];
                    let vj = poly.vertices[j];
                    if ti != BACK {
                        f_verts.push(vi);
                    }
                    if ti != FRONT {
                        b_verts.push(vi);
                    }
                    if (ti | tj) == SPANNING {
                        let denom = self.normal.dot(vj.pos - vi.pos);
                        if denom.abs() > 1e-8 {
                            let t = ((self.w - self.normal.dot(vi.pos)) / denom).clamp(0.0, 1.0);
                            let v = vi.lerp(vj, t);
                            f_verts.push(v);
                            b_verts.push(v);
                        }
                    }
                }
                let f = (f_verts.len() >= 3)
                    .then(|| CsgPolygon::from_vertices(f_verts, Some(poly.plane)))
                    .flatten();
                let b = (b_verts.len() >= 3)
                    .then(|| CsgPolygon::from_vertices(b_verts, Some(poly.plane)))
                    .flatten();
                SplitPolygon::Spanning { front: f, back: b }
            }
            _ => SplitPolygon::Front(poly),
        }
    }
}

pub enum SplitPolygon {
    CoplanarFront(CsgPolygon),
    CoplanarBack(CsgPolygon),
    Front(CsgPolygon),
    Back(CsgPolygon),
    Spanning {
        front: Option<CsgPolygon>,
        back: Option<CsgPolygon>,
    },
}

#[derive(Clone, Debug)]
pub struct CsgPolygon {
    pub vertices: Vec<CsgVertex>,
    pub plane: CsgPlane,
}

impl CsgPolygon {
    pub fn from_vertices(vertices: Vec<CsgVertex>, fallback_plane: Option<CsgPlane>) -> Option<Self> {
        if vertices.len() < 3 {
            return None;
        }
        let plane = CsgPlane::from_points(vertices[0].pos, vertices[1].pos, vertices[2].pos)
            .or_else(|| {
                // Scan for non-collinear triple in polygon
                for i in 1..vertices.len().saturating_sub(1) {
                    if let Some(p) = CsgPlane::from_points(
                        vertices[0].pos,
                        vertices[i].pos,
                        vertices[i + 1].pos,
                    ) {
                        return Some(p);
                    }
                }
                fallback_plane
            })?;
        Some(Self { vertices, plane })
    }

    pub fn flip(&mut self) {
        self.vertices.reverse();
        for v in &mut self.vertices {
            *v = v.flipped();
        }
        self.plane.flip();
    }
}

#[derive(Clone, Debug, Default)]
struct BspNode {
    plane: Option<CsgPlane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polygons: Vec<CsgPolygon>,
}

impl BspNode {
    fn from_polygons(polygons: Vec<CsgPolygon>) -> Self {
        let mut node = Self::default();
        if !polygons.is_empty() {
            node.build(polygons, 0);
        }
        node
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(plane) = &mut self.plane {
            plane.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polygons: Vec<CsgPolygon>) -> Vec<CsgPolygon> {
        let Some(plane) = self.plane else {
            return polygons;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for poly in polygons {
            match plane.classify_and_split(poly) {
                SplitPolygon::CoplanarFront(p) | SplitPolygon::Front(p) => front.push(p),
                SplitPolygon::CoplanarBack(p) | SplitPolygon::Back(p) => back.push(p),
                SplitPolygon::Spanning { front: f, back: b } => {
                    if let Some(fp) = f {
                        front.push(fp);
                    }
                    if let Some(bp) = b {
                        back.push(bp);
                    }
                }
            }
        }
        let mut front_out = if let Some(f) = &self.front {
            f.clip_polygons(front)
        } else {
            front
        };
        if let Some(b) = &self.back {
            let back_out = b.clip_polygons(back);
            front_out.extend(back_out);
        }
        front_out
    }

    fn clip_to(&mut self, bsp: &BspNode) {
        let polys = std::mem::take(&mut self.polygons);
        self.polygons = bsp.clip_polygons(polys);
        if let Some(f) = &mut self.front {
            f.clip_to(bsp);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(bsp);
        }
    }

    fn all_polygons(&self, out: &mut Vec<CsgPolygon>) {
        out.extend(self.polygons.iter().cloned());
        if let Some(f) = &self.front {
            f.all_polygons(out);
        }
        if let Some(b) = &self.back {
            b.all_polygons(out);
        }
    }

    fn build(&mut self, polygons: Vec<CsgPolygon>, depth: usize) {
        if polygons.is_empty() {
            return;
        }
        if depth >= MAX_BSP_DEPTH {
            self.polygons.extend(polygons);
            return;
        }
        if self.plane.is_none() {
            self.plane = Some(polygons[0].plane);
        }
        let plane = self.plane.unwrap();
        let mut front = Vec::new();
        let mut back = Vec::new();
        for poly in polygons {
            match plane.classify_and_split(poly) {
                SplitPolygon::CoplanarFront(p) | SplitPolygon::CoplanarBack(p) => {
                    self.polygons.push(p);
                }
                SplitPolygon::Front(p) => front.push(p),
                SplitPolygon::Back(p) => back.push(p),
                SplitPolygon::Spanning { front: f, back: b } => {
                    if let Some(fp) = f {
                        front.push(fp);
                    }
                    if let Some(bp) = b {
                        back.push(bp);
                    }
                }
            }
        }
        if !front.is_empty() {
            let f = self.front.get_or_insert_with(|| Box::new(BspNode::default()));
            f.build(front, depth + 1);
        }
        if !back.is_empty() {
            let b = self.back.get_or_insert_with(|| Box::new(BspNode::default()));
            b.build(back, depth + 1);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CsgMesh {
    pub polygons: Vec<CsgPolygon>,
}

impl CsgMesh {
    pub fn from_polygons(polygons: Vec<CsgPolygon>) -> Self {
        Self { polygons }
    }

    pub fn is_empty(&self) -> bool {
        self.polygons.is_empty()
    }

    pub fn transformed(&self, mat: Mat4) -> Self {
        let det = mat.determinant();
        let flip_winding = det < 0.0;
        let normal_mat = mat.inverse().transpose();
        let mut out = Vec::with_capacity(self.polygons.len());
        for poly in &self.polygons {
            let mut verts: Vec<CsgVertex> = poly
                .vertices
                .iter()
                .map(|v| {
                    let pos = mat.transform_point3(v.pos);
                    let normal = normal_mat.transform_vector3(v.normal).normalize_or_zero();
                    CsgVertex::new(pos, normal, v.uv)
                })
                .collect();
            if flip_winding {
                verts.reverse();
            }
            if let Some(p) = CsgPolygon::from_vertices(verts, None) {
                out.push(p);
            }
        }
        Self { polygons: out }
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.polygons.is_empty() {
            return other.clone();
        }
        if other.polygons.is_empty() {
            return self.clone();
        }
        let mut a = BspNode::from_polygons(self.polygons.clone());
        let mut b = BspNode::from_polygons(other.polygons.clone());
        a.clip_to(&b);
        b.clip_to(&a);
        b.invert();
        b.clip_to(&a);
        b.invert();
        let mut b_polys = Vec::new();
        b.all_polygons(&mut b_polys);
        a.build(b_polys, 0);
        let mut out = Vec::new();
        a.all_polygons(&mut out);
        Self { polygons: out }
    }

    pub fn subtract(&self, other: &Self) -> Self {
        if self.polygons.is_empty() || other.polygons.is_empty() {
            return self.clone();
        }
        let mut a = BspNode::from_polygons(self.polygons.clone());
        let mut b = BspNode::from_polygons(other.polygons.clone());
        a.invert();
        a.clip_to(&b);
        b.clip_to(&a);
        b.invert();
        b.clip_to(&a);
        b.invert();
        let mut b_polys = Vec::new();
        b.all_polygons(&mut b_polys);
        a.build(b_polys, 0);
        a.invert();
        let mut out = Vec::new();
        a.all_polygons(&mut out);
        Self { polygons: out }
    }

    pub fn intersect(&self, other: &Self) -> Self {
        if self.polygons.is_empty() || other.polygons.is_empty() {
            return Self::default();
        }
        let mut a = BspNode::from_polygons(self.polygons.clone());
        let mut b = BspNode::from_polygons(other.polygons.clone());
        a.invert();
        b.clip_to(&a);
        b.invert();
        a.clip_to(&b);
        b.clip_to(&a);
        let mut b_polys = Vec::new();
        b.all_polygons(&mut b_polys);
        a.build(b_polys, 0);
        a.invert();
        let mut out = Vec::new();
        a.all_polygons(&mut out);
        Self { polygons: out }
    }

    pub fn apply_op(&self, op: CsgOperation, other: &Self) -> Self {
        match op {
            CsgOperation::None => self.clone(),
            CsgOperation::Union => self.union(other),
            CsgOperation::Subtract => self.subtract(other),
            CsgOperation::Intersect => self.intersect(other),
        }
    }

    /// Unit cube `[-0.5, +0.5]^3` transformed by `mat`.
    pub fn cube(mat: Mat4) -> Self {
        let faces: [([Vec3; 4], Vec3); 6] = [
            // +X
            (
                [
                    Vec3::new(0.5, -0.5, 0.5),
                    Vec3::new(0.5, -0.5, -0.5),
                    Vec3::new(0.5, 0.5, -0.5),
                    Vec3::new(0.5, 0.5, 0.5),
                ],
                Vec3::X,
            ),
            // -X
            (
                [
                    Vec3::new(-0.5, -0.5, -0.5),
                    Vec3::new(-0.5, -0.5, 0.5),
                    Vec3::new(-0.5, 0.5, 0.5),
                    Vec3::new(-0.5, 0.5, -0.5),
                ],
                Vec3::NEG_X,
            ),
            // +Y
            (
                [
                    Vec3::new(-0.5, 0.5, 0.5),
                    Vec3::new(0.5, 0.5, 0.5),
                    Vec3::new(0.5, 0.5, -0.5),
                    Vec3::new(-0.5, 0.5, -0.5),
                ],
                Vec3::Y,
            ),
            // -Y
            (
                [
                    Vec3::new(-0.5, -0.5, -0.5),
                    Vec3::new(0.5, -0.5, -0.5),
                    Vec3::new(0.5, -0.5, 0.5),
                    Vec3::new(-0.5, -0.5, 0.5),
                ],
                Vec3::NEG_Y,
            ),
            // +Z
            (
                [
                    Vec3::new(-0.5, -0.5, 0.5),
                    Vec3::new(0.5, -0.5, 0.5),
                    Vec3::new(0.5, 0.5, 0.5),
                    Vec3::new(-0.5, 0.5, 0.5),
                ],
                Vec3::Z,
            ),
            // -Z
            (
                [
                    Vec3::new(0.5, -0.5, -0.5),
                    Vec3::new(-0.5, -0.5, -0.5),
                    Vec3::new(-0.5, 0.5, -0.5),
                    Vec3::new(0.5, 0.5, -0.5),
                ],
                Vec3::NEG_Z,
            ),
        ];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut polys = Vec::with_capacity(6);
        for (corners, n) in faces {
            let verts = corners
                .iter()
                .enumerate()
                .map(|(i, &p)| CsgVertex::new(p, n, uvs[i]))
                .collect();
            if let Some(poly) = CsgPolygon::from_vertices(verts, None) {
                polys.push(poly);
            }
        }
        Self { polygons: polys }.transformed(mat)
    }

    /// Thin solid slab representing a unit Plane `[-0.5, 0.5] x [-0.01, 0.01] x [-0.5, 0.5]`.
    pub fn plane(mat: Mat4) -> Self {
        Self::cube(mat * Mat4::from_scale(Vec3::new(1.0, 0.02, 1.0)))
    }

    /// Unit UV sphere (radius 0.5) transformed by `mat`.
    pub fn sphere(mat: Mat4, slices: u32, stacks: u32) -> Self {
        let slices = slices.max(6);
        let stacks = stacks.max(4);
        let r = 0.5_f32;
        let mut polys = Vec::new();
        let vert = |theta: f32, phi: f32| -> CsgVertex {
            let dir = Vec3::new(
                phi.sin() * theta.cos(),
                phi.cos(),
                phi.sin() * theta.sin(),
            );
            CsgVertex::new(dir * r, dir, [theta / TAU, phi / PI])
        };
        for i in 0..slices {
            let t0 = (i as f32 / slices as f32) * TAU;
            let t1 = ((i + 1) as f32 / slices as f32) * TAU;
            for j in 0..stacks {
                let p0 = (j as f32 / stacks as f32) * PI;
                let p1 = ((j + 1) as f32 / stacks as f32) * PI;
                let mut vs = Vec::with_capacity(4);
                vs.push(vert(t0, p0));
                if j > 0 {
                    vs.push(vert(t1, p0));
                }
                if j + 1 < stacks {
                    vs.push(vert(t1, p1));
                }
                vs.push(vert(t0, p1));
                // Ensure outward winding (CCW looking from outside)
                vs.reverse();
                if let Some(poly) = CsgPolygon::from_vertices(vs, None) {
                    polys.push(poly);
                }
            }
        }
        Self { polygons: polys }.transformed(mat)
    }

    /// Unit cylinder (radius 0.5, height 1.0 along Y in `[-0.5, 0.5]`) transformed by `mat`.
    pub fn cylinder(mat: Mat4, slices: u32) -> Self {
        let slices = slices.max(6);
        let r = 0.5_f32;
        let h = 0.5_f32;
        let mut polys = Vec::new();
        let mut top_cap = Vec::with_capacity(slices as usize);
        let mut bot_cap = Vec::with_capacity(slices as usize);
        for i in 0..slices {
            let a0 = (i as f32 / slices as f32) * TAU;
            let a1 = ((i + 1) as f32 / slices as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let n0 = Vec3::new(c0, 0.0, s0);
            let n1 = Vec3::new(c1, 0.0, s1);
            let u0 = i as f32 / slices as f32;
            let u1 = (i + 1) as f32 / slices as f32;

            let v_b0 = CsgVertex::new(Vec3::new(c0 * r, -h, s0 * r), n0, [u0, 0.0]);
            let v_b1 = CsgVertex::new(Vec3::new(c1 * r, -h, s1 * r), n1, [u1, 0.0]);
            let v_t1 = CsgVertex::new(Vec3::new(c1 * r, h, s1 * r), n1, [u1, 1.0]);
            let v_t0 = CsgVertex::new(Vec3::new(c0 * r, h, s0 * r), n0, [u0, 1.0]);
            // Outward side quad
            if let Some(p) = CsgPolygon::from_vertices(vec![v_b0, v_t0, v_t1, v_b1], None) {
                polys.push(p);
            }
            top_cap.push(CsgVertex::new(
                Vec3::new(c0 * r, h, s0 * r),
                Vec3::Y,
                [0.5 + c0 * 0.5, 0.5 + s0 * 0.5],
            ));
            bot_cap.push(CsgVertex::new(
                Vec3::new(c0 * r, -h, s0 * r),
                Vec3::NEG_Y,
                [0.5 + c0 * 0.5, 0.5 + s0 * 0.5],
            ));
        }
        top_cap.reverse();
        if let Some(p) = CsgPolygon::from_vertices(top_cap, None) {
            polys.push(p);
        }
        if let Some(p) = CsgPolygon::from_vertices(bot_cap, None) {
            polys.push(p);
        }
        Self { polygons: polys }.transformed(mat)
    }

    /// Unit capsule (radius 0.5, cylinder height 1.0 + hemispheres, total height 2.0) transformed by `mat`.
    pub fn capsule(mat: Mat4, slices: u32, hemi_stacks: u32) -> Self {
        let slices = slices.max(8);
        let hemi = hemi_stacks.max(3);
        let r = 0.5_f32;
        let half_cyl = 0.5_f32;
        let mut rings: Vec<(f32, f32, f32)> = Vec::new(); // (y, radius, ny)
        for j in 0..=hemi {
            let phi = (j as f32 / hemi as f32) * (PI * 0.5);
            rings.push((half_cyl + r * phi.cos(), r * phi.sin(), phi.cos()));
        }
        for j in 0..=hemi {
            let phi = (PI * 0.5) + (j as f32 / hemi as f32) * (PI * 0.5);
            rings.push((-half_cyl + r * phi.cos(), r * phi.sin(), phi.cos()));
        }

        let mut polys = Vec::new();
        for r_idx in 0..rings.len().saturating_sub(1) {
            let (y0, rad0, ny0) = rings[r_idx];
            let (y1, rad1, ny1) = rings[r_idx + 1];
            let v0 = r_idx as f32 / (rings.len() - 1) as f32;
            let v1 = (r_idx + 1) as f32 / (rings.len() - 1) as f32;
            for i in 0..slices {
                let a0 = (i as f32 / slices as f32) * TAU;
                let a1 = ((i + 1) as f32 / slices as f32) * TAU;
                let u0 = i as f32 / slices as f32;
                let u1 = (i + 1) as f32 / slices as f32;
                let mk = |a: f32, y: f32, rad: f32, ny: f32, u: f32, v: f32| {
                    let (ca, sa) = (a.cos(), a.sin());
                    let pos = Vec3::new(ca * rad, y, sa * rad);
                    let n = Vec3::new(ca * (1.0 - ny * ny).max(0.0).sqrt(), ny, sa * (1.0 - ny * ny).max(0.0).sqrt())
                        .normalize_or_zero();
                    CsgVertex::new(pos, n, [u, v])
                };
                let mut vs = Vec::with_capacity(4);
                vs.push(mk(a0, y0, rad0, ny0, u0, v0));
                if rad0 > 1e-4 {
                    vs.push(mk(a1, y0, rad0, ny0, u1, v0));
                }
                if rad1 > 1e-4 {
                    vs.push(mk(a1, y1, rad1, ny1, u1, v1));
                }
                vs.push(mk(a0, y1, rad1, ny1, u0, v1));
                vs.reverse();
                if let Some(p) = CsgPolygon::from_vertices(vs, None) {
                    polys.push(p);
                }
            }
        }
        Self { polygons: polys }.transformed(mat)
    }

    /// Parses a Wavefront `.obj` string into a `CsgMesh` transformed by `mat`.
    /// Enables chaining CSG operations onto previously baked or imported `.obj` meshes.
    pub fn from_obj_str(obj_text: &str, mat: Mat4) -> Self {
        let mut positions: Vec<Vec3> = Vec::new();
        let mut normals: Vec<Vec3> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut polys: Vec<CsgPolygon> = Vec::new();

        for raw_line in obj_text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(tag) = parts.next() else {
                continue;
            };
            match tag {
                "v" => {
                    let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    positions.push(Vec3::new(x, y, z));
                }
                "vn" => {
                    let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                    let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    normals.push(Vec3::new(x, y, z).normalize_or_zero());
                }
                "vt" => {
                    let u = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    let v = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                    uvs.push([u, v]);
                }
                "f" => {
                    let mut verts = Vec::new();
                    for tok in parts {
                        let mut comps = tok.split('/');
                        let vi = comps.next().and_then(|s| s.parse::<isize>().ok());
                        let ti = comps.next().and_then(|s| s.parse::<isize>().ok());
                        let ni = comps.next().and_then(|s| s.parse::<isize>().ok());
                        let Some(vi) = vi else { continue };
                        let p_idx = resolve_obj_index(vi, positions.len());
                        let Some(&pos) = p_idx.and_then(|i| positions.get(i)) else {
                            continue;
                        };
                        let uv = ti
                            .and_then(|i| resolve_obj_index(i, uvs.len()))
                            .and_then(|i| uvs.get(i).copied())
                            .unwrap_or([0.0, 0.0]);
                        let normal = ni
                            .and_then(|i| resolve_obj_index(i, normals.len()))
                            .and_then(|i| normals.get(i).copied())
                            .unwrap_or(Vec3::ZERO);
                        verts.push(CsgVertex::new(pos, normal, uv));
                    }
                    if verts.len() >= 3 {
                        if let Some(mut poly) = CsgPolygon::from_vertices(verts, None) {
                            for v in &mut poly.vertices {
                                if v.normal.length_squared() < 1e-6 {
                                    v.normal = poly.plane.normal;
                                }
                            }
                            polys.push(poly);
                        }
                    }
                }
                _ => {}
            }
        }
        Self { polygons: polys }.transformed(mat)
    }

    pub fn to_triangles(&self) -> Vec<[CsgVertex; 3]> {
        let mut tris = Vec::new();
        for poly in &self.polygons {
            if poly.vertices.len() < 3 {
                continue;
            }
            let v0 = poly.vertices[0];
            for i in 1..poly.vertices.len() - 1 {
                let v1 = poly.vertices[i];
                let v2 = poly.vertices[i + 1];
                let area2 = (v1.pos - v0.pos).cross(v2.pos - v0.pos).length_squared();
                if area2 > 1e-10 {
                    tris.push([v0, v1, v2]);
                }
            }
        }
        tris
    }

    pub fn triangle_count(&self) -> usize {
        self.to_triangles().len()
    }

    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for poly in &self.polygons {
            for v in &poly.vertices {
                bmin = bmin.min(v.pos);
                bmax = bmax.max(v.pos);
            }
        }
        if !bmin.is_finite() {
            return ([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]);
        }
        (bmin.to_array(), bmax.to_array())
    }

    /// Exports the CSG mesh to a standalone Wavefront `.obj` string with positions, UVs, and normals.
    pub fn to_obj_string(&self, object_name: &str) -> String {
        let tris = self.to_triangles();
        let mut out = String::with_capacity(tris.len() * 140 + 64);
        let clean_name: String = object_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        out.push_str("# BludosBittenEngine Baked CSG Mesh\n");
        out.push_str(&format!("o {}\n", if clean_name.is_empty() { "CSGMesh" } else { &clean_name }));

        for tri in &tris {
            for v in tri {
                out.push_str(&format!("v {:.6} {:.6} {:.6}\n", v.pos.x, v.pos.y, v.pos.z));
            }
        }
        for tri in &tris {
            for v in tri {
                out.push_str(&format!("vt {:.6} {:.6}\n", v.uv[0], v.uv[1]));
            }
        }
        for tri in &tris {
            for v in tri {
                let n = if v.normal.length_squared() > 1e-6 {
                    v.normal.normalize()
                } else {
                    (tri[1].pos - tri[0].pos)
                        .cross(tri[2].pos - tri[0].pos)
                        .normalize_or_zero()
                };
                out.push_str(&format!("vn {:.6} {:.6} {:.6}\n", n.x, n.y, n.z));
            }
        }
        for (idx, _) in tris.iter().enumerate() {
            let i0 = idx * 3 + 1;
            let i1 = i0 + 1;
            let i2 = i0 + 2;
            out.push_str(&format!("f {i0}/{i0}/{i0} {i1}/{i1}/{i1} {i2}/{i2}/{i2}\n"));
        }
        out
    }
}

fn resolve_obj_index(idx: isize, len: usize) -> Option<usize> {
    if idx > 0 {
        let u = (idx - 1) as usize;
        (u < len).then_some(u)
    } else if idx < 0 {
        let off = (-idx) as usize;
        (off <= len).then_some(len - off)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh_volume_estimate(mesh: &CsgMesh) -> f32 {
        let mut vol = 0.0_f32;
        for [a, b, c] in mesh.to_triangles() {
            vol += a.pos.dot(b.pos.cross(c.pos)) / 6.0;
        }
        vol.abs()
    }

    #[test]
    fn csg_union_combines_two_overlapping_cubes() {
        let a = CsgMesh::cube(Mat4::IDENTITY); // [-0.5, 0.5]^3, vol = 1.0
        let b = CsgMesh::cube(Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0))); // [0.0, 1.0] x [-0.5, 0.5]^2, vol = 1.0
        let u = a.union(&b);
        assert!(!u.is_empty());
        let (bmin, bmax) = u.bounds();
        assert!((bmin[0] - (-0.5)).abs() < 1e-3);
        assert!((bmax[0] - 1.0).abs() < 1e-3);
        // Combined volume should be 1.5 (1.0 + 1.0 - 0.5 overlap)
        let vol = mesh_volume_estimate(&u);
        assert!((vol - 1.5).abs() < 0.05, "expected union volume ~1.5, got {vol}");
    }

    #[test]
    fn csg_subtract_carves_hole_through_wall() {
        // Wall: 4 x 3 x 0.4 centered at origin -> vol = 4.8
        let wall = CsgMesh::cube(Mat4::from_scale(Vec3::new(4.0, 3.0, 0.4)));
        // Doorway cutter: 1 x 2 x 1 centered at (0, -0.5, 0) -> cuts 1 x 2 x 0.4 = 0.8
        let door = CsgMesh::cube(
            Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0))
                * Mat4::from_scale(Vec3::new(1.0, 2.0, 1.0)),
        );
        let carved = wall.subtract(&door);
        assert!(!carved.is_empty());
        let vol = mesh_volume_estimate(&carved);
        assert!(
            (vol - 4.0).abs() < 0.08,
            "expected carved wall volume ~4.0 (4.8 - 0.8), got {vol}"
        );
    }

    #[test]
    fn csg_intersect_keeps_only_overlap_volume() {
        let a = CsgMesh::cube(Mat4::IDENTITY);
        let b = CsgMesh::cube(Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)));
        let inter = a.intersect(&b);
        assert!(!inter.is_empty());
        let vol = mesh_volume_estimate(&inter);
        assert!(
            (vol - 0.5).abs() < 0.05,
            "expected intersection volume ~0.5, got {vol}"
        );
    }

    #[test]
    fn csg_obj_bake_roundtrips_and_chains_second_boolean() {
        let a = CsgMesh::cube(Mat4::IDENTITY);
        let b = CsgMesh::cube(Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)));
        let unioned = a.union(&b);
        let obj = unioned.to_obj_string("MyUnion");
        assert!(obj.contains("o MyUnion"));
        assert!(obj.contains("\nf "));

        // Reload baked OBJ and subtract a cylinder from it (chaining CSG!)
        let reloaded = CsgMesh::from_obj_str(&obj, Mat4::IDENTITY);
        assert_eq!(reloaded.triangle_count(), unioned.triangle_count());
        let cutter = CsgMesh::cylinder(Mat4::from_scale(Vec3::new(0.4, 2.0, 0.4)), 12);
        let carved = reloaded.subtract(&cutter);
        assert!(!carved.is_empty());
        assert!(mesh_volume_estimate(&carved) < mesh_volume_estimate(&reloaded));
    }
}
