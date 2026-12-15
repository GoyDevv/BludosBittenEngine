use bbe_core::Vec3;
use std::f32::consts::TAU;

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum SkyMode {
    Procedural,
    AtmosphericRayleighMie,
    CustomTexture,
}

#[derive(Copy, Clone, Debug)]
pub struct CelestialState {
    pub sun_direction: Vec3,
    pub moon_direction: Vec3,
    pub sun_color: Vec3,
    pub sun_intensity: f32,
    pub moon_color: Vec3,
    pub moon_intensity: f32,
    pub is_day: bool,
}

#[derive(Clone, Debug)]
pub struct EnvironmentNode {
    pub sky_mode: SkyMode,
    pub time_of_day_hours: f32,
    pub sun_azimuth_deg: f32,
    pub turbidity: f32,
    pub zenith_color: Vec3,
    pub horizon_color: Vec3,
    pub ground_color: Vec3,
    pub custom_skybox_asset: Option<String>,
    pub gi_enabled: bool,
    pub gi_intensity: f32,
    pub exposure: f32,
}

impl Default for EnvironmentNode {
    fn default() -> Self {
        Self {
            sky_mode: SkyMode::AtmosphericRayleighMie,
            time_of_day_hours: 10.5,
            sun_azimuth_deg: 38.0,
            turbidity: 2.0,
            zenith_color: Vec3::new(0.05, 0.14, 0.42),
            horizon_color: Vec3::new(0.68, 0.72, 0.80),
            ground_color: Vec3::new(0.14, 0.13, 0.12),
            custom_skybox_asset: None,
            gi_enabled: true,
            gi_intensity: 1.0,
            exposure: 0.95,
        }
    }
}

impl EnvironmentNode {
    pub fn set_time_of_day(&mut self, hours: f32) {
        self.time_of_day_hours = hours.rem_euclid(24.0);
    }

