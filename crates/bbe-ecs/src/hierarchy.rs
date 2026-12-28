use crate::world::{Entity, World};
use bbe_core::Transform;
use std::collections::HashSet;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Parent(pub Entity);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Children(pub Vec<Entity>);

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct LocalTransform(pub Transform);

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct GlobalTransform(pub Transform);

pub fn set_parent(world: &mut World, child: Entity, parent: Entity) -> bool {
    if !world.is_alive(child) || !world.is_alive(parent) || child == parent {
        return false;
    }
    clear_parent(world, child);
    world.insert(child, Parent(parent));
    if let Some(children) = world.get_mut::<Children>(parent) {
        if !children.0.contains(&child) {
            children.0.push(child);
        }
    } else {
        world.insert(parent, Children(vec![child]));
    }
    true
}

pub fn clear_parent(world: &mut World, child: Entity) {
    if let Some(prev) = world.remove::<Parent>(child) {
        if let Some(children) = world.get_mut::<Children>(prev.0) {
            children.0.retain(|&c| c != child);
        }
    }
}

pub fn propagate_transforms(world: &mut World) {
    let mut roots = Vec::new();
    world.query_slices::<LocalTransform, _>(|ents, _| {
        for &e in ents {
            let has_alive_parent = world
                .get::<Parent>(e)
                .is_some_and(|p| world.is_alive(p.0) && world.get::<LocalTransform>(p.0).is_some());
            if !has_alive_parent {
                roots.push(e);
            }
        }
    });

    let mut visited = HashSet::new();
    let mut stack: Vec<(Entity, Transform)> = Vec::new();
    for root in roots {
        if let Some(local) = world.get::<LocalTransform>(root).copied() {
            stack.push((root, local.0));
        }
    }

    while let Some((entity, global)) = stack.pop() {
        if !visited.insert(entity) {
            continue;
        }
        world.insert(entity, GlobalTransform(global));
        let children_list = world
            .get::<Children>(entity)
            .map(|c| c.0.clone())
            .unwrap_or_default();
        for child in children_list {
            if !world.is_alive(child) {
                continue;
            }
            if let Some(child_local) = world.get::<LocalTransform>(child).copied() {
                stack.push((child, global.mul_transform(child_local.0)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_core::{Quat, Vec3};

    #[test]
    fn hierarchy_propagates_parent_to_child_transforms() {
        let mut world = World::new();
        let player = world.spawn();
        let flashlight = world.spawn();
        world.insert(
            player,
            LocalTransform(Transform {
                position: Vec3::new(5.0, 1.7, 0.0),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            }),
        );
        world.insert(
            flashlight,
            LocalTransform(Transform::from_position(Vec3::new(0.0, 0.0, -1.0))),
        );
        assert!(set_parent(&mut world, flashlight, player));
        propagate_transforms(&mut world);

        let g = world.get::<GlobalTransform>(flashlight).unwrap().0;
        assert!((g.position - Vec3::new(4.0, 1.7, 0.0)).length() < 1e-4);

        clear_parent(&mut world, flashlight);
        propagate_transforms(&mut world);
        let g2 = world.get::<GlobalTransform>(flashlight).unwrap().0;
        assert!((g2.position - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4);
    }
}
