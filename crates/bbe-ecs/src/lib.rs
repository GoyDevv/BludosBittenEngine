#![deny(warnings)]

pub mod bitset;
pub mod column;
pub mod events;
pub mod hierarchy;
pub mod sparse;
pub mod world;

pub use bitset::ComponentBitset;
pub use events::EventQueue;
pub use hierarchy::{
    Children, GlobalTransform, LocalTransform, Parent, clear_parent, propagate_transforms,
    set_parent,
};
pub use sparse::SparseSet;
pub use world::{CommandBuffer, Component, ComponentId, Entity, Stage, World};
