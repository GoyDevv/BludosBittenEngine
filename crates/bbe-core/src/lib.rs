#![deny(warnings)]

pub mod arena;
pub mod handle;
pub mod jobs;
pub mod math;

pub use arena::FrameArena;
pub use handle::{Handle, RawHandle};
pub use jobs::{JobPoolConfig, JobSystem, TaskPriority};
pub use math::{Affine3A, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
