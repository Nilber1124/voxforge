//! Small numeric helpers shared by the processors.

use super::SAMPLE_RATE;

pub const MIN_DB: f32 = -120.0;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn lin_to_db(lin: f32) -> f32 {
    if lin <= 1e-6 {
        MIN_DB
    } else {
        20.0 * lin.log10()
    }
}

/// One-pole coefficient for a time constant in milliseconds.
/// `y += (x - y) * coef` reaches ~63% of a step after `ms`.
#[inline]
pub fn time_coef(ms: f32) -> f32 {
    let samples = (ms.max(0.01) * 0.001 * SAMPLE_RATE).max(1.0);
    1.0 - (-1.0 / samples).exp()
}

/// Per-sample linear parameter smoother (avoids zipper noise / clicks).
#[derive(Debug, Clone)]
pub struct Smoothed {
    current: f32,
    target: f32,
    coef: f32,
}

impl Smoothed {
    pub fn new(value: f32, ms: f32) -> Self {
        Self { current: value, target: value, coef: time_coef(ms) }
    }

    #[inline]
    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let diff = self.target - self.current;
        // Snap when close: f32 rounding would otherwise stall the one-pole
        // a few ulps away from the target forever (1e-4 = -80 dB step).
        if diff.abs() < 1e-4 {
            self.current = self.target;
        } else {
            self.current += diff * self.coef;
        }
        self.current
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.current == self.target
    }

    pub fn reset(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }
}

/// Peak of a block of samples.
#[inline]
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// RMS of a block of samples.
#[inline]
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_roundtrip() {
        for db in [-60.0, -20.0, -6.0, 0.0, 6.0] {
            assert!((lin_to_db(db_to_lin(db)) - db).abs() < 1e-3);
        }
        assert_eq!(lin_to_db(0.0), MIN_DB);
    }

    #[test]
    fn smoother_converges() {
        let mut s = Smoothed::new(0.0, 5.0);
        s.set(1.0);
        for _ in 0..48_000 {
            s.next();
        }
        assert!(s.is_settled());
        assert_eq!(s.next(), 1.0);
    }
}
