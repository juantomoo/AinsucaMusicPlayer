use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum QueueError {
    #[error("índice de cola fuera de rango: {index} (tamaño: {len})")]
    IndexOutOfRange { index: usize, len: usize },
}

pub type Result<T> = std::result::Result<T, QueueError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot<T> {
    items: Vec<T>,
    order: Vec<usize>,
    cursor: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

/// Cola de reproducción genérica con Shuffle Fisher-Yates sin repetición,
/// Repeat (`Off` / `All` / `One`), historial acotado y Undo/Redo.
#[derive(Debug, Clone)]
pub struct PlayQueue<T: Clone> {
    items: Vec<T>,
    /// Permutación de índices dentro de `items` que define el orden real de reproducción.
    order: Vec<usize>,
    /// Posición actual dentro de `order`.
    cursor: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    history: VecDeque<T>,
    max_history: usize,
    undo_stack: VecDeque<Snapshot<T>>,
    redo_stack: Vec<Snapshot<T>>,
    max_undo: usize,
    rng_state: u64,
}

impl<T: Clone> Default for PlayQueue<T> {
    fn default() -> Self {
        Self::new(0xA1E5_0CA1_2026_0001)
    }
}

impl<T: Clone> PlayQueue<T> {
    pub fn new(seed: u64) -> Self {
        Self {
            items: Vec::new(),
            order: Vec::new(),
            cursor: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            history: VecDeque::new(),
            max_history: 200,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            max_undo: 50,
            rng_state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    pub fn with_random_seed() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0xA1E5_0CA1_2026_0001);
        Self::new(nanos ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next_u64(&mut self) -> u64 {
        // xorshift64* (rápido, sin dependencias, determinista con semilla)
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn save_undo(&mut self) {
        let snap = Snapshot {
            items: self.items.clone(),
            order: self.order.clone(),
            cursor: self.cursor,
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        if self.undo_stack.len() >= self.max_undo {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(snap);
        self.redo_stack.clear();
    }

    fn apply_snapshot(&mut self, snap: Snapshot<T>) {
        self.items = snap.items;
        self.order = snap.order;
        self.cursor = snap.cursor;
        self.shuffle = snap.shuffle;
        self.repeat = snap.repeat;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let current = Snapshot {
            items: self.items.clone(),
            order: self.order.clone(),
            cursor: self.cursor,
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        self.redo_stack.push(current);
        self.apply_snapshot(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = Snapshot {
            items: self.items.clone(),
            order: self.order.clone(),
            cursor: self.cursor,
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        self.undo_stack.push_back(current);
        self.apply_snapshot(next);
        true
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn is_shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    pub fn current(&self) -> Option<&T> {
        let pos = self.cursor?;
        let item_idx = *self.order.get(pos)?;
        self.items.get(item_idx)
    }

    pub fn history(&self) -> Vec<&T> {
        self.history.iter().collect()
    }

    pub fn ordered_items(&self) -> Vec<&T> {
        self.order
            .iter()
            .filter_map(|&idx| self.items.get(idx))
            .collect()
    }

    pub fn push(&mut self, item: T) {
        self.save_undo();
        let idx = self.items.len();
        self.items.push(item);
        self.order.push(idx);
        if self.cursor.is_none() {
            self.cursor = Some(0);
        }
    }

    pub fn extend(&mut self, new_items: impl IntoIterator<Item = T>) {
        self.save_undo();
        let start = self.items.len();
        self.items.extend(new_items);
        for idx in start..self.items.len() {
            self.order.push(idx);
        }
        if self.cursor.is_none() && !self.order.is_empty() {
            self.cursor = Some(0);
        }
    }

    /// Inserta `item` inmediatamente después de la pista actual.
    pub fn play_next(&mut self, item: T) {
        self.save_undo();
        let idx = self.items.len();
        self.items.push(item);
        match self.cursor {
            Some(pos) if pos < self.order.len() => self.order.insert(pos + 1, idx),
            _ => {
                self.order.push(idx);
                self.cursor = Some(0);
            }
        }
    }

    pub fn remove_at_order_pos(&mut self, pos: usize) -> Result<T> {
        if pos >= self.order.len() {
            return Err(QueueError::IndexOutOfRange {
                index: pos,
                len: self.order.len(),
            });
        }
        self.save_undo();
        let removed_idx = self.order.remove(pos);
        let item = self.items.remove(removed_idx);
        for idx in &mut self.order {
            if *idx > removed_idx {
                *idx -= 1;
            }
        }
        if self.order.is_empty() {
            self.cursor = None;
        } else if let Some(cur) = self.cursor {
            if pos < cur || cur >= self.order.len() {
                self.cursor = Some(cur.saturating_sub(1).min(self.order.len() - 1));
            }
        }
        Ok(item)
    }

    pub fn move_order(&mut self, from: usize, to: usize) -> Result<()> {
        let len = self.order.len();
        if from >= len {
            return Err(QueueError::IndexOutOfRange { index: from, len });
        }
        if to >= len {
            return Err(QueueError::IndexOutOfRange { index: to, len });
        }
        if from == to {
            return Ok(());
        }
        self.save_undo();
        let current_item_idx = self.cursor.and_then(|c| self.order.get(c).copied());
        let val = self.order.remove(from);
        self.order.insert(to, val);
        if let Some(target) = current_item_idx {
            self.cursor = self.order.iter().position(|&i| i == target);
        }
        Ok(())
    }

    pub fn clear(&mut self) {
        self.save_undo();
        self.items.clear();
        self.order.clear();
        self.cursor = None;
    }

    pub fn jump_to(&mut self, pos: usize) -> Result<&T> {
        if pos >= self.order.len() {
            return Err(QueueError::IndexOutOfRange {
                index: pos,
                len: self.order.len(),
            });
        }
        self.cursor = Some(pos);
        self.current().ok_or(QueueError::IndexOutOfRange {
            index: pos,
            len: self.order.len(),
        })
    }

    /// Reaplica la mezcla Fisher-Yates preservando la pista actual (útil tras `clear()` + `extend()`).
    pub fn reshuffle(&mut self) {
        self.shuffle = false;
        self.set_shuffle(true);
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.save_undo();
        let current_item_idx = self.cursor.and_then(|c| self.order.get(c).copied());
        self.shuffle = enabled;
        if enabled {
            let mut rest: Vec<usize> = (0..self.items.len())
                .filter(|&i| Some(i) != current_item_idx)
                .collect();
            for i in (1..rest.len()).rev() {
                let j = (self.next_u64() as usize) % (i + 1);
                rest.swap(i, j);
            }
            self.order.clear();
            if let Some(cur_idx) = current_item_idx {
                self.order.push(cur_idx);
                self.order.extend(rest);
                self.cursor = Some(0);
            } else {
                self.order = rest;
                self.cursor = (!self.order.is_empty()).then_some(0);
            }
        } else {
            self.order = (0..self.items.len()).collect();
            self.cursor = current_item_idx;
        }
    }

    pub fn peek_next(&self) -> Option<&T> {
        let pos = self.cursor?;
        let next_pos = match self.repeat {
            RepeatMode::One => pos,
            RepeatMode::Off => {
                if pos + 1 < self.order.len() {
                    pos + 1
                } else {
                    return None;
                }
            }
            RepeatMode::All => (pos + 1) % self.order.len(),
        };
        self.order.get(next_pos).and_then(|&idx| self.items.get(idx))
    }

    fn record_history(&mut self, item: T) {
        if self.history.len() >= self.max_history {
            self.history.pop_front();
        }
        self.history.push_back(item);
    }

    pub fn advance(&mut self) -> Option<&T> {
        let pos = self.cursor?;
        let next_pos = match self.repeat {
            RepeatMode::One => pos,
            RepeatMode::Off => {
                if pos + 1 < self.order.len() {
                    pos + 1
                } else {
                    return None;
                }
            }
            RepeatMode::All => (pos + 1) % self.order.len(),
        };
        if let Some(cur) = self.current().cloned() {
            self.record_history(cur);
        }
        self.cursor = Some(next_pos);
        self.current()
    }

    pub fn previous(&mut self) -> Option<&T> {
        let pos = self.cursor?;
        let prev_pos = if pos > 0 {
            pos - 1
        } else if self.repeat == RepeatMode::All && !self.order.is_empty() {
            self.order.len() - 1
        } else {
            0
        };
        self.cursor = Some(prev_pos);
        self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_preserves_current_and_contains_every_track_once() {
        let mut q = PlayQueue::new(42);
        q.extend(["A", "B", "C", "D", "E"]);
        q.jump_to(2).unwrap(); // "C"
        q.set_shuffle(true);
        assert_eq!(q.current(), Some(&"C"));
        let mut sorted: Vec<_> = q.ordered_items().into_iter().copied().collect();
        sorted.sort();
        assert_eq!(sorted, vec!["A", "B", "C", "D", "E"]);

        q.set_shuffle(false);
        assert_eq!(q.current(), Some(&"C"));
        assert_eq!(q.ordered_items(), vec![&"A", &"B", &"C", &"D", &"E"]);
    }

    #[test]
    fn play_next_repeat_and_undo_redo_work() {
        let mut q = PlayQueue::new(7);
        q.extend([1, 2, 3]);
        q.play_next(99);
        assert_eq!(q.ordered_items(), vec![&1, &99, &2, &3]);
        assert!(q.undo());
        assert_eq!(q.ordered_items(), vec![&1, &2, &3]);
        assert!(q.redo());
        assert_eq!(q.ordered_items(), vec![&1, &99, &2, &3]);

        assert_eq!(q.advance(), Some(&99));
        assert_eq!(q.history(), vec![&1]);

        q.set_repeat_mode(RepeatMode::One);
        assert_eq!(q.peek_next(), Some(&99));
        assert_eq!(q.advance(), Some(&99));

        q.set_repeat_mode(RepeatMode::All);
        q.jump_to(3).unwrap();
        assert_eq!(q.advance(), Some(&1));
    }

    #[test]
    fn remove_and_move_maintain_cursor() {
        let mut q = PlayQueue::new(9);
        q.extend(["x", "y", "z"]);
        q.jump_to(2).unwrap(); // "z"
        assert_eq!(q.remove_at_order_pos(0).unwrap(), "x");
        assert_eq!(q.current(), Some(&"z"));
        q.move_order(1, 0).unwrap();
        assert_eq!(q.current(), Some(&"z"));
        assert_eq!(q.ordered_items(), vec![&"z", &"y"]);
    }
}
