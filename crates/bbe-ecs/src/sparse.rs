use crate::world::Entity;

pub struct SparseSet<T> {
    sparse: Vec<u32>,
    dense_entities: Vec<Entity>,
    dense_data: Vec<T>,
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SparseSet<T> {
    const EMPTY: u32 = u32::MAX;

    pub fn new() -> Self {
        Self {
            sparse: Vec::new(),
            dense_entities: Vec::new(),
            dense_data: Vec::new(),
        }
    }

    pub fn insert(&mut self, entity: Entity, value: T) -> Option<T> {
        let idx = entity.index as usize;
        if idx >= self.sparse.len() {
            self.sparse.resize(idx + 1, Self::EMPTY);
        }
        let dense_idx = self.sparse[idx];
        if dense_idx != Self::EMPTY {
            let d = dense_idx as usize;
            if self.dense_entities[d] == entity {
                return Some(std::mem::replace(&mut self.dense_data[d], value));
            }
        }
        let new_dense = self.dense_entities.len() as u32;
        self.sparse[idx] = new_dense;
        self.dense_entities.push(entity);
        self.dense_data.push(value);
        None
    }

    pub fn remove(&mut self, entity: Entity) -> Option<T> {
        let idx = entity.index as usize;
        if idx >= self.sparse.len() {
            return None;
        }
        let dense_idx = self.sparse[idx];
        if dense_idx == Self::EMPTY {
            return None;
        }
        let d = dense_idx as usize;
        if self.dense_entities[d] != entity {
            return None;
        }
        self.sparse[idx] = Self::EMPTY;
        self.dense_entities.swap_remove(d);
        let removed = self.dense_data.swap_remove(d);
        if d < self.dense_entities.len() {
            let moved_entity = self.dense_entities[d];
            self.sparse[moved_entity.index as usize] = d as u32;
        }
        Some(removed)
    }

    #[inline]
    pub fn get(&self, entity: Entity) -> Option<&T> {
        let idx = entity.index as usize;
        let dense_idx = *self.sparse.get(idx)?;
        if dense_idx == Self::EMPTY {
            return None;
        }
        let d = dense_idx as usize;
        if self.dense_entities[d] == entity {
            Some(&self.dense_data[d])
        } else {
            None
        }
    }

    #[inline]
    pub fn entities(&self) -> &[Entity] {
        &self.dense_entities
    }

    #[inline]
    pub fn data(&self) -> &[T] {
        &self.dense_data
    }

    #[inline]
    pub fn data_mut(&mut self) -> &mut [T] {
        &mut self.dense_data
    }
}
