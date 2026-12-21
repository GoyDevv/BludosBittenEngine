use crate::model::{NodeKind, SceneDocument};

pub fn scene_wind_multiplier(scene: &SceneDocument) -> (f32, usize) {
    let mut sum_mult = 0.0_f32;
    let mut count = 0usize;
    for node in &scene.nodes {
        if node.kind == NodeKind::WindZone3D && scene.is_effectively_visible(node.id) {
            let strength = node.wind_zone.strength.clamp(0.0, 40.0);
            let turb = node.wind_zone.turbulence.clamp(0.0, 4.0);
            let m = (strength / 4.0) * (1.0 + turb * 0.35);
            sum_mult += m;
            count += 1;
        }
    }
    if count == 0 {
        (1.0, 0)
    } else {
        ((sum_mult / count as f32).clamp(0.15, 3.0), count)
    }
}

pub fn effective_scene_wind_sway(scene: &SceneDocument, base_sway: f32) -> f32 {
    if base_sway <= 1e-4 {
        return 0.0;
    }
    let (mult, _) = scene_wind_multiplier(scene);
    (base_sway * mult).clamp(0.0, 2.0)
}
