//! Feed-forward, log-domain compressor with soft knee.
//!
//! Gain computer (Giannoulis/Massberg/Reiss, "Digital Dynamic Range
//! Compressor Design", JAES 2012) with a smoothed peak detector applied to
//! the gain-reduction signal (attack / release in dB domain), followed by
//! smoothed make-up gain.

use super::util::{db_to_lin, lin_to_db, time_coef, Smoothed};

const KNEE_DB: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressorSettings {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

pub struct Compressor {
    enabled: bool,
    threshold_db: f32,
    ratio: f32,
    attack_coef: f32,
    release_coef: f32,
    /// Smoothed gain reduction in dB (>= 0).
    gr_db: f32,
    makeup: Smoothed,
    bypass_mix: Smoothed,
    /// Max gain reduction since last `take_max_reduction`.
    max_gr_db: f32,
}

impl Compressor {
    pub fn new() -> Self {
        let mut c = Self {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_coef: 0.0,
            release_coef: 0.0,
            gr_db: 0.0,
            makeup: Smoothed::new(1.0, 20.0),
            bypass_mix: Smoothed::new(0.0, 10.0),
            max_gr_db: 0.0,
        };
        c.set_params(&CompressorSettings {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_ms: 5.0,
            release_ms: 120.0,
            makeup_db: 0.0,
        });
        c
    }

    pub fn set_params(&mut self, p: &CompressorSettings) {
        self.enabled = p.enabled;
        self.threshold_db = p.threshold_db.clamp(-60.0, 0.0);
        self.ratio = p.ratio.clamp(1.0, 20.0);
        self.attack_coef = time_coef(p.attack_ms.clamp(0.1, 200.0));
        self.release_coef = time_coef(p.release_ms.clamp(5.0, 2000.0));
        self.makeup.set(db_to_lin(p.makeup_db.clamp(0.0, 24.0)));
        self.bypass_mix.set(if p.enabled { 1.0 } else { 0.0 });
    }

    /// Static gain computer: returns desired gain reduction in dB (>= 0).
    pub fn static_reduction_db(&self, level_db: f32) -> f32 {
        let over = level_db - self.threshold_db;
        let slope = 1.0 - 1.0 / self.ratio;
        if 2.0 * over < -KNEE_DB {
            0.0
        } else if 2.0 * over.abs() <= KNEE_DB {
            let x = over + KNEE_DB / 2.0;
            slope * x * x / (2.0 * KNEE_DB)
        } else {
            slope * over
        }
    }

    /// Current gain reduction in dB (for meters).
    pub fn reduction_db(&self) -> f32 {
        self.gr_db
    }

    /// Returns the max reduction since the previous call and resets it.
    pub fn take_max_reduction(&mut self) -> f32 {
        let v = self.max_gr_db;
        self.max_gr_db = 0.0;
        v
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for s in buf.iter_mut() {
            let mix = self.bypass_mix.next();
            let makeup = self.makeup.next();
            if mix == 0.0 {
                // Let the detector relax while bypassed.
                self.gr_db += (0.0 - self.gr_db) * self.release_coef;
                continue;
            }
            let level_db = lin_to_db(s.abs());
            let target = self.static_reduction_db(level_db);
            let coef = if target > self.gr_db { self.attack_coef } else { self.release_coef };
            self.gr_db += (target - self.gr_db) * coef;
            if self.gr_db > self.max_gr_db {
                self.max_gr_db = self.gr_db;
            }
            let wet = *s * db_to_lin(-self.gr_db) * makeup;
            *s += (wet - *s) * mix;
        }
    }
}

impl Default for Compressor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comp(ratio: f32) -> Compressor {
        let mut c = Compressor::new();
        c.set_params(&CompressorSettings {
            enabled: true,
            threshold_db: -20.0,
            ratio,
            attack_ms: 1.0,
            release_ms: 50.0,
            makeup_db: 0.0,
        });
        c
    }

    #[test]
    fn static_curve() {
        let c = comp(4.0);
        assert_eq!(c.static_reduction_db(-40.0), 0.0);
        // 20 dB over threshold at 4:1 -> 15 dB reduction.
        assert!((c.static_reduction_db(0.0) - 15.0).abs() < 1e-4);
        // Soft knee: some (but not full) reduction right at threshold.
        let at = c.static_reduction_db(-20.0);
        assert!(at > 0.0 && at < 1.0);
    }

    #[test]
    fn loud_signal_is_reduced() {
        let mut c = comp(4.0);
        let mut buf = vec![0.0f32; 48_000];
        for (i, s) in buf.iter_mut().enumerate() {
            *s = 1.0 * if (i / 24) % 2 == 0 { 1.0 } else { -1.0 }; // 0 dBFS square
        }
        for chunk in buf.chunks_mut(256) {
            c.process(chunk);
        }
        let tail = super::super::util::peak(&buf[40_000..]);
        // Expect about -15 dB (0.178); allow detector ripple.
        assert!(tail > 0.12 && tail < 0.25, "tail={tail}");
        assert!(c.take_max_reduction() > 10.0);
    }

    #[test]
    fn quiet_signal_untouched() {
        let mut c = comp(4.0);
        let mut buf: Vec<f32> = (0..9_600).map(|i| 0.01 * ((i as f32) * 0.03).sin()).collect();
        let reference = buf.clone();
        for chunk in buf.chunks_mut(256) {
            c.process(chunk);
        }
        for (a, b) in buf.iter().zip(reference.iter()).skip(4_800) {
            assert!((a - b).abs() < 1e-4);
        }
    }
}
