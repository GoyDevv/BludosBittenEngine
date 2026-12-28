use crate::bitset::ComponentBitset;
use crate::column::Column;
use bbe_core::RawHandle;
use std::any::TypeId;
use std::collections::HashMap;

pub type Entity = RawHandle;

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct ComponentId(pub u16);

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub enum Stage {
    Input,
    ScriptFixedUpdate,
    PhysicsStep,
    TransformPropagate,
    AudioSync,
    RenderExtract,
}

pub trait Component: 'static + Send + Sync {}
impl<T: 'static + Send + Sync> Component for T {}

#[derive(Copy, Clone, Debug)]
struct EntityMeta {
    generation: u32,
    archetype_id: u32,
    row: u32,
    alive: bool,
}

struct Archetype {
    bitset: ComponentBitset,
    component_ids: Vec<ComponentId>,
    columns: Vec<Column>,
    entities: Vec<Entity>,
}

impl Archetype {
    fn column_index(&self, id: ComponentId) -> Option<usize> {
        self.component_ids.binary_search(&id).ok()
    }
}

struct ComponentMeta {
    id: ComponentId,
    template_factory: fn() -> Column,
}

pub struct World {
    entities: Vec<EntityMeta>,
    free_indices: Vec<u32>,
    archetypes: Vec<Archetype>,
    archetype_lookup: HashMap<ComponentBitset, u32>,
    component_registry: HashMap<TypeId, ComponentMeta>,
    next_component_id: u16,
    world_tick: u32,
    alive_count: usize,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let mut archetypes = Vec::new();
        archetypes.push(Archetype {
            bitset: ComponentBitset::empty(),
            component_ids: Vec::new(),
            columns: Vec::new(),
            entities: Vec::new(),
        });
        let mut archetype_lookup = HashMap::new();
        archetype_lookup.insert(ComponentBitset::empty(), 0);
        Self {
            entities: Vec::new(),
            free_indices: Vec::new(),
            archetypes,
            archetype_lookup,
            component_registry: HashMap::new(),
            next_component_id: 0,
            world_tick: 1,
            alive_count: 0,
        }
    }

    #[inline]
    pub fn tick(&self) -> u32 {
        self.world_tick
    }

    #[inline]
    pub fn advance_tick(&mut self) -> u32 {
        self.world_tick = self.world_tick.wrapping_add(1).max(1);
        self.world_tick
    }

    pub fn register_component<T: Component>(&mut self) -> ComponentId {
        let tid = TypeId::of::<T>();
        if let Some(meta) = self.component_registry.get(&tid) {
            return meta.id;
        }
        assert!(
            (self.next_component_id as usize) < ComponentBitset::MAX_COMPONENTS,
            "exceeded 256 registered ECS components"
        );
        let id = ComponentId(self.next_component_id);
        self.next_component_id += 1;
        fn make_col<T: Component>() -> Column {
            Column::new::<T>()
        }
        self.component_registry.insert(
            tid,
            ComponentMeta {
                id,
                template_factory: make_col::<T>,
            },
        );
        id
    }

    pub fn spawn(&mut self) -> Entity {
        let index = if let Some(idx) = self.free_indices.pop() {
            idx
        } else {
            let idx = self.entities.len() as u32;
            self.entities.push(EntityMeta {
                generation: 1,
                archetype_id: 0,
                row: 0,
                alive: false,
            });
            idx
        };
        let meta = &mut self.entities[index as usize];
        meta.alive = true;
        meta.archetype_id = 0;
        let row = self.archetypes[0].entities.len() as u32;
        meta.row = row;
        let entity = Entity::new(index, meta.generation);
        self.archetypes[0].entities.push(entity);
        self.alive_count += 1;
        entity
    }

    #[inline]
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.entities
            .get(entity.index as usize)
            .is_some_and(|m| m.alive && m.generation == entity.generation)
    }

    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.is_alive(entity) {
            return false;
        }
        let meta = self.entities[entity.index as usize];
        let arch = &mut self.archetypes[meta.archetype_id as usize];
        let row = meta.row as usize;
        arch.entities.swap_remove(row);
        for col in &mut arch.columns {
            col.swap_remove_drop(row);
        }
        if row < arch.entities.len() {
            let moved = arch.entities[row];
            self.entities[moved.index as usize].row = row as u32;
        }
        let slot = &mut self.entities[entity.index as usize];
        slot.alive = false;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        self.free_indices.push(entity.index);
        self.alive_count = self.alive_count.saturating_sub(1);
        true
    }

    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> bool {
        if !self.is_alive(entity) {
            return false;
        }
        let comp_id = self.register_component::<T>();
        let meta = self.entities[entity.index as usize];
        let src_arch_id = meta.archetype_id as usize;
        let src_row = meta.row as usize;

        if self.archetypes[src_arch_id].bitset.contains(comp_id.0) {
            let col_idx = self.archetypes[src_arch_id].column_index(comp_id).unwrap();
            let tick = self.world_tick;
            unsafe {
                let dst_ptr = self.archetypes[src_arch_id].columns[col_idx]
                    .get_ptr_mut(src_row, tick) as *mut T;
                *dst_ptr = component;
            }
            return true;
        }

        let mut new_bitset = self.archetypes[src_arch_id].bitset;
        new_bitset.set(comp_id.0);
        let dst_arch_id = self.get_or_create_archetype::<T>(new_bitset, src_arch_id, comp_id);
        let tick = self.world_tick;

        let (src_arch, dst_arch) = if src_arch_id < dst_arch_id {
            let (left, right) = self.archetypes.split_at_mut(dst_arch_id);
            (&mut left[src_arch_id], &mut right[0])
        } else {
            let (left, right) = self.archetypes.split_at_mut(src_arch_id);
            (&mut right[0], &mut left[dst_arch_id])
        };

        src_arch.entities.swap_remove(src_row);
        if src_row < src_arch.entities.len() {
            let moved = src_arch.entities[src_row];
            self.entities[moved.index as usize].row = src_row as u32;
        }

        let new_row = dst_arch.entities.len() as u32;
        dst_arch.entities.push(entity);

        for (dst_col_idx, &cid) in dst_arch.component_ids.iter().enumerate() {
            if cid == comp_id {
                let mut val = std::mem::ManuallyDrop::new(component);
                unsafe {
                    dst_arch.columns[dst_col_idx]
                        .push_raw(&mut *val as *mut T as *const u8, tick);
                }
                break;
            }
        }

        for (src_col_idx, &cid) in src_arch.component_ids.iter().enumerate() {
            let dst_col_idx = dst_arch.column_index(cid).unwrap();
            unsafe {
                src_arch.columns[src_col_idx].swap_remove_move_to(
                    src_row,
                    &mut dst_arch.columns[dst_col_idx],
                    tick,
                );
            }
        }

        let ent_meta = &mut self.entities[entity.index as usize];
        ent_meta.archetype_id = dst_arch_id as u32;
        ent_meta.row = new_row;
        true
    }


    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        if !self.is_alive(entity) {
            return None;
        }
        let comp_id = self.component_registry.get(&TypeId::of::<T>())?.id;
        let meta = self.entities[entity.index as usize];
        let src_arch_id = meta.archetype_id as usize;
        let src_row = meta.row as usize;
        if !self.archetypes[src_arch_id].bitset.contains(comp_id.0) {
            return None;
        }

        let mut new_bitset = self.archetypes[src_arch_id].bitset;
        new_bitset.clear(comp_id.0);
        let dst_arch_id = self.get_or_create_archetype_without(new_bitset, src_arch_id, comp_id);
        let tick = self.world_tick;

        let (src_arch, dst_arch) = if src_arch_id < dst_arch_id {
            let (left, right) = self.archetypes.split_at_mut(dst_arch_id);
            (&mut left[src_arch_id], &mut right[0])
        } else {
            let (left, right) = self.archetypes.split_at_mut(src_arch_id);
            (&mut right[0], &mut left[dst_arch_id])
        };

        src_arch.entities.swap_remove(src_row);
        if src_row < src_arch.entities.len() {
            let moved = src_arch.entities[src_row];
            self.entities[moved.index as usize].row = src_row as u32;
        }

        let new_row = dst_arch.entities.len() as u32;
        dst_arch.entities.push(entity);

        let mut removed: Option<T> = None;
        for (src_col_idx, &cid) in src_arch.component_ids.iter().enumerate() {
            if cid == comp_id {
                unsafe {
                    let ptr = src_arch.columns[src_col_idx].get_ptr(src_row) as *const T;
                    let val = std::ptr::read(ptr);
                    // Move tail into src_row without dropping the value we just read out.
                    let mut sink = src_arch.columns[src_col_idx].clone_empty();
                    src_arch.columns[src_col_idx].swap_remove_move_to(src_row, &mut sink, tick);
                    // Prevent double-drop of the moved-out element in sink.
                    std::mem::forget(sink);
                    removed = Some(val);
                }
            } else {
                let dst_col_idx = dst_arch.column_index(cid).unwrap();
                unsafe {
                    src_arch.columns[src_col_idx].swap_remove_move_to(
                        src_row,
                        &mut dst_arch.columns[dst_col_idx],
                        tick,
                    );
                }
            }
        }

        let ent_meta = &mut self.entities[entity.index as usize];
        ent_meta.archetype_id = dst_arch_id as u32;
        ent_meta.row = new_row;
        removed
    }

    fn get_or_create_archetype_without(
        &mut self,
        bitset: ComponentBitset,
        src_arch_id: usize,
        removed_id: ComponentId,
    ) -> usize {
        if let Some(&id) = self.archetype_lookup.get(&bitset) {
            return id as usize;
        }
        let ids: Vec<ComponentId> = self.archetypes[src_arch_id]
            .component_ids
            .iter()
            .copied()
            .filter(|&cid| cid != removed_id)
            .collect();
        let mut columns = Vec::with_capacity(ids.len());
        for &cid in &ids {
            let src_idx = self.archetypes[src_arch_id].column_index(cid).unwrap();
            columns.push(self.archetypes[src_arch_id].columns[src_idx].clone_empty());
        }
        let new_id = self.archetypes.len() as u32;
        self.archetypes.push(Archetype {
            bitset,
            component_ids: ids,
            columns,
            entities: Vec::new(),
        });
        self.archetype_lookup.insert(bitset, new_id);
        new_id as usize
    }

    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        if !self.is_alive(entity) {
            return None;
        }
        let cid = self.component_registry.get(&TypeId::of::<T>())?.id;
        let meta = self.entities[entity.index as usize];
        let arch = &self.archetypes[meta.archetype_id as usize];
        let col_idx = arch.column_index(cid)?;
        unsafe { Some(&*(arch.columns[col_idx].get_ptr(meta.row as usize) as *const T)) }
    }

    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        if !self.is_alive(entity) {
            return None;
        }
        let cid = self.component_registry.get(&TypeId::of::<T>())?.id;
        let meta = self.entities[entity.index as usize];
        let tick = self.world_tick;
        let arch = &mut self.archetypes[meta.archetype_id as usize];
        let col_idx = arch.column_index(cid)?;
        unsafe {
            Some(&mut *(arch.columns[col_idx].get_ptr_mut(meta.row as usize, tick) as *mut T))
        }
    }

    pub fn changed_since<T: Component>(&self, entity: Entity, since_tick: u32) -> bool {
        if !self.is_alive(entity) {
            return false;
        }
        let Some(meta_reg) = self.component_registry.get(&TypeId::of::<T>()) else {
            return false;
        };
        let meta = self.entities[entity.index as usize];
        let arch = &self.archetypes[meta.archetype_id as usize];
        let Some(col_idx) = arch.column_index(meta_reg.id) else {
            return false;
        };
        let cell_tick = arch.columns[col_idx].changed_ticks[meta.row as usize];
        (cell_tick.wrapping_sub(since_tick) as i32) > 0
    }

    pub fn query_slices<A: Component, F>(&self, mut f: F)
    where
        F: FnMut(&[Entity], &[A]),
    {
        let Some(meta) = self.component_registry.get(&TypeId::of::<A>()) else {
            return;
        };
        let mut mask = ComponentBitset::empty();
        mask.set(meta.id.0);
        for arch in &self.archetypes {
            if !arch.entities.is_empty() && arch.bitset.contains_all(&mask) {
                let col_idx = arch.column_index(meta.id).unwrap();
                let slice = unsafe { arch.columns[col_idx].as_slice::<A>() };
                f(&arch.entities, slice);
            }
        }
    }

    pub fn query_slices_mut<A: Component, B: Component, F>(&mut self, mut f: F)
    where
        F: FnMut(&[Entity], &mut [A], &[B]),
    {
        let Some(meta_a) = self.component_registry.get(&TypeId::of::<A>()).map(|m| m.id) else {
            return;
        };
        let Some(meta_b) = self.component_registry.get(&TypeId::of::<B>()).map(|m| m.id) else {
            return;
        };
        assert_ne!(meta_a, meta_b, "aliasing mutable and immutable component query");
        let mut mask = ComponentBitset::empty();
        mask.set(meta_a.0);
        mask.set(meta_b.0);
        let tick = self.world_tick;
        for arch in &mut self.archetypes {
            if !arch.entities.is_empty() && arch.bitset.contains_all(&mask) {
                let idx_a = arch.column_index(meta_a).unwrap();
                let idx_b = arch.column_index(meta_b).unwrap();
                let (col_a, col_b) = if idx_a < idx_b {
                    let (l, r) = arch.columns.split_at_mut(idx_b);
                    (&mut l[idx_a], &r[0])
                } else {
                    let (l, r) = arch.columns.split_at_mut(idx_a);
                    (&mut r[0], &l[idx_b])
                };
                let slice_a = unsafe { col_a.as_slice_mut::<A>(tick) };
                let slice_b = unsafe { col_b.as_slice::<B>() };
                f(&arch.entities, slice_a, slice_b);
            }
        }
    }

    pub fn entity_count(&self) -> usize {
        self.alive_count
    }

    fn get_or_create_archetype<T: Component>(
        &mut self,
        bitset: ComponentBitset,
        src_arch_id: usize,
        added_id: ComponentId,
    ) -> usize {
        if let Some(&id) = self.archetype_lookup.get(&bitset) {
            return id as usize;
        }
        let mut ids = self.archetypes[src_arch_id].component_ids.clone();
        ids.push(added_id);
        ids.sort();

        let mut columns = Vec::with_capacity(ids.len());
        for &cid in &ids {
            if cid == added_id {
                let factory = self
                    .component_registry
                    .get(&TypeId::of::<T>())
                    .unwrap()
                    .template_factory;
                columns.push(factory());
            } else {
                let src_idx = self.archetypes[src_arch_id].column_index(cid).unwrap();
                columns.push(self.archetypes[src_arch_id].columns[src_idx].clone_empty());
            }
        }

        let new_id = self.archetypes.len() as u32;
        self.archetypes.push(Archetype {
            bitset,
            component_ids: ids,
            columns,
            entities: Vec::new(),
        });
        self.archetype_lookup.insert(bitset, new_id);
        new_id as usize
    }
}

