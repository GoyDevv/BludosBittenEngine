use crate::navmesh::{NavBakeConfig, NavMesh, NavObstacleBox};
use crate::scene::{EnvironmentNode, MeshNode, NodeKind, PointLightNode, SceneTree, SkyMode, SunLightNode};
use bbe_core::spatial::{Aabb, Ray};
use bbe_core::{SeededRng, Vec3};
use bbe_physics::{BodyHandle, ColliderDesc, PhysicsWorld, RigidBodyDesc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotelGenConfig {
    pub seed: u64,
    pub floor_count: u32,
    /// Number of procedural guest suites per floor (1 or 2).
    pub rooms_per_floor: u8,
    pub floor_height: f32,
    pub corridor_width: f32,
    pub corridor_length: f32,
    pub prop_density: f32,
    pub loot_per_floor: u8,
}

impl Default for HotelGenConfig {
    fn default() -> Self {
        Self {
            seed: 0x0BBE_1999,
            floor_count: 3,
            rooms_per_floor: 2,
            floor_height: 3.6,
            corridor_width: 2.8,
            corridor_length: 16.0,
            prop_density: 0.75,
            loot_per_floor: 3,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum RoomArchetype {
    RottingSuite,
    FloodedCornerRoom,
    BoardedMaintenance,
    AbandonedDeluxe,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum PropKind {
    CardboardBox,
    Suitcase,
    WoodenCrate,
    HotelChair,
    MiniFridge,
}

impl PropKind {
    pub fn half_extents(self) -> [f32; 3] {
        match self {
            Self::CardboardBox => [0.32, 0.28, 0.32],
            Self::Suitcase => [0.36, 0.22, 0.16],
            Self::WoodenCrate => [0.42, 0.42, 0.42],
            Self::HotelChair => [0.28, 0.45, 0.28],
            Self::MiniFridge => [0.35, 0.48, 0.35],
        }
    }

    pub fn mass_kg(self) -> f32 {
        match self {
            Self::CardboardBox => 4.5,
            Self::Suitcase => 8.0,
            Self::WoodenCrate => 14.0,
            Self::HotelChair => 6.5,
            Self::MiniFridge => 26.0,
        }
    }

    pub fn base_color(self) -> [f32; 3] {
        match self {
            Self::CardboardBox => [0.52, 0.38, 0.24],
            Self::Suitcase => [0.26, 0.18, 0.16],
            Self::WoodenCrate => [0.44, 0.31, 0.18],
            Self::HotelChair => [0.32, 0.22, 0.18],
            Self::MiniFridge => [0.64, 0.66, 0.62],
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum EvidenceKind {
    AnomalousStain,
    ScratchedWall,
    CursedDoll,
    GhostOrbAnchor,
    TamperedFuseBox,
}

impl EvidenceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::AnomalousStain => "Anomalous Black Stain",
            Self::ScratchedWall => "Deep Claw Scratches",
            Self::CursedDoll => "Staring Porcelain Doll",
            Self::GhostOrbAnchor => "Thermal Cold Spot",
            Self::TamperedFuseBox => "Sabotaged Fuse Box",
        }
    }

    pub fn score(self) -> u32 {
        match self {
            Self::AnomalousStain => 120,
            Self::ScratchedWall => 160,
            Self::CursedDoll => 240,
            Self::GhostOrbAnchor => 200,
            Self::TamperedFuseBox => 180,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxGeometry {
    pub name: String,
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    pub color: [f32; 3],
    pub blocks_sightline: bool,
    pub blocks_nav: bool,
}

impl BoxGeometry {
    pub fn aabb(&self) -> Aabb {
        Aabb::from_center_half_extents(
            Vec3::from_array(self.center),
            Vec3::from_array(self.half_extents),
        )
    }
}

/// Overhead bathroom storage loft where a player can climb to hide and stack props to block peeking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftHidingSpot {
    pub loft_id: u32,
    pub floor_index: u32,
    pub room_id: u32,
    pub climb_entry_pos: [f32; 3],
    pub hide_interior_pos: [f32; 3],
    pub peek_aperture_pos: [f32; 3],
    pub floor_y: f32,
    pub ledge_bounds_min: [f32; 3],
    pub ledge_bounds_max: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackablePropSpawn {
    pub prop_id: u32,
    pub floor_index: u32,
    pub kind: PropKind,
    pub position: [f32; 3],
    pub half_extents: [f32; 3],
    pub mass_kg: f32,
    pub blocks_sightline: bool,
    pub climbable: bool,
}

impl StackablePropSpawn {
    pub fn aabb_at(&self, pos: [f32; 3]) -> Aabb {
        Aabb::from_center_half_extents(
            Vec3::from_array(pos),
            Vec3::from_array(self.half_extents),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LootSpawn {
    pub loot_id: u32,
    pub floor_index: u32,
    pub label: String,
    pub position: [f32; 3],
    pub value: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvidenceSpawn {
    pub evidence_id: u32,
    pub floor_index: u32,
    pub kind: EvidenceKind,
    pub position: [f32; 3],
    pub verify_radius: f32,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityPeekAnchor {
    pub anchor_id: u32,
    pub floor_index: u32,
    pub room_id: u32,
    pub eye_pos: [f32; 3],
    pub target_loft_id: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotelRoom {
    pub room_id: u32,
    pub floor_index: u32,
    pub archetype: RoomArchetype,
    pub side_sign: f32,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub doorway_pos: [f32; 3],
    pub loft: LoftHidingSpot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotelFloor {
    pub floor_index: u32,
    pub base_y: f32,
    pub elevator_pos: [f32; 3],
    pub stairwell_pos: [f32; 3],
    pub stairwell_locked: bool,
    pub rooms: Vec<HotelRoom>,
    pub light_positions: Vec<([f32; 3], [f32; 3], f32)>,
    pub geometry: Vec<BoxGeometry>,
    pub props: Vec<StackablePropSpawn>,
    pub loot: Vec<LootSpawn>,
    pub evidence: Vec<EvidenceSpawn>,
    pub peek_anchors: Vec<EntityPeekAnchor>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeneratedHotel {
    pub config: HotelGenConfig,
    pub floors: Vec<HotelFloor>,
}

pub struct HotelPhysicsHandles {
    pub static_bodies: Vec<BodyHandle>,
    pub prop_bodies: Vec<(u32, BodyHandle)>,
}

/// Ray-AABB slab intersection returning hit distance `t` in `[0.0, max_t]`.
pub fn ray_aabb_distance(ray: Ray, aabb: Aabb, max_t: f32) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = max_t;

    for axis in 0..3 {
        let orig = ray.origin[axis];
        let dir = ray.direction[axis];
        let min_b = aabb.min[axis];
        let max_b = aabb.max[axis];

        if dir.abs() < 1e-6 {
            if orig < min_b || orig > max_b {
                return None;
            }
        } else {
            let inv_d = 1.0 / dir;
            let mut t1 = (min_b - orig) * inv_d;
            let mut t2 = (max_b - orig) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

/// Returns `true` if a peeking entity at `eye_pos` has an unobstructed line of sight to `target_pos`,
/// testing against both hotel walls and dynamically stacked prop AABBs.
pub fn check_peek_line_of_sight(
    eye_pos: [f32; 3],
    target_pos: [f32; 3],
    wall_occluders: &[Aabb],
    prop_occluders: &[Aabb],
) -> bool {
    let origin = Vec3::from_array(eye_pos);
    let target = Vec3::from_array(target_pos);
    let delta = target - origin;
    let dist = delta.length();
    if dist < 1e-4 {
        return true;
    }
    let ray = Ray {
        origin,
        direction: delta / dist,
    };
    let max_t = (dist - 0.08).max(0.01);

    for &wall in wall_occluders {
        if ray_aabb_distance(ray, wall, max_t).is_some() {
            return false;
        }
    }
    for &prop in prop_occluders {
        if ray_aabb_distance(ray, prop, max_t).is_some() {
            return false;
        }
    }
    true
}

/// Verifies whether a player's camera snapshot captures an `EvidenceSpawn` within FOV, range, and line of sight.
pub fn verify_camera_evidence(
    cam_pos: [f32; 3],
    cam_forward: [f32; 3],
    fov_deg: f32,
    max_distance: f32,
    evidence: &EvidenceSpawn,
    occluders: &[Aabb],
) -> bool {
    let origin = Vec3::from_array(cam_pos);
    let target = Vec3::from_array(evidence.position);
    let delta = target - origin;
    let dist = delta.length();
    if dist < 1e-4 || dist > max_distance.max(evidence.verify_radius) {
        return false;
    }
    let dir = delta / dist;
    let fwd = Vec3::from_array(cam_forward)
        .try_normalize()
        .unwrap_or(Vec3::NEG_Z);
    let half_fov_cos = (fov_deg.clamp(10.0, 120.0) * 0.5).to_radians().cos();
    if fwd.dot(dir) < half_fov_cos {
        return false;
    }
    check_peek_line_of_sight(cam_pos, evidence.position, occluders, &[])
}

impl GeneratedHotel {
    pub fn generate(config: HotelGenConfig) -> Self {
        let floor_count = config.floor_count.clamp(1, 20);
        let rooms_per_floor = config.rooms_per_floor.clamp(1, 2);
        let root_rng = SeededRng::from_seed(config.seed);

        let mut next_room_id = 1u32;
        let mut next_loft_id = 1u32;
        let mut next_prop_id = 1000u32;
        let mut next_loot_id = 1u32;
        let mut next_evidence_id = 1u32;
        let mut next_anchor_id = 1u32;

        let archetypes = [
            RoomArchetype::RottingSuite,
            RoomArchetype::FloodedCornerRoom,
            RoomArchetype::BoardedMaintenance,
            RoomArchetype::AbandonedDeluxe,
        ];
        let prop_kinds = [
            PropKind::CardboardBox,
            PropKind::Suitcase,
            PropKind::WoodenCrate,
            PropKind::HotelChair,
            PropKind::MiniFridge,
        ];
        let evidence_kinds = [
            EvidenceKind::AnomalousStain,
            EvidenceKind::ScratchedWall,
            EvidenceKind::CursedDoll,
            EvidenceKind::GhostOrbAnchor,
            EvidenceKind::TamperedFuseBox,
        ];
        let loot_names = [
            "Tarnished Brass Key",
            "Old Camcorder Tape",
            "Hotel Ledger Page",
            "Silver Pocket Watch",
            "Emergency Battery Pack",
        ];

        let mut floors = Vec::with_capacity(floor_count as usize);
        let half_corr_w = config.corridor_width * 0.5;
        let corr_len = config.corridor_length.clamp(10.0, 32.0);
        let fh = config.floor_height.clamp(3.0, 5.0);
        let wall_t = 0.25f32;

        for floor_idx in 0..floor_count {
            let mut rng = root_rng.fork(floor_idx as u64 + 1);
            let base_y = floor_idx as f32 * fh;
            let wall_mid_y = base_y + fh * 0.5;
            let mut geometry = Vec::new();
            let mut rooms = Vec::new();
            let mut props = Vec::new();
            let mut loot = Vec::new();
            let mut evidence = Vec::new();
            let mut peek_anchors = Vec::new();
            let mut light_positions = Vec::new();

            // Corridor floor slab & ceiling slab.
            geometry.push(BoxGeometry {
                name: format!("F{floor_idx}_CorridorFloor"),
                center: [0.0, base_y - 0.1, corr_len * 0.5],
                half_extents: [half_corr_w + 6.5, 0.1, corr_len * 0.5 + 2.5],
                color: [0.16, 0.14, 0.13],
                blocks_sightline: true,
                blocks_nav: false,
            });
            geometry.push(BoxGeometry {
                name: format!("F{floor_idx}_CorridorCeiling"),
                center: [0.0, base_y + fh - 0.1, corr_len * 0.5],
                half_extents: [half_corr_w + 6.5, 0.1, corr_len * 0.5 + 2.5],
                color: [0.11, 0.10, 0.10],
                blocks_sightline: true,
                blocks_nav: false,
            });

            // Elevator shaft enclosure at z = -1.2 (connecting floors cleanly).
            let elevator_pos = [0.0, base_y, -1.0];
            geometry.push(BoxGeometry {
                name: format!("F{floor_idx}_ElevatorBackWall"),
                center: [0.0, wall_mid_y, -2.2],
                half_extents: [1.3, fh * 0.5, wall_t * 0.5],
                color: [0.22, 0.23, 0.25],
                blocks_sightline: true,
                blocks_nav: true,
            });

            // Stalker stairwell landing at far corridor end (z = corr_len + 1.2).
            let stairwell_pos = [0.0, base_y, corr_len + 1.2];
            let stairwell_locked = floor_idx > 0 && rng.chance(0.45);
            geometry.push(BoxGeometry {
                name: format!("F{floor_idx}_StairwellBackWall"),
                center: [0.0, wall_mid_y, corr_len + 2.4],
                half_extents: [1.8, fh * 0.5, wall_t * 0.5],
                color: [0.19, 0.18, 0.17],
                blocks_sightline: true,
                blocks_nav: true,
            });
            // Low-poly stair steps connecting to next floor.
            if floor_idx + 1 < floor_count {
                let step_count = 6;
                for s in 0..step_count {
                    let frac = (s as f32 + 0.5) / step_count as f32;
                    geometry.push(BoxGeometry {
                        name: format!("F{floor_idx}_StairStep_{s}"),
                        center: [0.7, base_y + frac * fh, corr_len + 0.6 + frac * 1.4],
                        half_extents: [0.65, 0.15, 0.22],
                        color: [0.24, 0.22, 0.20],
                        blocks_sightline: false,
                        blocks_nav: false,
                    });
                }
            }

            // Corridor eerie dim warm/sickly lights.
            light_positions.push((
                [0.0, base_y + fh - 0.45, 2.5],
                [0.95, 0.72, 0.42],
                if rng.chance(0.35) { 4.5 } else { 7.5 },
            ));
            light_positions.push((
                [0.0, base_y + fh - 0.45, corr_len - 2.5],
                [0.85, 0.66, 0.38],
                6.0,
            ));

            // Generate 1-2 procedural suites on left (-X) and/or right (+X) sides of the corridor.
            let sides: &[f32] = if rooms_per_floor == 1 {
                if rng.chance(0.5) { &[-1.0] } else { &[1.0] }
            } else {
                &[-1.0, 1.0]
            };

            for (slot, &side_sign) in sides.iter().enumerate() {
                let room_id = next_room_id;
                next_room_id += 1;
                let archetype = *rng.choose(&archetypes).unwrap_or(&RoomArchetype::RottingSuite);

                let room_w = 5.4f32;
                let room_d = 6.2f32;
                let room_z_center = if rooms_per_floor == 1 {
                    corr_len * 0.5
                } else if slot == 0 {
                    corr_len * 0.34
                } else {
                    corr_len * 0.66
                };

                let inner_x = side_sign * half_corr_w;
                let outer_x = side_sign * (half_corr_w + room_w);
                let min_x = inner_x.min(outer_x);
                let max_x = inner_x.max(outer_x);
                let min_z = room_z_center - room_d * 0.5;
                let max_z = room_z_center + room_d * 0.5;
                let room_center_x = (min_x + max_x) * 0.5;

                // Outer wall, north/south partition walls, and corridor wall with doorway gap.
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_OuterWall"),
                    center: [outer_x, wall_mid_y, room_z_center],
                    half_extents: [wall_t * 0.5, fh * 0.5, room_d * 0.5],
                    color: [0.21, 0.19, 0.17],
                    blocks_sightline: true,
                    blocks_nav: true,
                });
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_NorthWall"),
                    center: [room_center_x, wall_mid_y, min_z],
                    half_extents: [room_w * 0.5, fh * 0.5, wall_t * 0.5],
                    color: [0.22, 0.20, 0.18],
                    blocks_sightline: true,
                    blocks_nav: true,
                });
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_SouthWall"),
                    center: [room_center_x, wall_mid_y, max_z],
                    half_extents: [room_w * 0.5, fh * 0.5, wall_t * 0.5],
                    color: [0.22, 0.20, 0.18],
                    blocks_sightline: true,
                    blocks_nav: true,
                });

                // Split corridor wall leaving a 1.2m doorway centered at room_z_center.
                let seg_len = (room_d - 1.2) * 0.5;
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_DoorWallA"),
                    center: [inner_x, wall_mid_y, min_z + seg_len * 0.5],
                    half_extents: [wall_t * 0.5, fh * 0.5, seg_len * 0.5],
                    color: [0.25, 0.21, 0.18],
                    blocks_sightline: true,
                    blocks_nav: true,
                });
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_DoorWallB"),
                    center: [inner_x, wall_mid_y, max_z - seg_len * 0.5],
                    half_extents: [wall_t * 0.5, fh * 0.5, seg_len * 0.5],
                    color: [0.25, 0.21, 0.18],
                    blocks_sightline: true,
                    blocks_nav: true,
                });

                // Bathroom overhead storage loft at the back corner of the suite.
                let loft_id = next_loft_id;
                next_loft_id += 1;
                let loft_y = base_y + 2.15;
                let loft_center_x = outer_x - side_sign * 1.1;
                let loft_center_z = max_z - 1.1;
                let loft_half = [0.95, 0.08, 0.95];
                geometry.push(BoxGeometry {
                    name: format!("F{floor_idx}_R{room_id}_BathroomLoftDeck"),
                    center: [loft_center_x, loft_y, loft_center_z],
                    half_extents: loft_half,
                    color: [0.28, 0.23, 0.19],
                    blocks_sightline: false,
                    blocks_nav: false,
                });

                let loft = LoftHidingSpot {
                    loft_id,
                    floor_index: floor_idx,
                    room_id,
                    climb_entry_pos: [loft_center_x - side_sign * 1.15, base_y, loft_center_z],
                    hide_interior_pos: [loft_center_x, loft_y + 0.55, loft_center_z],
                    peek_aperture_pos: [
                        loft_center_x - side_sign * 0.85,
                        loft_y + 0.55,
                        loft_center_z,
                    ],
                    floor_y: loft_y,
                    ledge_bounds_min: [
                        loft_center_x - loft_half[0],
                        loft_y,
                        loft_center_z - loft_half[2],
                    ],
                    ledge_bounds_max: [
                        loft_center_x + loft_half[0],
                        base_y + fh - 0.15,
                        loft_center_z + loft_half[2],
                    ],
                };

                // Peeking entity anchor just inside the suite doorway looking toward the bathroom loft.
                let anchor_id = next_anchor_id;
                next_anchor_id += 1;
                peek_anchors.push(EntityPeekAnchor {
                    anchor_id,
                    floor_index: floor_idx,
                    room_id,
                    eye_pos: [inner_x + side_sign * 0.45, base_y + 1.85, room_z_center],
                    target_loft_id: loft_id,
                });

                // Spawn stackable dynamic props in the suite (players can carry & stack to block peek LOS).
                let prop_count = (2.0 + config.prop_density.clamp(0.0, 1.0) * 3.0).round() as usize;
                for p in 0..prop_count {
                    let kind = *rng.choose(&prop_kinds).unwrap_or(&PropKind::CardboardBox);
                    let he = kind.half_extents();
                    let px = rng.range_f32(min_x + 0.8, max_x - 0.8);
                    let pz = rng.range_f32(min_z + 0.8, max_z - 0.8);
                    let prop_id = next_prop_id;
                    next_prop_id += 1;
                    props.push(StackablePropSpawn {
                        prop_id,
                        floor_index: floor_idx,
                        kind,
                        position: [px, base_y + he[1] + 0.02, pz],
                        half_extents: he,
                        mass_kg: kind.mass_kg(),
                        blocks_sightline: true,
                        climbable: !matches!(kind, PropKind::HotelChair) || p == 0,
                    });
                }

                // Spawn 1 camera-verifiable paranormal evidence point per suite.
                let ev_kind = *rng
                    .choose(&evidence_kinds)
                    .unwrap_or(&EvidenceKind::ScratchedWall);
                let evidence_id = next_evidence_id;
                next_evidence_id += 1;
                evidence.push(EvidenceSpawn {
                    evidence_id,
                    floor_index: floor_idx,
                    kind: ev_kind,
                    position: [
                        rng.range_f32(min_x + 0.9, max_x - 0.9),
                        base_y + 1.15,
                        rng.range_f32(min_z + 0.9, max_z - 0.9),
                    ],
                    verify_radius: 7.5,
                    verified: false,
                });

                // Dim flickering bathroom/suite point light.
                light_positions.push((
                    [room_center_x, base_y + fh - 0.5, room_z_center],
                    [0.72, 0.82, 0.68],
                    5.0,
                ));

                rooms.push(HotelRoom {
                    room_id,
                    floor_index: floor_idx,
                    archetype,
                    side_sign,
                    bounds_min: [min_x, base_y, min_z],
                    bounds_max: [max_x, base_y + fh, max_z],
                    doorway_pos: [inner_x, base_y, room_z_center],
                    loft,
                });
            }

            // Spawn floor loot items distributed across the suites.
            for l in 0..config.loot_per_floor.max(1) {
                let target_room = &rooms[(l as usize) % rooms.len()];
                let label = (*rng.choose(&loot_names).unwrap_or(&"Brass Key")).to_string();
                let loot_id = next_loot_id;
                next_loot_id += 1;
                loot.push(LootSpawn {
                    loot_id,
                    floor_index: floor_idx,
                    label,
                    position: [
                        rng.range_f32(
                            target_room.bounds_min[0] + 0.8,
                            target_room.bounds_max[0] - 0.8,
                        ),
                        base_y + 0.45,
                        rng.range_f32(
                            target_room.bounds_min[2] + 0.8,
                            target_room.bounds_max[2] - 0.8,
                        ),
                    ],
                    value: (rng.range_i32(3, 12) as u32) * 25,
                });
            }

            floors.push(HotelFloor {
                floor_index: floor_idx,
                base_y,
                elevator_pos,
                stairwell_pos,
                stairwell_locked,
                rooms,
                light_positions,
                geometry,
                props,
                loot,
                evidence,
                peek_anchors,
            });
        }

        Self { config, floors }
    }

    /// Collects all sightline-blocking wall AABBs on a given floor.
    pub fn floor_wall_occluders(&self, floor_index: u32) -> Vec<Aabb> {
        let Some(floor) = self.floors.get(floor_index as usize) else {
            return Vec::new();
        };
        floor
            .geometry
            .iter()
            .filter(|g| g.blocks_sightline && g.blocks_nav)
            .map(BoxGeometry::aabb)
            .collect()
    }

    /// Exports the entire multi-floor hotel into a `SceneTree` ready for the renderer or editor.
    pub fn to_scene_tree(&self) -> SceneTree {
        let mut tree = SceneTree { nodes: Vec::new() };
        tree.add_node(
            "HotelEnvironment",
            NodeKind::Environment(EnvironmentNode {
                sky_mode: SkyMode::Procedural,
                time_of_day_hours: 1.5,
                sun_azimuth_deg: 20.0,
                turbidity: 4.5,
                zenith_color: Vec3::new(0.01, 0.015, 0.03),
                horizon_color: Vec3::new(0.04, 0.045, 0.06),
                ground_color: Vec3::new(0.02, 0.02, 0.02),
                custom_skybox_asset: None,
                exposure: 0.72,
            }),
        );
        tree.add_node(
            "MoonLight",
            NodeKind::SunLight(SunLightNode {
                enabled: true,
                follow_environment_time: true,
                intensity_scale: 0.25,
                color_override: Some(Vec3::new(0.45, 0.55, 0.8)),
                cast_shadows: false,
                shadow_distance: 40.0,
                shadow_bias: 0.0005,
            }),
        );

        for floor in &self.floors {
            for g in &floor.geometry {
                tree.add_node(
                    g.name.clone(),
                    NodeKind::Mesh(MeshNode {
                        primitive: "Cube".to_string(),
                        position: Vec3::from_array(g.center),
                        scale: Vec3::from_array([
                            g.half_extents[0] * 2.0,
                            g.half_extents[1] * 2.0,
                            g.half_extents[2] * 2.0,
                        ]),
                        base_color: Vec3::from_array(g.color),
                        metallic: 0.05,
                        roughness: 0.85,
                    }),
                );
            }
            for prop in &floor.props {
                tree.add_node(
                    format!("F{}_Prop_{}", floor.floor_index, prop.prop_id),
                    NodeKind::Mesh(MeshNode {
                        primitive: "Cube".to_string(),
                        position: Vec3::from_array(prop.position),
                        scale: Vec3::from_array([
                            prop.half_extents[0] * 2.0,
                            prop.half_extents[1] * 2.0,
                            prop.half_extents[2] * 2.0,
                        ]),
                        base_color: Vec3::from_array(prop.kind.base_color()),
                        metallic: 0.05,
                        roughness: 0.78,
                    }),
                );
            }
            for (idx, &(pos, color, intensity)) in floor.light_positions.iter().enumerate() {
                tree.add_node(
                    format!("F{}_Light_{idx}", floor.floor_index),
                    NodeKind::PointLight(PointLightNode {
                        position: Vec3::from_array(pos),
                        color: Vec3::from_array(color),
                        intensity,
                        range: 9.0,
                        cast_shadows: false,
                    }),
                );
            }
        }
        tree
    }

    /// Extracts static wall obstacles on a floor for `NavMesh` baking.
    pub fn to_nav_obstacles(&self, floor_index: u32) -> Vec<NavObstacleBox> {
        let Some(floor) = self.floors.get(floor_index as usize) else {
            return Vec::new();
        };
        floor
            .geometry
            .iter()
            .filter(|g| g.blocks_nav)
            .map(|g| NavObstacleBox {
                center: g.center,
                half_extents: g.half_extents,
                is_water: false,
            })
            .collect()
    }

    /// Bakes a walkable `NavMesh` for stalker AI navigation on the requested floor.
    pub fn bake_floor_navmesh(&self, floor_index: u32) -> Option<NavMesh> {
        let floor = self.floors.get(floor_index as usize)?;
        let obstacles = self.to_nav_obstacles(floor_index);
        let corr_len = self.config.corridor_length.clamp(10.0, 32.0);
        let base_y = floor.base_y;
        let bake_cfg = NavBakeConfig {
            origin: [0.0, base_y, corr_len * 0.5],
            bounds_size: [18.0, self.config.floor_height, corr_len + 6.0],
            cell_size: 0.5,
            agent_radius: 0.35,
            agent_height: 1.8,
            max_slope_deg: 45.0,
            max_climb: 0.4,
        };
        Some(NavMesh::bake(bake_cfg, &obstacles, |_x, _z| {
            (base_y, [0.0, 1.0, 0.0])
        }))
    }

    /// Populates a `PhysicsWorld` with static hotel geometry and dynamic stackable prop bodies.
    pub fn populate_physics_world(&self, world: &mut PhysicsWorld) -> HotelPhysicsHandles {
        let mut static_bodies = Vec::new();
        let mut prop_bodies = Vec::new();

        for floor in &self.floors {
            for g in &floor.geometry {
                let mut body_desc = RigidBodyDesc::fixed(Vec3::from_array(g.center));
                body_desc.can_sleep = true;
                let mut col_desc = ColliderDesc::cuboid(Vec3::from_array(g.half_extents));
                col_desc.friction = 0.7;
                let (body, _) = world.add_body_with_collider(body_desc, col_desc);
                static_bodies.push(body);
            }

            for prop in &floor.props {
                let mut body_desc = RigidBodyDesc::dynamic(Vec3::from_array(prop.position));
                body_desc.linear_damping = 0.35;
                body_desc.angular_damping = 0.5;
                let mut col_desc = ColliderDesc::cuboid(Vec3::from_array(prop.half_extents));
                col_desc.mass_override = Some(prop.mass_kg);
                col_desc.friction = 0.85;
                col_desc.restitution = 0.05;
                let (body, _) = world.add_body_with_collider(body_desc, col_desc);
                prop_bodies.push((prop.prop_id, body));
            }
        }

        HotelPhysicsHandles {
            static_bodies,
            prop_bodies,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotel_generation_is_deterministic_across_peers() {
        let cfg = HotelGenConfig {
            seed: 424_242,
            floor_count: 3,
            rooms_per_floor: 2,
            ..Default::default()
        };
        let a = GeneratedHotel::generate(cfg.clone());
        let b = GeneratedHotel::generate(cfg);
        assert_eq!(a, b);
        assert_eq!(a.floors.len(), 3);
        for floor in &a.floors {
            assert_eq!(floor.rooms.len(), 2);
            assert!(!floor.props.is_empty());
            assert!(!floor.loot.is_empty());
            assert_eq!(floor.evidence.len(), 2);
            assert_eq!(floor.peek_anchors.len(), 2);
        }
    }

    #[test]
    fn stacking_prop_in_front_of_bathroom_loft_blocks_peeking_entity_sightline() {
        let hotel = GeneratedHotel::generate(HotelGenConfig {
            seed: 777,
            floor_count: 1,
            rooms_per_floor: 2,
            ..Default::default()
        });
        let floor = &hotel.floors[0];
        let anchor = &floor.peek_anchors[0];
        let room = floor
            .rooms
            .iter()
            .find(|r| r.loft.loft_id == anchor.target_loft_id)
            .expect("target loft exists");
        let walls = hotel.floor_wall_occluders(0);

        // Without props stacked, the peeking entity has clear LOS from doorway to loft aperture.
        assert!(check_peek_line_of_sight(
            anchor.eye_pos,
            room.loft.peek_aperture_pos,
            &walls,
            &[]
        ));

        // Stack a wooden crate directly along the sightline midpoint in front of the loft aperture.
        let mid = (Vec3::from_array(anchor.eye_pos) + Vec3::from_array(room.loft.peek_aperture_pos))
            * 0.5;
        let stacked_prop =
            Aabb::from_center_half_extents(mid, Vec3::from_array(PropKind::WoodenCrate.half_extents()));
        assert!(!check_peek_line_of_sight(
            anchor.eye_pos,
            room.loft.peek_aperture_pos,
            &walls,
            &[stacked_prop]
        ));
    }

    #[test]
    fn hotel_exports_to_scene_tree_navmesh_and_physics_world() {
        let hotel = GeneratedHotel::generate(HotelGenConfig {
            seed: 1337,
            floor_count: 2,
            rooms_per_floor: 2,
            ..Default::default()
        });
        let tree = hotel.to_scene_tree();
        assert!(tree.nodes.len() > 30);
        assert!(tree.point_lights().count() >= 4);

        let nav = hotel.bake_floor_navmesh(0).expect("floor 0 navmesh");
        assert!(nav.walkable_count > 40, "corridor and rooms must be walkable");

        let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let handles = hotel.populate_physics_world(&mut physics);
        assert!(!handles.static_bodies.is_empty());
        assert!(!handles.prop_bodies.is_empty());
        physics.step(1.0 / 60.0);
    }

    #[test]
    fn camera_evidence_verification_checks_fov_and_los() {
        let ev = EvidenceSpawn {
            evidence_id: 1,
            floor_index: 0,
            kind: EvidenceKind::CursedDoll,
            position: [0.0, 1.2, -4.0],
            verify_radius: 8.0,
            verified: false,
        };
        assert!(verify_camera_evidence(
            [0.0, 1.4, 0.0],
            [0.0, 0.0, -1.0],
            60.0,
            8.0,
            &ev,
            &[]
        ));
        // Looking away fails verification.
        assert!(!verify_camera_evidence(
            [0.0, 1.4, 0.0],
            [0.0, 0.0, 1.0],
            60.0,
            8.0,
            &ev,
            &[]
        ));
    }
}
