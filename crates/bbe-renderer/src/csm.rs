use bbe_core::{Mat4, Vec3, Vec4};

pub const CASCADE_COUNT: usize = 2;

#[derive(Copy, Clone, Debug)]
pub struct CsmConfig {
    pub shadow_map_resolution: u32,
    pub split_lambda: f32,
    pub near_plane: f32,
    pub shadow_distance: f32,
    pub z_pullback: f32,
}

impl Default for CsmConfig {
    fn default() -> Self {
        Self {
            shadow_map_resolution: 1024,
            split_lambda: 0.75,
            near_plane: 0.1,
            shadow_distance: 80.0,
            z_pullback: 25.0,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CascadeSlice {
    pub split_near: f32,
    pub split_far: f32,
    pub view_proj: Mat4,
    pub light_view: Mat4,
    pub light_proj: Mat4,
    pub texel_world_size: f32,
    pub bounding_radius: f32,
    pub snapped_center_ls: Vec3,
}

#[derive(Copy, Clone, Debug)]
pub struct CsmData {
    pub cascades: [CascadeSlice; CASCADE_COUNT],
    pub split_depths: [f32; CASCADE_COUNT],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct CsmGpuUniform {
    pub light_view_proj: [[[f32; 4]; 4]; CASCADE_COUNT],
    pub split_depths: [f32; 4],
}

pub fn compute_practical_splits(
    near_plane: f32,
    far_plane: f32,
    lambda: f32,
) -> [f32; CASCADE_COUNT] {
    assert!(near_plane > 0.0);
    assert!(far_plane > near_plane);
    assert!((0.0..=1.0).contains(&lambda));

    let mut splits = [0.0f32; CASCADE_COUNT];
    let ratio = far_plane / near_plane;
    let range = far_plane - near_plane;

    for (index, slot) in splits.iter_mut().enumerate() {
        let p = (index + 1) as f32 / CASCADE_COUNT as f32;
        let log_split = near_plane * ratio.powf(p);
        let uniform_split = near_plane + range * p;
        *slot = lambda * log_split + (1.0 - lambda) * uniform_split;
    }

    splits[CASCADE_COUNT - 1] = far_plane;
    splits
}

pub fn reverse_z_orthographic_rh(
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> Mat4 {
    assert!(right > left);
    assert!(top > bottom);
    assert!(far > near);
    Mat4::orthographic_rh(left, right, bottom, top, far, near)
}

pub fn standard_z_orthographic_rh(
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> Mat4 {
    assert!(right > left);
    assert!(top > bottom);
    assert!(far > near);
    Mat4::orthographic_rh(left, right, bottom, top, near, far)
}

fn view_space_frustum_corners(
    fov_y_rad: f32,
    aspect: f32,
    slice_near: f32,
    slice_far: f32,
) -> [Vec3; 8] {
    let tan_half_fov = (fov_y_rad * 0.5).tan();
    let near_h = slice_near * tan_half_fov;
    let near_w = near_h * aspect;
    let far_h = slice_far * tan_half_fov;
    let far_w = far_h * aspect;

    [
        Vec3::new(-near_w, -near_h, -slice_near),
        Vec3::new(near_w, -near_h, -slice_near),
        Vec3::new(-near_w, near_h, -slice_near),
        Vec3::new(near_w, near_h, -slice_near),
        Vec3::new(-far_w, -far_h, -slice_far),
        Vec3::new(far_w, -far_h, -slice_far),
        Vec3::new(-far_w, far_h, -slice_far),
        Vec3::new(far_w, far_h, -slice_far),
    ]
}

fn light_up_vector(sun_dir: Vec3) -> Vec3 {
    if sun_dir.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    }
}

pub fn compute_camera_following_shadow_matrix(
    focus_center: Vec3,
    sun_dir_to_light: Vec3,
    shadow_distance: f32,
    shadow_map_resolution: u32,
) -> Mat4 {
    let raw_sun = sun_dir_to_light.normalize_or_zero();
    let sun_dir = if raw_sun.length_squared() < 1e-6 {
        Vec3::new(0.45, 0.78, 0.42).normalize()
    } else {
        raw_sun
    };
    let up = light_up_vector(sun_dir);
    let light_basis = Mat4::look_at_rh(Vec3::ZERO, -sun_dir, up);
    let inv_light_basis = light_basis.inverse();
    let resolution = shadow_map_resolution.max(1) as f32;
    let clamped_dist = shadow_distance.abs().clamp(12.0, 120.0);
    let radius = ((clamped_dist * 0.5) * 4.0).ceil() / 4.0;
    let texel_world_size = (2.0 * radius) / resolution;

    let center_ls = light_basis.transform_point3(focus_center);
    let snapped_x = (center_ls.x / texel_world_size).round() * texel_world_size;
    let snapped_y = (center_ls.y / texel_world_size).round() * texel_world_size;
    let z_step = (texel_world_size * 4.0).max(0.25);
    let snapped_z = (center_ls.z / z_step).round() * z_step;
    let snapped_center_ls = Vec3::new(snapped_x, snapped_y, snapped_z);
    let snapped_center_ws = inv_light_basis.transform_point3(snapped_center_ls);

    let z_pullback = radius * 1.5 + 25.0;
    let light_eye = snapped_center_ws + sun_dir * (radius + z_pullback);
    let light_view = Mat4::look_at_rh(light_eye, snapped_center_ws, up);
    let light_proj = standard_z_orthographic_rh(
        -radius,
        radius,
        -radius,
        radius,
        0.5,
        2.0 * radius + z_pullback + 0.5 * z_step,
    );
    light_proj * light_view
}

impl CsmData {
    fn compute_internal(
        camera_view: Mat4,
        fov_y_rad: f32,
        aspect: f32,
        sun_dir_to_light: Vec3,
        config: CsmConfig,
        reverse_z: bool,
    ) -> Self {
        assert!(config.shadow_map_resolution > 0);
        assert!(fov_y_rad > 0.0 && fov_y_rad < std::f32::consts::PI);
        assert!(aspect > 0.0);

        let sun_dir = sun_dir_to_light.normalize();
        assert!(sun_dir.is_finite());

        let up = light_up_vector(sun_dir);
        let light_basis = Mat4::look_at_rh(Vec3::ZERO, -sun_dir, up);
        let inv_light_basis = light_basis.inverse();
        let inv_camera_view = camera_view.inverse();

        let split_depths = compute_practical_splits(
            config.near_plane,
            config.shadow_distance,
            config.split_lambda,
        );

        let resolution = config.shadow_map_resolution as f32;
        let mut cascades = [CascadeSlice {
            split_near: 0.0,
            split_far: 0.0,
            view_proj: Mat4::IDENTITY,
            light_view: Mat4::IDENTITY,
            light_proj: Mat4::IDENTITY,
            texel_world_size: 0.0,
            bounding_radius: 0.0,
            snapped_center_ls: Vec3::ZERO,
        }; CASCADE_COUNT];

        let mut prev_split = config.near_plane;
        for (i, &split_far) in split_depths.iter().enumerate() {
            let view_corners = view_space_frustum_corners(fov_y_rad, aspect, prev_split, split_far);

            let mut view_center = Vec3::ZERO;
            for corner in &view_corners {
                view_center += *corner;
            }
            view_center /= 8.0;

            let mut raw_radius = 0.0f32;
            for corner in &view_corners {
                raw_radius = raw_radius.max(corner.distance(view_center));
            }
            let padded_radius = raw_radius * (1.0 + 2.0 / resolution);
            let bounding_radius = (padded_radius * 16.0).ceil() / 16.0;
            let texel_world_size = (2.0 * bounding_radius) / resolution;

            let center_ws = inv_camera_view.transform_point3(view_center);
            let center_ls = light_basis.transform_point3(center_ws);

            let snapped_x = (center_ls.x / texel_world_size).round() * texel_world_size;
            let snapped_y = (center_ls.y / texel_world_size).round() * texel_world_size;
            let z_step = (texel_world_size * 4.0).max(0.25);
            let snapped_z = (center_ls.z / z_step).round() * z_step;
            let snapped_center_ls = Vec3::new(snapped_x, snapped_y, snapped_z);
            let snapped_center_ws = inv_light_basis.transform_point3(snapped_center_ls);

            let light_eye = snapped_center_ws + sun_dir * (bounding_radius + config.z_pullback);
            let light_view = Mat4::look_at_rh(light_eye, snapped_center_ws, up);

            let ortho_near = 0.0;
            let ortho_far = 2.0 * bounding_radius + config.z_pullback + 0.5 * z_step;
            let light_proj = if reverse_z {
                reverse_z_orthographic_rh(
                    -bounding_radius,
                    bounding_radius,
                    -bounding_radius,
                    bounding_radius,
                    ortho_near,
                    ortho_far,
                )
            } else {
                standard_z_orthographic_rh(
                    -bounding_radius,
                    bounding_radius,
                    -bounding_radius,
                    bounding_radius,
                    ortho_near,
                    ortho_far,
                )
            };

            let view_proj = light_proj * light_view;

            cascades[i] = CascadeSlice {
                split_near: prev_split,
                split_far,
                view_proj,
                light_view,
                light_proj,
                texel_world_size,
                bounding_radius,
                snapped_center_ls,
            };

            prev_split = split_far;
        }

        Self {
            cascades,
            split_depths,
        }
    }

    pub fn compute(
        camera_view: Mat4,
        fov_y_rad: f32,
        aspect: f32,
        sun_dir_to_light: Vec3,
        config: CsmConfig,
    ) -> Self {
        Self::compute_internal(camera_view, fov_y_rad, aspect, sun_dir_to_light, config, true)
    }

    pub fn compute_standard_z(
        camera_view: Mat4,
        fov_y_rad: f32,
        aspect: f32,
        sun_dir_to_light: Vec3,
        config: CsmConfig,
    ) -> Self {
        Self::compute_internal(camera_view, fov_y_rad, aspect, sun_dir_to_light, config, false)
    }

    pub fn select_cascade(&self, view_depth: f32) -> Option<usize> {
        if view_depth < self.cascades[0].split_near {
            return None;
        }
        for (i, &far_depth) in self.split_depths.iter().enumerate() {
            if view_depth <= far_depth {
                return Some(i);
            }
        }
        None
    }

    pub fn to_gpu_uniform(&self) -> CsmGpuUniform {
        CsmGpuUniform {
            light_view_proj: [
                self.cascades[0].view_proj.to_cols_array_2d(),
                self.cascades[1].view_proj.to_cols_array_2d(),
            ],
            split_depths: [
                self.split_depths[0],
                self.split_depths[1],
                self.cascades[0].texel_world_size,
                self.cascades[1].texel_world_size,
            ],
        }
    }
}

pub fn project_world_to_shadow_ndc(view_proj: Mat4, world_pos: Vec3) -> Vec3 {
    let clip = view_proj * Vec4::new(world_pos.x, world_pos.y, world_pos.z, 1.0);
    Vec3::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w)
}

pub fn extract_view_proj_frustum_planes(vp: &[[f32; 4]; 4]) -> [[f32; 4]; 6] {
    let r0 = [vp[0][0], vp[1][0], vp[2][0], vp[3][0]];
    let r1 = [vp[0][1], vp[1][1], vp[2][1], vp[3][1]];
    let r2 = [vp[0][2], vp[1][2], vp[2][2], vp[3][2]];
    let r3 = [vp[0][3], vp[1][3], vp[2][3], vp[3][3]];
    let norm = |p: [f32; 4]| -> [f32; 4] {
        let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        if len > 1e-6 {
            [p[0] / len, p[1] / len, p[2] / len, p[3] / len]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    };
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    [
        norm(add(r3, r0)),
        norm(sub(r3, r0)),
        norm(add(r3, r1)),
        norm(sub(r3, r1)),
        norm(r2),
        norm(sub(r3, r2)),
    ]
}

pub fn sphere_in_frustum(planes: &[[f32; 4]; 6], center: Vec3, radius: f32) -> bool {
    let r = radius.max(0.0);
    for p in planes {
        let dist = p[0] * center.x + p[1] * center.y + p[2] * center.z + p[3];
        if dist < -r {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{
        CASCADE_COUNT, CsmConfig, CsmData, compute_camera_following_shadow_matrix,
        compute_practical_splits, extract_view_proj_frustum_planes, project_world_to_shadow_ndc,
        sphere_in_frustum, standard_z_orthographic_rh, view_space_frustum_corners,
    };
    use bbe_core::{Mat4, Vec3};

    #[test]
    fn practical_splits_are_monotonic_and_match_endpoints() {
        let uniform = compute_practical_splits(0.1, 80.0, 0.0);
        assert_eq!(uniform.len(), CASCADE_COUNT);
        assert!((uniform[0] - 40.05).abs() < 1e-4);
        assert!((uniform[1] - 80.0).abs() < 1e-4);

        let logarithmic = compute_practical_splits(0.1, 80.0, 1.0);
        let expected_log_mid = 0.1_f32 * (80.0_f32 / 0.1_f32).sqrt();
        assert!((logarithmic[0] - expected_log_mid).abs() < 1e-4);
        assert!((logarithmic[1] - 80.0).abs() < 1e-4);

        let practical = compute_practical_splits(0.1, 80.0, 0.75);
        assert!(practical[0] > 0.1);
        assert!(practical[0] > logarithmic[0]);
        assert!(practical[0] < uniform[0]);
        assert!(practical[0] < practical[1]);
        assert!((practical[1] - 80.0).abs() < 1e-4);
    }

    #[test]
    fn cascade_bounds_contain_frustum_and_use_reverse_z() {
        let config = CsmConfig {
            shadow_map_resolution: 1024,
            split_lambda: 0.75,
            near_plane: 0.1,
            shadow_distance: 80.0,
            z_pullback: 25.0,
        };
        let fov_y = 60.0_f32.to_radians();
        let aspect = 16.0 / 9.0;
        let camera_view = Mat4::look_at_rh(
            Vec3::new(4.0, 3.5, 10.0),
            Vec3::new(-1.0, 1.0, -5.0),
            Vec3::Y,
        );
        let sun_dir = Vec3::new(0.58, 0.68, 0.45).normalize();

        let csm = CsmData::compute(camera_view, fov_y, aspect, sun_dir, config);
        let inv_view = camera_view.inverse();

        assert!((csm.cascades[0].split_near - config.near_plane).abs() < 1e-5);
        assert!((csm.cascades[0].split_far - csm.cascades[1].split_near).abs() < 1e-5);
        assert!((csm.cascades[1].split_far - config.shadow_distance).abs() < 1e-5);
        assert!(csm.cascades[0].bounding_radius < csm.cascades[1].bounding_radius);
        assert!(csm.cascades[0].texel_world_size < csm.cascades[1].texel_world_size);

        for cascade in &csm.cascades {
            let corners_vs = view_space_frustum_corners(
                fov_y,
                aspect,
                cascade.split_near,
                cascade.split_far,
            );
            for corner_vs in &corners_vs {
                let corner_ws = inv_view.transform_point3(*corner_vs);
                let ndc = project_world_to_shadow_ndc(cascade.view_proj, corner_ws);
                assert!(
                    ndc.x >= -1.0001 && ndc.x <= 1.0001,
                    "x out of bounds: {}",
                    ndc.x
                );
                assert!(
                    ndc.y >= -1.0001 && ndc.y <= 1.0001,
                    "y out of bounds: {}",
                    ndc.y
                );
                assert!(
                    ndc.z >= -0.0001 && ndc.z <= 1.0001,
                    "z out of bounds: {}",
                    ndc.z
                );
            }

            let center_ws = inv_view.transform_point3(Vec3::new(
                0.0,
                0.0,
                -0.5 * (cascade.split_near + cascade.split_far),
            ));
            let closer_to_sun = center_ws + sun_dir * 2.0;
            let farther_from_sun = center_ws - sun_dir * 2.0;
            let ndc_closer = project_world_to_shadow_ndc(cascade.view_proj, closer_to_sun);
            let ndc_farther = project_world_to_shadow_ndc(cascade.view_proj, farther_from_sun);
            assert!(
                ndc_closer.z > ndc_farther.z,
                "Reverse-Z violated: closer z={} <= farther z={}",
                ndc_closer.z,
                ndc_farther.z
            );
        }
    }

    #[test]
    fn standard_z_csm_and_camera_following_shadow_matrix_map_closer_to_smaller_depth() {
        let config = CsmConfig::default();
        let camera_view = Mat4::look_at_rh(Vec3::new(0.0, 4.0, 12.0), Vec3::ZERO, Vec3::Y);
        let sun_dir = Vec3::new(0.58, 0.68, 0.45).normalize();
        let csm_std = CsmData::compute_standard_z(
            camera_view,
            50.0_f32.to_radians(),
            16.0 / 9.0,
            sun_dir,
            config,
        );
        let closer = sun_dir * 2.0;
        let farther = -sun_dir * 2.0;
        let ndc_c = project_world_to_shadow_ndc(csm_std.cascades[0].view_proj, closer);
        let ndc_f = project_world_to_shadow_ndc(csm_std.cascades[0].view_proj, farther);
        assert!(ndc_c.z < ndc_f.z);

        let mat_a = compute_camera_following_shadow_matrix(Vec3::new(10.0, 0.0, -5.0), sun_dir, 14.0, 1024);
        let mat_b = compute_camera_following_shadow_matrix(Vec3::new(10.17, 0.0, -4.83), sun_dir, 14.0, 1024);
        let focus = Vec3::new(10.0, 0.0, -5.0);
        let ndc_focus = project_world_to_shadow_ndc(mat_a, focus);
        assert!(ndc_focus.x.abs() < 0.05);
        assert!(ndc_focus.y.abs() < 0.05);
        assert!(ndc_focus.z > 0.0 && ndc_focus.z < 1.0);
        let ndc_focus_closer = project_world_to_shadow_ndc(mat_a, focus + sun_dir * 3.0);
        assert!(ndc_focus_closer.z < ndc_focus.z);

        let tx_a = (project_world_to_shadow_ndc(mat_a, focus).x * 0.5 + 0.5) * 1024.0;
        let tx_b = (project_world_to_shadow_ndc(mat_b, focus).x * 0.5 + 0.5) * 1024.0;
        let dx = tx_b - tx_a;
        assert!((dx - dx.round()).abs() < 1e-3);
    }

    #[test]
    fn texel_snapping_eliminates_subtexel_shimmer_across_camera_motion() {
        let config = CsmConfig {
            shadow_map_resolution: 1024,
            split_lambda: 0.75,
            near_plane: 0.1,
            shadow_distance: 64.0,
            z_pullback: 20.0,
        };
        let fov_y = 50.0_f32.to_radians();
        let aspect = 16.0 / 9.0;
        let sun_dir = Vec3::new(0.42, 0.81, 0.41).normalize();

        let view_a = Mat4::look_at_rh(Vec3::new(0.0, 2.0, 8.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
        let view_b = Mat4::look_at_rh(
            Vec3::new(0.137, 2.083, 7.621),
            Vec3::new(0.45, 1.2, -0.35),
            Vec3::Y,
        );
        let view_c = Mat4::look_at_rh(
            Vec3::new(-1.842, 3.119, 6.204),
            Vec3::new(2.1, 0.75, -4.5),
            Vec3::Y,
        );

        let csm_a = CsmData::compute(view_a, fov_y, aspect, sun_dir, config);
        let csm_b = CsmData::compute(view_b, fov_y, aspect, sun_dir, config);
        let csm_c = CsmData::compute(view_c, fov_y, aspect, sun_dir, config);

        let probe_points = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.25, 0.5, -2.75),
            Vec3::new(-3.1, 2.4, -6.2),
        ];
        let res = config.shadow_map_resolution as f32;

        for cascade_idx in 0..CASCADE_COUNT {
            assert!(
                (csm_a.cascades[cascade_idx].texel_world_size
                    - csm_b.cascades[cascade_idx].texel_world_size)
                    .abs()
                    < 1e-6
            );
            assert!(
                (csm_a.cascades[cascade_idx].texel_world_size
                    - csm_c.cascades[cascade_idx].texel_world_size)
                    .abs()
                    < 1e-6
            );

            for &world_pt in &probe_points {
                let ndc_a =
                    project_world_to_shadow_ndc(csm_a.cascades[cascade_idx].view_proj, world_pt);
                let texel_a_x = (ndc_a.x * 0.5 + 0.5) * res;
                let texel_a_y = (ndc_a.y * 0.5 + 0.5) * res;

                for csm_other in [&csm_b, &csm_c] {
                    let ndc_o = project_world_to_shadow_ndc(
                        csm_other.cascades[cascade_idx].view_proj,
                        world_pt,
                    );
                    let texel_o_x = (ndc_o.x * 0.5 + 0.5) * res;
                    let texel_o_y = (ndc_o.y * 0.5 + 0.5) * res;

                    let delta_x = texel_o_x - texel_a_x;
                    let delta_y = texel_o_y - texel_a_y;
                    let frac_err_x = (delta_x - delta_x.round()).abs();
                    let frac_err_y = (delta_y - delta_y.round()).abs();

                    assert!(
                        frac_err_x < 1e-3,
                        "cascade {} sub-texel X shimmer detected: delta_x={}, err={}",
                        cascade_idx,
                        delta_x,
                        frac_err_x
                    );
                    assert!(
                        frac_err_y < 1e-3,
                        "cascade {} sub-texel Y shimmer detected: delta_y={}, err={}",
                        cascade_idx,
                        delta_y,
                        frac_err_y
                    );
                }
            }
        }
    }

    #[test]
    fn select_cascade_and_gpu_uniform_match_splits() {
        let config = CsmConfig::default();
        let view = Mat4::look_at_rh(Vec3::new(0.0, 2.0, 8.0), Vec3::ZERO, Vec3::Y);
        let csm = CsmData::compute(
            view,
            45.0_f32.to_radians(),
            16.0 / 9.0,
            Vec3::new(0.5, 0.8, 0.3),
            config,
        );

        assert_eq!(csm.select_cascade(0.05), None);
        assert_eq!(csm.select_cascade(0.5), Some(0));
        assert_eq!(csm.select_cascade(csm.split_depths[0]), Some(0));
        assert_eq!(csm.select_cascade(csm.split_depths[0] + 0.5), Some(1));
        assert_eq!(csm.select_cascade(csm.split_depths[1]), Some(1));
        assert_eq!(csm.select_cascade(csm.split_depths[1] + 0.1), None);

        let gpu = csm.to_gpu_uniform();
        assert_eq!(gpu.split_depths[0], csm.split_depths[0]);
        assert_eq!(gpu.split_depths[1], csm.split_depths[1]);
        assert_eq!(gpu.split_depths[2], csm.cascades[0].texel_world_size);
        assert_eq!(gpu.split_depths[3], csm.cascades[1].texel_world_size);
        assert_eq!(
            gpu.light_view_proj[0],
            csm.cascades[0].view_proj.to_cols_array_2d()
        );
        assert_eq!(
            gpu.light_view_proj[1],
            csm.cascades[1].view_proj.to_cols_array_2d()
        );
    }

    #[test]
    fn camera_following_shadow_matrix_honors_and_clamps_shadow_distance() {
        let sun_dir = Vec3::new(0.45, 0.78, 0.42).normalize();
        let focus = Vec3::ZERO;
        let mat_tight = compute_camera_following_shadow_matrix(focus, sun_dir, 12.0, 1024);
        let mat_below = compute_camera_following_shadow_matrix(focus, sun_dir, 4.0, 1024);
        let mat_default = compute_camera_following_shadow_matrix(focus, sun_dir, 36.0, 1024);
        let mat_wide = compute_camera_following_shadow_matrix(focus, sun_dir, 120.0, 1024);
        let mat_above = compute_camera_following_shadow_matrix(focus, sun_dir, 240.0, 1024);

        assert_eq!(mat_tight, mat_below);
        assert_eq!(mat_wide, mat_above);
        assert_ne!(mat_tight, mat_default);
        assert_ne!(mat_default, mat_wide);

        let probe = Vec3::new(10.0, 0.0, 0.0);
        let ndc_tight = project_world_to_shadow_ndc(mat_tight, probe);
        let ndc_wide = project_world_to_shadow_ndc(mat_wide, probe);
        assert!(ndc_tight.x.abs() > ndc_wide.x.abs());
    }

    #[test]
    fn ortho_shadow_frustum_culls_outside_spheres_and_keeps_inside() {
        let ortho = standard_z_orthographic_rh(-10.0, 10.0, -10.0, 10.0, 1.0, 50.0);
        let planes = extract_view_proj_frustum_planes(&ortho.to_cols_array_2d());

        assert!(sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, -25.0), 1.0));
        assert!(sphere_in_frustum(&planes, Vec3::new(8.5, -8.5, -3.0), 1.0));
        assert!(sphere_in_frustum(&planes, Vec3::new(10.5, 0.0, -25.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(10.5, 0.0, -25.0), 0.25));

        assert!(!sphere_in_frustum(&planes, Vec3::new(-12.0, 0.0, -25.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(12.0, 0.0, -25.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(0.0, -12.0, -25.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(0.0, 12.0, -25.0), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, 0.5), 1.0));
        assert!(!sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, -52.0), 1.0));

        let sun_dir = Vec3::new(0.45, 0.78, 0.42).normalize();
        let focus = Vec3::new(5.0, 1.0, -3.0);
        let shadow_vp = compute_camera_following_shadow_matrix(focus, sun_dir, 40.0, 1024);
        let shadow_planes = extract_view_proj_frustum_planes(&shadow_vp.to_cols_array_2d());
        let inv_shadow_vp = shadow_vp.inverse();

        assert!(sphere_in_frustum(&shadow_planes, focus, 1.0));
        assert!(sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(0.5, -0.5, 0.5)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(-1.5, 0.0, 0.5)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(1.5, 0.0, 0.5)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(0.0, -1.5, 0.5)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(0.0, 1.5, 0.5)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(0.0, 0.0, -0.25)),
            1.0,
        ));
        assert!(!sphere_in_frustum(
            &shadow_planes,
            inv_shadow_vp.project_point3(Vec3::new(0.0, 0.0, 1.25)),
            1.0,
        ));
    }

    #[test]
    fn center_ls_z_snapping_eliminates_depth_drift_along_light_axis() {
        let sun_dir = Vec3::new(0.45, 0.78, 0.42).normalize();
        let base_focus = Vec3::new(4.0, 1.0, -3.0);
        let mat_a = compute_camera_following_shadow_matrix(base_focus, sun_dir, 36.0, 1024);
        let mat_b =
            compute_camera_following_shadow_matrix(base_focus + sun_dir * 0.04, sun_dir, 36.0, 1024);
        assert_eq!(
            mat_a.to_cols_array(),
            mat_b.to_cols_array(),
            "micro-shift along light Z axis must snap to identical shadow matrix"
        );
    }
}
