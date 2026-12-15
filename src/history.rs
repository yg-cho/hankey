//! Last 60 samples of each summary value, for the trend graphs.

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
