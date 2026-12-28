#![deny(warnings)]

pub mod arena;
pub mod fs_util;
pub mod handle;
pub mod jobs;
pub mod logging;
pub mod math;
pub mod rng;
pub mod spatial;
pub mod time;

pub use arena::FrameArena;
pub use fs_util::write_atomic_bytes;
pub use handle::{Handle, RawHandle};
pub use jobs::{JobPoolConfig, JobSystem, TaskPriority};
pub use logging::{LogLevel, LogRecord, drain_log_events, log_event, recent_log_events};
pub use math::{
    Affine3A, Mat3, Mat4, Quat, Vec2, Vec3, Vec4, decompose_mat4_trs_yxz_deg,
    euler_yxz_deg_to_quat, quat_to_euler_yxz_deg,
};
pub use rng::SeededRng;
pub use spatial::{Aabb, Frustum, Plane, Ray, Sphere, Transform};
pub use time::{EngineClock, FixedTimestep};
