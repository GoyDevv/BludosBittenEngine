use crate::value::{ObjHandle, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
enum Color {
    White,
    Gray,
    Black,
}

pub enum ObjKind {
    String(String),
    List(Vec<Value>),
}

struct Slot {
    generation: u16,
    color: Color,
    alive: bool,
    kind: Option<ObjKind>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
enum GcPhase {
    Idle,
    Marking,
    Sweeping,
}

pub struct Heap {
    slots: Vec<Slot>,
    free_list: Vec<u32>,
    interned: HashMap<String, ObjHandle>,
    gray_stack: Vec<u32>,
    sweep_cursor: usize,
    phase: GcPhase,
    live_count: usize,
    gc_threshold: usize,
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}

impl Heap {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_list: Vec::new(),
            interned: HashMap::new(),
            gray_stack: Vec::new(),
            sweep_cursor: 0,
            phase: GcPhase::Idle,
            live_count: 0,
            gc_threshold: 1024,
        }
    }

    pub fn alloc_string(&mut self, s: &str) -> ObjHandle {
        if let Some(&h) = self.interned.get(s) {
            if matches!(self.phase, GcPhase::Marking | GcPhase::Sweeping) {
                if let Some(slot) = self.slots.get_mut(h.index as usize) {
                    if slot.alive && slot.generation == h.generation && slot.color == Color::White {
                        slot.color = Color::Black;
                    }
                }
            }
            return h;
        }
        let owned = s.to_string();
        let h = self.alloc_raw(ObjKind::String(owned.clone()));
        self.interned.insert(owned, h);
        h
    }

    pub fn alloc_list(&mut self, items: Vec<Value>) -> ObjHandle {
        let phase = self.phase;
        let children: Vec<ObjHandle> = if phase != GcPhase::Idle {
            items.iter().filter_map(|v| v.as_handle()).collect()
        } else {
            Vec::new()
        };
        let h = self.alloc_raw(ObjKind::List(items));
        if phase == GcPhase::Marking {
            for ch in children {
                self.mark_handle(ch);
            }
        } else if phase == GcPhase::Sweeping {
            for ch in children {
                self.mark_transitive_black(ch);
            }
        }
        h
    }

    fn alloc_raw(&mut self, kind: ObjKind) -> ObjHandle {
        self.live_count += 1;
        if let Some(idx) = self.free_list.pop() {
            let color = if self.phase == GcPhase::Marking
                || (self.phase == GcPhase::Sweeping && (idx as usize) >= self.sweep_cursor)
            {
                Color::Black
            } else {
                Color::White
            };
            let slot = &mut self.slots[idx as usize];
            slot.alive = true;
            slot.color = color;
            slot.kind = Some(kind);
            ObjHandle {
                index: idx,
                generation: slot.generation,
            }
        } else {
            let idx = self.slots.len() as u32;
            let color = if self.phase == GcPhase::Marking
                || (self.phase == GcPhase::Sweeping && (idx as usize) >= self.sweep_cursor)
            {
                Color::Black
            } else {
                Color::White
            };
            self.slots.push(Slot {
                generation: 1,
                color,
                alive: true,
                kind: Some(kind),
            });
            ObjHandle {
                index: idx,
                generation: 1,
            }
        }
    }

    #[inline]
    pub fn get(&self, h: ObjHandle) -> Option<&ObjKind> {
        let slot = self.slots.get(h.index as usize)?;
        if slot.alive && slot.generation == h.generation {
            slot.kind.as_ref()
        } else {
            None
        }
    }

    #[inline]
    pub fn get_list_mut(&mut self, h: ObjHandle) -> Option<&mut Vec<Value>> {
        let slot = self.slots.get_mut(h.index as usize)?;
        if slot.alive && slot.generation == h.generation {
            if let Some(ObjKind::List(vec)) = &mut slot.kind {
                return Some(vec);
            }
        }
        None
    }

    #[inline]
    pub fn write_barrier(&mut self, parent: ObjHandle, child: Value) {
        if self.phase == GcPhase::Idle {
            return;
        }
        let Some(ch) = child.as_handle() else {
            return;
        };
        let parent_idx = parent.index as usize;
        if self.phase == GcPhase::Marking {
            let parent_is_black = self
                .slots
                .get(parent_idx)
                .is_some_and(|s| s.alive && s.generation == parent.generation && s.color == Color::Black);
            if parent_is_black {
                self.mark_handle(ch);
            }
        } else if self.phase == GcPhase::Sweeping {
            let parent_survives = self.slots.get(parent_idx).is_some_and(|s| {
                s.alive
                    && s.generation == parent.generation
                    && (s.color == Color::Black || parent_idx < self.sweep_cursor)
            });
            if parent_survives {
                self.mark_transitive_black(ch);
            }
        }
    }

    pub fn gc_step(&mut self, roots: &[Value], budget: Duration) {
        let start = Instant::now();
        if self.phase == GcPhase::Idle {
            if self.live_count < self.gc_threshold {
                return;
            }
            self.phase = GcPhase::Marking;
            self.gray_stack.clear();
            for &r in roots {
                if let Some(h) = r.as_handle() {
                    self.mark_handle(h);
                }
            }
        }

        while self.phase == GcPhase::Marking {
            if start.elapsed() >= budget {
                return;
            }
            let Some(idx) = self.gray_stack.pop() else {
                for &r in roots {
                    if let Some(h) = r.as_handle() {
                        self.mark_handle(h);
                    }
                }
                if self.gray_stack.is_empty() {
                    self.phase = GcPhase::Sweeping;
                    self.sweep_cursor = 0;
                    break;
                }
                continue;
            };
            self.slots[idx as usize].color = Color::Black;
            let children: Vec<ObjHandle> = match &self.slots[idx as usize].kind {
                Some(ObjKind::List(items)) => items.iter().filter_map(|v| v.as_handle()).collect(),
                _ => Vec::new(),
            };
            for ch in children {
                self.mark_handle(ch);
            }
        }

        while self.phase == GcPhase::Sweeping {
            if start.elapsed() >= budget {
                return;
            }
            if self.sweep_cursor >= self.slots.len() {
                self.phase = GcPhase::Idle;
                self.gc_threshold = (self.live_count * 2).max(1024);
                break;
            }
            let i = self.sweep_cursor;
            self.sweep_cursor += 1;
            let slot = &mut self.slots[i];
            if slot.alive {
                if slot.color == Color::White {
                    if let Some(ObjKind::String(s)) = &slot.kind {
                        self.interned.remove(s);
                    }
                    slot.alive = false;
                    slot.kind = None;
                    slot.generation = slot.generation.wrapping_add(1).max(1);
                    self.free_list.push(i as u32);
                    self.live_count = self.live_count.saturating_sub(1);
                } else {
                    slot.color = Color::White;
                }
            }
        }
    }

    pub fn live_objects(&self) -> usize {
        self.live_count
    }

    fn mark_handle(&mut self, h: ObjHandle) {
        if let Some(slot) = self.slots.get_mut(h.index as usize) {
            if slot.alive && slot.generation == h.generation && slot.color == Color::White {
                slot.color = Color::Gray;
                self.gray_stack.push(h.index);
            }
        }
    }

    fn mark_transitive_black(&mut self, h: ObjHandle) {
        self.mark_handle(h);
        while let Some(idx) = self.gray_stack.pop() {
            if let Some(slot) = self.slots.get_mut(idx as usize) {
                if !slot.alive {
                    continue;
                }
                slot.color = Color::Black;
            }
            let children: Vec<ObjHandle> = match &self.slots[idx as usize].kind {
                Some(ObjKind::List(items)) => items.iter().filter_map(|v| v.as_handle()).collect(),
                _ => Vec::new(),
            };
            for ch in children {
                self.mark_handle(ch);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interned_string_lookup_during_marking_and_sweeping_survives_gc() {
        let mut heap = Heap::new();
        let h_mark = heap.alloc_string("interned_marking");
        heap.phase = GcPhase::Marking;
        assert_eq!(heap.slots[h_mark.index as usize].color, Color::White);

        let h_mark_lookup = heap.alloc_string("interned_marking");
        assert_eq!(h_mark_lookup, h_mark);
        assert_eq!(heap.slots[h_mark.index as usize].color, Color::Black);

        heap.gc_step(&[], Duration::from_secs(1));
        assert_eq!(heap.phase, GcPhase::Idle);
        assert!(matches!(heap.get(h_mark), Some(ObjKind::String(s)) if s == "interned_marking"));

        let h_sweep = heap.alloc_string("interned_sweeping");
        heap.phase = GcPhase::Sweeping;
        heap.sweep_cursor = 0;
        assert_eq!(heap.slots[h_sweep.index as usize].color, Color::White);

        let h_sweep_lookup = heap.alloc_string("interned_sweeping");
        assert_eq!(h_sweep_lookup, h_sweep);
        assert_eq!(heap.slots[h_sweep.index as usize].color, Color::Black);

        heap.gc_step(&[], Duration::from_secs(1));
        assert_eq!(heap.phase, GcPhase::Idle);
        assert!(matches!(heap.get(h_sweep), Some(ObjKind::String(s)) if s == "interned_sweeping"));
    }
}

#[cfg(test)]
mod wave0_gc_tests {
    use super::*;

    #[test]
    fn alloc_list_during_marking_preserves_white_children() {
        let mut heap = Heap::new();
        let child = heap.alloc_string("child_value");
        heap.phase = GcPhase::Marking;
        let parent = heap.alloc_list(vec![Value::from_handle(child)]);
        heap.gc_step(&[Value::from_handle(parent)], std::time::Duration::from_secs(1));
        assert!(matches!(heap.get(child), Some(ObjKind::String(s)) if s == "child_value"));
    }

    #[test]
    fn sweeping_alloc_list_and_write_barrier_mark_transitive_white_children() {
        let mut heap = Heap::new();
        let grandchild = heap.alloc_string("grandchild_alive");
        let child = heap.alloc_list(vec![Value::from_handle(grandchild)]);
        heap.phase = GcPhase::Sweeping;
        heap.sweep_cursor = 0;
        let parent = heap.alloc_list(vec![Value::from_handle(child)]);
        heap.gc_step(&[Value::from_handle(parent)], std::time::Duration::from_secs(1));
        assert_eq!(heap.phase, GcPhase::Idle);
        assert!(matches!(heap.get(grandchild), Some(ObjKind::String(s)) if s == "grandchild_alive"));

        let gc2 = heap.alloc_string("wb_grandchild_alive");
        let c2 = heap.alloc_list(vec![Value::from_handle(gc2)]);
        let p2 = heap.alloc_list(vec![]);
        heap.phase = GcPhase::Sweeping;
        heap.sweep_cursor = 0;
        heap.slots[p2.index as usize].color = Color::Black;
        if let Some(list) = heap.get_list_mut(p2) {
            list.push(Value::from_handle(c2));
        }
        heap.write_barrier(p2, Value::from_handle(c2));
        heap.gc_step(&[Value::from_handle(p2)], std::time::Duration::from_secs(1));
        assert_eq!(heap.phase, GcPhase::Idle);
        assert!(matches!(heap.get(gc2), Some(ObjKind::String(s)) if s == "wb_grandchild_alive"));
    }
}
