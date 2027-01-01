#![recursion_limit = "512"]
#![deny(warnings)]

pub mod ai_fsm;
pub mod coop_bridge;
pub mod csg;
pub mod desktop;
pub mod export;
pub mod game_export;
pub mod mcp;
pub mod mcp_docs;
pub mod signing;
pub mod gizmo;
pub mod hotel_gen;
pub mod interaction;
pub mod mobile_hud;
pub mod navmesh;
pub mod player;
pub mod playtest;
pub mod rig_cache;
pub mod save_system;
pub mod scene;

pub use ai_fsm::{AiAgent, AiState, AiStepOutput, PerceptionConfig, TargetCandidate};
pub use bbe_anim::solve_two_bone_ik_world_chain;
pub use bbe_audio::{
    AudioBus, AudioListener, ReverbParams, ReverbPreset, RolloffMode, SpatialParams,
    compute_doppler_pitch, compute_spatial_gains,
};
pub use bbe_core::write_atomic_bytes;
pub use coop_bridge::{CoopHotelClient, CoopHotelHost};
pub use csg::{CsgMesh, CsgOperation, CsgPlane, CsgPolygon, CsgVertex};
pub use desktop::{DesktopEvent, DesktopRunSummary, DesktopRunner, DesktopRunnerConfig, PlatformHost};
pub use export::{ExportConfig, ExportError, ExportReport, export_project_bbpak};
pub use game_export::{
    GameExportPlatform, GameExportRequest, GameExportResult, export_game, run_cli_export,
};
pub use gizmo::{
    CameraRay, GizmoAxis, GizmoMode, PickableNode, camera_ray_from_norm, drag_gizmo,
    pick_gizmo_axis, pick_scene_node,
};
pub use hotel_gen::{
    BoxGeometry, EntityPeekAnchor, EvidenceKind, EvidenceSpawn, GeneratedHotel, HotelFloor,
    HotelGenConfig, HotelPhysicsHandles, HotelRoom, LoftHidingSpot, LootSpawn, PropKind,
    RoomArchetype, StackablePropSpawn, check_peek_line_of_sight, ray_aabb_distance,
    verify_camera_evidence,
};
pub use interaction::{
    ClimbState, ClimbableZone, GrabConfig, HeldPropState, InteractionController,
};
pub use mobile_hud::{
    CrosshairMode, MobileHudState, SafeAreaInsets, TouchActionId, TouchButtonSlot,
};
pub use navmesh::{OffMeshLink, NavAgent, NavBakeConfig, NavCrowd, NavMesh, NavMeshStats, NavObstacleBox};
pub use player::{PlayerError, PlayerManifest, StandalonePlayer};
pub use playtest::{
    NodeScriptAttachment, PlaytestAnimRequest, PlaytestSession, PlaytestState, PlaytestTickOutput,
    TransformSnapshot, TriggerEvent, TriggerZoneConfig,
};
pub use rig_cache::{RigBoneInput, RigRuntimeCache};
pub use save_system::{
    MobileQualityPreset, QualitySettings, SAVE_SCHEMA_VERSION, SaveEnvelope, SaveError, fnv1a_64,
    load_atomic_json, save_atomic_json,
};
pub use scene::{
    CelestialState, EnvironmentNode, MeshNode, NodeKind, PointLightNode, ResolvedDirectionalLight,
    SceneNode, SceneTree, SkyMode, SpotLightNode, SunLightNode,
};

pub fn compute_spatial_volume(
    listener_pos: [f32; 3],
    listener_forward: [f32; 3],
    source_pos: [f32; 3],
    min_distance: f32,
    max_distance: f32,
    rolloff_mode: u8,
    spatial_blend: f32,
) -> f32 {
    let listener = AudioListener {
        position: bbe_core::Vec3::from_array(listener_pos),
        forward: bbe_core::Vec3::from_array(listener_forward)
            .try_normalize()
            .unwrap_or(bbe_core::Vec3::NEG_Z),
        up: bbe_core::Vec3::Y,
        velocity: bbe_core::Vec3::ZERO,
    };
    let mut sp = SpatialParams::new(bbe_core::Vec3::from_array(source_pos))
        .with_rolloff_mode(RolloffMode::from_u8(rolloff_mode))
        .with_spatial_blend(spatial_blend);
    sp.ref_distance = min_distance.max(0.1);
    sp.max_distance = max_distance.max(sp.ref_distance + 0.1);
    let (l, r) = compute_spatial_gains(&listener, &sp);
    ((l * l + r * r) * 0.5).sqrt().clamp(0.0, 1.0)
}
