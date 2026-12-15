//! Last 60 samples of each summary value, for the trend graphs.

use crate::collect::Snapshot;

pub const LEN: usize = 60;

/// Fixed-length ring buffer. Once full, each push drops the oldest sample.
#[derive(Debug, Clone)]
pub struct Ring {
    buf: [u64; LEN],
    next: usize,
    len: usize,
}

impl Default for Ring {
    fn default() -> Self {
        Self { buf: [0; LEN], next: 0, len: 0 }
    }
}

impl Ring {
    pub fn push(&mut self, value: u64) {
        self.buf[self.next] = value;
        self.next = (self.next + 1) % LEN;
        self.len = (self.len + 1).min(LEN);
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Samples from oldest to newest.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = u64> + '_ {
        let start = (self.next + LEN - self.len) % LEN;
        let (head, tail) = if start + self.len <= LEN {
            (&self.buf[start..start + self.len], &self.buf[..0])
        } else {
            (&self.buf[start..], &self.buf[..self.next])
        };
        head.iter().chain(tail).copied()
    }
}

/// Trend graph data for the summary panels.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// Whole percent.
    pub cpu: Ring,
    /// Bytes in use.
    pub mem: Ring,
    /// Received plus sent, bytes per second.
    pub net: Ring,
}

impl History {
    pub fn record(&mut self, snap: &Snapshot) {
        self.cpu.push(snap.cpu.total.round() as u64);
        self.mem.push(snap.mem.used);
        self.net.push(snap.net.rx + snap.net.tx);
    }
}