    pub fn evaluate_celestial(&self) -> CelestialState {
        let day_fraction = self.time_of_day_hours.rem_euclid(24.0) / 24.0;
        let elevation = (day_fraction - 0.25) * TAU;
        let az = self.sun_azimuth_deg.to_radians();

        let sun_y = elevation.sin();
        let sun_horiz = elevation.cos();
        let sun_direction = Vec3::new(sun_horiz * az.cos(), sun_y, sun_horiz * az.sin()).normalize();
        let moon_direction = -sun_direction;

        let sun_factor = ((sun_y + 0.08) / 0.38).clamp(0.0, 1.0);
        let warm_horizon = Vec3::new(1.0, 0.52, 0.24);
        let noon_white = Vec3::new(1.0, 0.95, 0.88);
        let sun_color = warm_horizon.lerp(noon_white, sun_y.clamp(0.0, 1.0).powf(0.55));
        let sun_intensity = if sun_y > -0.05 {
            4.2 * sun_factor
        } else {
            0.0
        };

        let moon_y = moon_direction.y;
        let moon_factor = ((moon_y + 0.05) / 0.35).clamp(0.0, 1.0);
        let moon_color = Vec3::new(0.55, 0.68, 0.96);
        let moon_intensity = if moon_y > -0.04 {
            0.42 * moon_factor
        } else {
            0.0
        };

        CelestialState {
            sun_direction,
            moon_direction,
            sun_color,
            sun_intensity,
            moon_color,
            moon_intensity,
            is_day: sun_y >= 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SunLightNode {
    pub enabled: bool,
    pub follow_environment_time: bool,
    pub intensity_scale: f32,
    pub color_override: Option<Vec3>,
    pub cast_shadows: bool,
    pub shadow_distance: f32,
    pub shadow_bias: f32,
}

impl Default for SunLightNode {
    fn default() -> Self {
        Self {
            enabled: true,
            follow_environment_time: true,
            intensity_scale: 1.0,
            color_override: None,
            cast_shadows: true,
            shadow_distance: 80.0,
            shadow_bias: 0.0006,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct ResolvedDirectionalLight {
    pub active: bool,
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub cast_shadows: bool,
}

impl SunLightNode {
    pub fn resolve(&self, env: &EnvironmentNode) -> ResolvedDirectionalLight {
        if !self.enabled {
            return ResolvedDirectionalLight {
                active: false,
                direction: Vec3::Y,
                color: Vec3::ZERO,
                intensity: 0.0,
                cast_shadows: false,
            };
        }
        let cel = env.evaluate_celestial();
        let (direction, base_color, base_intensity) = if cel.is_day {
            (cel.sun_direction, cel.sun_color, cel.sun_intensity)
        } else {
            (cel.moon_direction, cel.moon_color, cel.moon_intensity)
        };
        ResolvedDirectionalLight {
            active: base_intensity * self.intensity_scale > 1e-4,
            direction,
            color: self.color_override.unwrap_or(base_color),
            intensity: (base_intensity * self.intensity_scale).max(0.0),
            cast_shadows: self.cast_shadows,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PointLightNode {
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub range: f32,
    pub cast_shadows: bool,
}

impl Default for PointLightNode {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 2.0, 0.0),
            color: Vec3::ONE,
            intensity: 10.0,
            range: 12.0,
            cast_shadows: false,
        }
    }
}

impl PointLightNode {
    pub fn attenuation(&self, distance: f32) -> f32 {
        if self.range <= 0.0 || distance >= self.range {
            return 0.0;
        }
        let d = distance.max(0.0);
        let ratio = d / self.range;
        let window = (1.0 - ratio * ratio * ratio * ratio).max(0.0);
        (window * window) / (d * d + 1.0)
    }
}

#[derive(Clone, Debug)]
pub struct SpotLightNode {
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub range: f32,
    pub inner_cone_deg: f32,
    pub outer_cone_deg: f32,
    pub cast_shadows: bool,
}

impl Default for SpotLightNode {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 3.0, 0.0),
            direction: Vec3::NEG_Y,
            color: Vec3::ONE,
            intensity: 15.0,
            range: 16.0,
            inner_cone_deg: 20.0,
            outer_cone_deg: 35.0,
            cast_shadows: false,
        }
    }
}

impl SpotLightNode {
    pub fn distance_attenuation(&self, distance: f32) -> f32 {
        if self.range <= 0.0 || distance >= self.range {
            return 0.0;
        }
        let d = distance.max(0.0);
        let ratio = d / self.range;
        let window = (1.0 - ratio * ratio * ratio * ratio).max(0.0);
        (window * window) / (d * d + 1.0)
    }

    pub fn angular_attenuation(&self, light_to_point_dir: Vec3) -> f32 {
        let spot_dir = self.direction.normalize_or_zero();
        let target_dir = light_to_point_dir.normalize_or_zero();
        let inner_rad = self.inner_cone_deg.clamp(0.0, 89.5).to_radians();
        let outer_rad = self
            .outer_cone_deg
            .clamp(self.inner_cone_deg.clamp(0.0, 89.5) + 0.01, 90.0)
            .to_radians();
        let cos_inner = inner_rad.cos();
        let cos_outer = outer_rad.cos();
        let cos_angle = spot_dir.dot(target_dir);
        let t = ((cos_angle - cos_outer) / (cos_inner - cos_outer).max(1e-5)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub fn attenuation(&self, world_pos: Vec3) -> f32 {
        let delta = world_pos - self.position;
        let distance = delta.length();
        if distance <= 1e-6 {
            return if self.range > 0.0 { 1.0 } else { 0.0 };
        }
        self.distance_attenuation(distance) * self.angular_attenuation(delta / distance)
    }
}

#[derive(Clone, Debug)]
pub struct MeshNode {
    pub primitive: String,
    pub position: Vec3,
    pub scale: Vec3,
    pub base_color: Vec3,
    pub metallic: f32,
    pub roughness: f32,
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Environment(EnvironmentNode),
    SunLight(SunLightNode),
    PointLight(PointLightNode),
    SpotLight(SpotLightNode),
    Mesh(MeshNode),
}

#[derive(Clone, Debug)]
pub struct SceneNode {
    pub id: u32,
    pub name: String,
    pub kind: NodeKind,
}

pub struct SceneTree {
    pub nodes: Vec<SceneNode>,
}

impl SceneTree {
    pub fn default_scene() -> Self {
        Self {
            nodes: vec![
                SceneNode {
                    id: 1,
                    name: "Environment".to_string(),
                    kind: NodeKind::Environment(EnvironmentNode::default()),
                },
                SceneNode {
                    id: 2,
                    name: "SunLight".to_string(),
                    kind: NodeKind::SunLight(SunLightNode::default()),
                },
                SceneNode {
                    id: 3,
                    name: "Cube".to_string(),
                    kind: NodeKind::Mesh(MeshNode {
                        primitive: "Cube".to_string(),
                        position: Vec3::new(0.0, 0.5, 0.0),
                        scale: Vec3::ONE,
                        base_color: Vec3::new(0.75, 0.78, 0.82),
                        metallic: 0.0,
                        roughness: 0.45,
                    }),
                },
            ],
        }
    }

    pub fn add_node(&mut self, name: impl Into<String>, kind: NodeKind) -> u32 {
        let next_id = self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        self.nodes.push(SceneNode {
            id: next_id,
            name: name.into(),
            kind,
        });
        next_id
    }

    pub fn remove_node(&mut self, id: u32) -> Option<SceneNode> {
        let idx = self.nodes.iter().position(|n| n.id == id)?;
        Some(self.nodes.remove(idx))
    }

    pub fn node(&self, id: u32) -> Option<&SceneNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: u32) -> Option<&mut SceneNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn environment(&self) -> Option<&EnvironmentNode> {
        self.nodes.iter().find_map(|n| match &n.kind {
            NodeKind::Environment(e) => Some(e),
            _ => None,
        })
    }

    pub fn environment_mut(&mut self) -> Option<&mut EnvironmentNode> {
        self.nodes.iter_mut().find_map(|n| match &mut n.kind {
            NodeKind::Environment(e) => Some(e),
            _ => None,
        })
    }

    pub fn sun_light(&self) -> Option<&SunLightNode> {
        self.nodes.iter().find_map(|n| match &n.kind {
            NodeKind::SunLight(l) => Some(l),
            _ => None,
        })
    }

    pub fn sun_light_mut(&mut self) -> Option<&mut SunLightNode> {
        self.nodes.iter_mut().find_map(|n| match &mut n.kind {
            NodeKind::SunLight(l) => Some(l),
            _ => None,
        })
    }

    pub fn point_lights(&self) -> impl Iterator<Item = &PointLightNode> {
        self.nodes.iter().filter_map(|n| match &n.kind {
            NodeKind::PointLight(l) => Some(l),
            _ => None,
        })
    }

    pub fn spot_lights(&self) -> impl Iterator<Item = &SpotLightNode> {
        self.nodes.iter().filter_map(|n| match &n.kind {
            NodeKind::SpotLight(l) => Some(l),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{NodeKind, PointLightNode, SceneTree, SkyMode, SpotLightNode};
    use bbe_core::Vec3;

    #[test]
    fn default_scene_starts_with_environment_sunlight_and_cube() {
        let tree = SceneTree::default_scene();
        assert_eq!(tree.nodes.len(), 3);
        assert_eq!(tree.nodes[0].name, "Environment");
        assert_eq!(tree.nodes[1].name, "SunLight");
        assert_eq!(tree.nodes[2].name, "Cube");
        assert_eq!(
            tree.environment().unwrap().sky_mode,
            SkyMode::AtmosphericRayleighMie
        );
    }

    #[test]
    fn time_of_day_transitions_between_sun_and_moon_and_respects_light_toggle() {
        let mut tree = SceneTree::default_scene();
        tree.environment_mut().unwrap().set_time_of_day(12.0);
        let noon = tree
            .sun_light()
            .unwrap()
            .resolve(tree.environment().unwrap());
        assert!(noon.active);
        assert!(noon.direction.y > 0.9);
        assert!(noon.intensity > 3.5);

        tree.environment_mut().unwrap().set_time_of_day(0.0);
        let midnight = tree
            .sun_light()
            .unwrap()
            .resolve(tree.environment().unwrap());
        assert!(midnight.active);
        assert!(midnight.direction.y > 0.9);
        assert!(midnight.intensity < 1.0);
        assert!(midnight.color.z > midnight.color.x);

        tree.sun_light_mut().unwrap().enabled = false;
        let disabled = tree
            .sun_light()
            .unwrap()
            .resolve(tree.environment().unwrap());
        assert!(!disabled.active);
        assert!(!disabled.cast_shadows);
    }

    #[test]
    fn add_and_remove_point_and_spot_lights_in_scene_tree() {
        let mut tree = SceneTree::default_scene();
        let point_id = tree.add_node(
            "TorchLight",
            NodeKind::PointLight(PointLightNode {
                position: Vec3::new(2.0, 1.5, -1.0),
                color: Vec3::new(1.0, 0.72, 0.38),
                intensity: 18.0,
                range: 10.0,
                cast_shadows: true,
            }),
        );
        let spot_id = tree.add_node(
            "KeySpot",
            NodeKind::SpotLight(SpotLightNode {
                position: Vec3::new(0.0, 5.0, 0.0),
                direction: Vec3::NEG_Y,
                color: Vec3::new(0.95, 0.98, 1.0),
                intensity: 24.0,
                range: 15.0,
                inner_cone_deg: 15.0,
                outer_cone_deg: 30.0,
                cast_shadows: true,
            }),
        );

        assert_eq!(point_id, 4);
        assert_eq!(spot_id, 5);
        assert_eq!(tree.nodes.len(), 5);
        assert_eq!(tree.point_lights().count(), 1);
        assert_eq!(tree.spot_lights().count(), 1);

        let point = tree.point_lights().next().unwrap();
        assert_eq!(point.position, Vec3::new(2.0, 1.5, -1.0));
        assert!(point.cast_shadows);
        assert!(point.attenuation(0.0) > point.attenuation(3.0));
        assert!(point.attenuation(3.0) > 0.0);
        assert_eq!(point.attenuation(10.0), 0.0);
        assert_eq!(point.attenuation(14.0), 0.0);

        let spot = tree.spot_lights().next().unwrap();
        assert_eq!(spot.inner_cone_deg, 15.0);
        assert_eq!(spot.outer_cone_deg, 30.0);
        assert!(spot.cast_shadows);
        let center_hit = spot.attenuation(Vec3::new(0.0, 2.0, 0.0));
        let edge_hit = spot.attenuation(Vec3::new(1.2, 2.0, 0.0));
        let outside_hit = spot.attenuation(Vec3::new(4.0, 2.0, 0.0));
        assert!(center_hit > edge_hit);
        assert!(edge_hit > 0.0);
        assert_eq!(outside_hit, 0.0);

        let removed_point = tree.remove_node(point_id).unwrap();
        assert_eq!(removed_point.name, "TorchLight");
        assert_eq!(tree.point_lights().count(), 0);
        assert!(tree.remove_node(point_id).is_none());
        assert_eq!(tree.nodes.len(), 4);

        let removed_spot = tree.remove_node(spot_id).unwrap();
        assert_eq!(removed_spot.name, "KeySpot");
        assert_eq!(tree.spot_lights().count(), 0);
        assert_eq!(tree.nodes.len(), 3);
    }
}