type DeferredOp = Box<dyn FnOnce(&mut World) + Send>;

#[derive(Default)]
pub struct CommandBuffer {
    ops: Vec<DeferredOp>,
}

impl CommandBuffer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            ops: Vec::with_capacity(cap),
        }
    }

    pub fn push(&mut self, op: impl FnOnce(&mut World) + Send + 'static) {
        self.ops.push(Box::new(op));
    }

    pub fn despawn(&mut self, entity: Entity) {
        self.push(move |w| {
            w.despawn(entity);
        });
    }

    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) {
        self.push(move |w| {
            w.insert(entity, component);
        });
    }

    pub fn remove<T: Component>(&mut self, entity: Entity) {
        self.push(move |w| {
            let _ = w.remove::<T>(entity);
        });
    }

    pub fn spawn_with<T: Component>(&mut self, component: T) {
        self.push(move |w| {
            let e = w.spawn();
            w.insert(e, component);
        });
    }

    pub fn flush(&mut self, world: &mut World) {
        for op in self.ops.drain(..) {
            op(world);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandBuffer, World};
    use crate::SparseSet;
    use bbe_core::Vec3;

    #[derive(Copy, Clone, Debug, PartialEq)]
    struct Transform {
        pos: Vec3,
    }

    #[derive(Copy, Clone, Debug, PartialEq)]
    struct Velocity {
        vel: Vec3,
    }

    #[test]
    fn ecs_spawn_migrate_despawn_and_generation_safety() {
        let mut world = World::new();
        let e1 = world.spawn();
        let e2 = world.spawn();
        assert!(world.insert(e1, Transform { pos: Vec3::new(1.0, 2.0, 3.0) }));
        assert!(world.insert(e1, Velocity { vel: Vec3::new(0.5, 0.0, 0.0) }));
        assert!(world.insert(e2, Transform { pos: Vec3::ZERO }));
        assert!(world.insert(e2, Velocity { vel: Vec3::ONE }));

        assert_eq!(world.entity_count(), 2);
        assert!(world.despawn(e1));
        assert!(!world.is_alive(e1));
        assert!(world.is_alive(e2));

        let e3 = world.spawn();
        assert_eq!(e3.index, e1.index);
        assert_ne!(e3.generation, e1.generation);
        assert!(world.get::<Transform>(e1).is_none());
    }

    #[test]
    fn ecs_soa_query_and_change_detection() {
        let mut world = World::new();
        let e = world.spawn();
        world.insert(e, Transform { pos: Vec3::ZERO });
        world.insert(e, Velocity { vel: Vec3::new(10.0, 0.0, 0.0) });

        let t0 = world.advance_tick();
        assert!(!world.changed_since::<Transform>(e, t0));

        world.advance_tick();
        world.query_slices_mut::<Transform, Velocity, _>(|_ents, transforms, vels| {
            for (t, v) in transforms.iter_mut().zip(vels.iter()) {
                t.pos += v.vel * 0.5;
            }
        });

        assert_eq!(world.get::<Transform>(e).unwrap().pos, Vec3::new(5.0, 0.0, 0.0));
        assert!(world.changed_since::<Transform>(e, t0));
    }

    #[test]
    fn ecs_sparse_set_and_command_buffer() {
        let mut world = World::new();
        let e = world.spawn();
        let mut cmd = CommandBuffer::with_capacity(16);
        cmd.insert(e, Transform { pos: Vec3::Y });
        cmd.flush(&mut world);
        assert_eq!(world.get::<Transform>(e).unwrap().pos, Vec3::Y);

        let mut tags = SparseSet::new();
        tags.insert(e, 99u32);
        assert_eq!(tags.get(e), Some(&99));
        assert_eq!(tags.remove(e), Some(99));
        assert!(tags.get(e).is_none());
    }
}
