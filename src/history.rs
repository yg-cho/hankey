//! Undo and redo of moves, kept per window and bounded.

use crate::action::HistoryStep;
use crate::geometry::Rect;

/// Moves remembered for one window; older ones are forgotten.
const STEPS_PER_WINDOW: usize = 50;
/// Windows remembered; the one moved longest ago is forgotten first.
const WINDOWS: usize = 32;

struct Record<W> {
    window: W,
    undo: Vec<Rect>,
    redo: Vec<Rect>,
}

/// `W` identifies a window; equal values are the same window.
pub struct History<W> {
    /// Least recently moved first.
    records: Vec<Record<W>>,
}

impl<W: PartialEq> Default for History<W> {
    fn default() -> Self {
        History {
            records: Vec::new(),
        }
    }
}

fn push_bounded(stack: &mut Vec<Rect>, frame: Rect) {
    if stack.len() == STEPS_PER_WINDOW {
        stack.remove(0);
    }
    stack.push(frame);
}

impl<W: PartialEq> History<W> {
    /// `window` was moved away from `from` by an action other than undo or redo.
    pub fn record(&mut self, window: W, from: Rect) {
        let mut record = match self.records.iter().position(|r| r.window == window) {
            Some(i) => self.records.remove(i),
            None => Record {
                window,
                undo: Vec::new(),
                redo: Vec::new(),
            },
        };
        push_bounded(&mut record.undo, from);
        record.redo.clear();
        if self.records.len() == WINDOWS {
            self.records.remove(0);
        }
        self.records.push(record);
    }

    /// The frame `step` takes `window` to, now that it sits at `current`. `current`
    /// becomes the frame the opposite step returns to.
    pub fn step(&mut self, window: &W, step: HistoryStep, current: Rect) -> Option<Rect> {
        let record = self.records.iter_mut().find(|r| r.window == *window)?;
        let (from, to) = match step {
            HistoryStep::Undo => (&mut record.undo, &mut record.redo),
            HistoryStep::Redo => (&mut record.redo, &mut record.undo),
        };
        let goal = from.pop()?;
        push_bounded(to, current);
        Some(goal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HistoryStep::{Redo, Undo};

    fn at(x: f64) -> Rect {
        Rect {
            x,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }
    }

    #[test]
    fn undo_returns_to_each_earlier_frame_then_runs_out() {
        let mut h = History::default();
        h.record("win", at(0.0));
        h.record("win", at(1.0));
        assert_eq!(h.step(&"win", Undo, at(2.0)), Some(at(1.0)));
        assert_eq!(h.step(&"win", Undo, at(1.0)), Some(at(0.0)));
        assert_eq!(h.step(&"win", Undo, at(0.0)), None);
    }

    #[test]
    fn redo_reapplies_what_undo_took_back() {
        let mut h = History::default();
        h.record("win", at(0.0));
        h.record("win", at(1.0));
        h.step(&"win", Undo, at(2.0));
        h.step(&"win", Undo, at(1.0));
        assert_eq!(h.step(&"win", Redo, at(0.0)), Some(at(1.0)));
        assert_eq!(h.step(&"win", Redo, at(1.0)), Some(at(2.0)));
        assert_eq!(h.step(&"win", Redo, at(2.0)), None);
        assert_eq!(h.step(&"win", Undo, at(2.0)), Some(at(1.0)));
    }

    #[test]
    fn a_new_move_clears_redo() {
        let mut h = History::default();
        h.record("win", at(0.0));
        h.step(&"win", Undo, at(1.0));
        h.record("win", at(0.0));
        assert_eq!(h.step(&"win", Redo, at(5.0)), None);
    }

    #[test]
    fn windows_keep_separate_histories() {
        let mut h = History::default();
        h.record("a", at(0.0));
        h.record("b", at(10.0));
        assert_eq!(h.step(&"a", Undo, at(1.0)), Some(at(0.0)));
        assert_eq!(h.step(&"a", Undo, at(0.0)), None);
        assert_eq!(h.step(&"b", Undo, at(11.0)), Some(at(10.0)));
        assert_eq!(h.step(&"c", Undo, at(0.0)), None);
    }

    #[test]
    fn only_the_latest_moves_of_a_window_are_kept() {
        let mut h = History::default();
        for i in 0..STEPS_PER_WINDOW + 5 {
            h.record("win", at(i as f64));
        }
        let mut undone = 0;
        let mut current = at(-1.0);
        while let Some(goal) = h.step(&"win", Undo, current) {
            current = goal;
            undone += 1;
        }
        assert_eq!(undone, STEPS_PER_WINDOW);
        assert_eq!(current, at(5.0));
    }

    #[test]
    fn the_window_moved_longest_ago_is_forgotten_first() {
        let mut h = History::default();
        for i in 0..WINDOWS {
            h.record(i, at(i as f64));
        }
        h.record(0, at(100.0));
        h.record(WINDOWS, at(0.0));
        assert_eq!(h.step(&1, Undo, at(0.0)), None);
        assert_eq!(h.step(&0, Undo, at(0.0)), Some(at(100.0)));
        assert_eq!(h.step(&WINDOWS, Undo, at(1.0)), Some(at(0.0)));
    }
}
