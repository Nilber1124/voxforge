//! Fixed-capacity sample FIFO used to hand audio between PipeWire streams
//! that live on the same loop thread. Never allocates after construction.

pub struct Fifo {
    buf: Vec<f32>,
    read: usize,
    len: usize,
}

impl Fifo {
    pub fn with_capacity(capacity: usize) -> Self {
        Self { buf: vec![0.0; capacity.max(1)], read: 0, len: 0 }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    pub fn clear(&mut self) {
        self.read = 0;
        self.len = 0;
    }

    /// Appends samples; if the FIFO is full the oldest samples are dropped.
    pub fn push(&mut self, data: &[f32]) {
        let cap = self.buf.len();
        let data = if data.len() > cap { &data[data.len() - cap..] } else { data };
        let overflow = (self.len + data.len()).saturating_sub(cap);
        if overflow > 0 {
            self.discard(overflow);
        }
        let mut write = (self.read + self.len) % cap;
        for &s in data {
            self.buf[write] = s;
            write += 1;
            if write == cap {
                write = 0;
            }
        }
        self.len += data.len();
    }

    /// Pops up to `out.len()` samples; returns how many were written.
    pub fn pop_into(&mut self, out: &mut [f32]) -> usize {
        let n = out.len().min(self.len);
        let cap = self.buf.len();
        for slot in out.iter_mut().take(n) {
            *slot = self.buf[self.read];
            self.read += 1;
            if self.read == cap {
                self.read = 0;
            }
        }
        self.len -= n;
        n
    }

    pub fn discard(&mut self, n: usize) {
        let n = n.min(self.len);
        self.read = (self.read + n) % self.buf.len();
        self.len -= n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_pop_wraps() {
        let mut f = Fifo::with_capacity(4);
        f.push(&[1.0, 2.0, 3.0]);
        let mut out = [0.0; 2];
        assert_eq!(f.pop_into(&mut out), 2);
        assert_eq!(out, [1.0, 2.0]);
        f.push(&[4.0, 5.0, 6.0]);
        let mut out = [0.0; 4];
        assert_eq!(f.pop_into(&mut out), 4);
        assert_eq!(out, [3.0, 4.0, 5.0, 6.0]);
        assert!(f.is_empty());
    }

    #[test]
    fn overflow_drops_oldest() {
        let mut f = Fifo::with_capacity(3);
        f.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let mut out = [0.0; 3];
        f.pop_into(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0]);
        f.push(&[1.0, 2.0]);
        f.push(&[3.0, 4.0]);
        let mut out = [0.0; 3];
        assert_eq!(f.pop_into(&mut out), 3);
        assert_eq!(out, [2.0, 3.0, 4.0]);
    }
}
