#![deny(warnings)]

pub mod export;
pub mod gizmo;
pub mod navmesh;
pub mod playtest;
pub mod rig_cache;
pub mod scene;

pub use bbe_anim::solve_two_bone_ik_world_chain;
pub use bbe_core::write_atomic_bytes;
pub use export::{ExportConfig, ExportError, ExportReport, export_project_bbpak};
pub use gizmo::{
    CameraRay, GizmoAxis, GizmoMode, PickableNode, camera_ray_from_norm, drag_gizmo,
    pick_gizmo_axis, pick_scene_node,
};
pub use playtest::{
    NodeScriptAttachment, PlaytestAnimRequest, PlaytestSession, PlaytestState, PlaytestTickOutput,
    TransformSnapshot, TriggerEvent, TriggerZoneConfig,
};
pub use navmesh::{NavAgent, NavBakeConfig, NavCrowd, NavMesh, NavMeshStats, NavObstacleBox};
pub use rig_cache::{RigBoneInput, RigRuntimeCache};
pub use scene::{
    CelestialState, EnvironmentNode, MeshNode, NodeKind, PointLightNode, ResolvedDirectionalLight,
    SceneNode, SceneTree, SkyMode, SpotLightNode, SunLightNode,
};
