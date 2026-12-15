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
}

#[cfg(test)]
mod tests {
    use super::{SceneTree, SkyMode};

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
}
