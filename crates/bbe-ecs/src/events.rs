// Double-buffered typed event queue so events emitted in one stage stay readable through the next frame.

#[derive(Clone, Debug)]
pub struct EventQueue<T> {
    current: Vec<T>,
    previous: Vec<T>,
}

impl<T> Default for EventQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> EventQueue<T> {
    pub fn new() -> Self {
        Self {
            current: Vec::new(),
            previous: Vec::new(),
        }
    }

    pub fn send(&mut self, event: T) {
        self.current.push(event);
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.previous.iter().chain(self.current.iter())
    }

    pub fn current(&self) -> &[T] {
        &self.current
    }

    pub fn len(&self) -> usize {
        self.previous.len() + self.current.len()
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_empty() && self.previous.is_empty()
    }

    pub fn swap_buffers(&mut self) {
        self.previous.clear();
        std::mem::swap(&mut self.previous, &mut self.current);
    }

    pub fn clear(&mut self) {
        self.current.clear();
        self.previous.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_queue_retains_events_across_one_swap() {
        let mut q = EventQueue::new();
        q.send("door_open");
        assert_eq!(q.len(), 1);
        q.swap_buffers();
        assert_eq!(q.iter().copied().collect::<Vec<_>>(), vec!["door_open"]);
        q.send("footstep");
        assert_eq!(
            q.iter().copied().collect::<Vec<_>>(),
            vec!["door_open", "footstep"]
        );
        q.swap_buffers();
        assert_eq!(q.iter().copied().collect::<Vec<_>>(), vec!["footstep"]);
        q.swap_buffers();
        assert!(q.is_empty());
    }
}
