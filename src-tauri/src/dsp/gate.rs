//! Noise gate with attack / hold / release and hysteresis.
//!
//! Detection uses a fast peak envelope. The gate opens when the envelope
//! rises above `threshold`, stays open for `hold` ms after the signal falls
//! below `threshold - HYSTERESIS_DB`, then fades out over `release` ms.
//! Opening ramps in over `attack` ms. When closed the signal is attenuated
//! by `RANGE_DB` (not hard-muted, which sounds unnatural).

use super::util::{db_to_lin, lin_to_db, time_coef};
use super::SAMPLE_RATE;

const HYSTERESIS_DB: f32 = 4.0;
const RANGE_DB: f32 = -80.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateSettings {
    pub enabled: bool,
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

pub struct NoiseGate {
    enabled: bool,
    open_threshold: f32,
    close_threshold: f32,
    attack_step: f32,
    release_step: f32,
    hold_samples: u32,
    env: f32,
    env_release: f32,
    hold_counter: u32,
    is_open: bool,
    gain: f32,
    floor: f32,
    /// Bypass crossfade: 1.0 = gate fully active, 0.0 = bypassed.
    active_mix: f32,
}

impl NoiseGate {
    pub fn new() -> Self {
        let mut g = Self {
            enabled: false,
            open_threshold: 0.0,
            close_threshold: 0.0,
            attack_step: 0.0,
            release_step: 0.0,
            hold_samples: 0,
            env: 0.0,
            env_release: time_coef(20.0),
            hold_counter: 0,
            is_open: false,
            gain: 1.0,
            floor: db_to_lin(RANGE_DB),
            active_mix: 0.0,
        };
        g.set_params(&GateSettings {
            enabled: false,
            threshold_db: -45.0,
            attack_ms: 2.0,
            hold_ms: 150.0,
            release_ms: 120.0,
        });
        g
    }

    pub fn set_params(&mut self, p: &GateSettings) {
        self.enabled = p.enabled;
        let thr = p.threshold_db.clamp(-90.0, 0.0);
        self.open_threshold = db_to_lin(thr);
        self.close_threshold = db_to_lin(thr - HYSTERESIS_DB);
        // Linear ramps across the full gain range for predictable timing.
        self.attack_step = 1.0 / (p.attack_ms.clamp(0.1, 500.0) * 0.001 * SAMPLE_RATE);
        self.release_step = 1.0 / (p.release_ms.clamp(1.0, 5000.0) * 0.001 * SAMPLE_RATE);
        self.hold_samples = (p.hold_ms.clamp(0.0, 5000.0) * 0.001 * SAMPLE_RATE) as u32;
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Current gate gain (0..1) for visualisation, 1.0 when bypassed.
    pub fn gain(&self) -> f32 {
        1.0 + (self.gain - 1.0) * self.active_mix
    }

    pub fn envelope_db(&self) -> f32 {
        lin_to_db(self.env)
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        let mix_target = if self.enabled { 1.0 } else { 0.0 };
        // ~10 ms crossfade when toggling.
        let mix_step = 1.0 / (0.010 * SAMPLE_RATE);
        for s in buf.iter_mut() {
            let x = s.abs();
            // Instant attack, smooth release envelope.
            if x > self.env {
                self.env = x;
            } else {
                self.env += (x - self.env) * self.env_release;
            }

            if self.env >= self.open_threshold {
                self.is_open = true;
                self.hold_counter = self.hold_samples;
            } else if self.env < self.close_threshold {
                if self.hold_counter > 0 {
                    self.hold_counter -= 1;
                } else {
                    self.is_open = false;
                }
            }

            if self.is_open {
                self.gain = (self.gain + self.attack_step).min(1.0);
            } else {
                // Release follows a linear ramp in the linear domain, then
                // settles at the floor.
                self.gain = (self.gain - self.release_step).max(self.floor);
            }

            if self.active_mix < mix_target {
                self.active_mix = (self.active_mix + mix_step).min(1.0);
            } else if self.active_mix > mix_target {
                self.active_mix = (self.active_mix - mix_step).max(0.0);
            }
            let g = 1.0 + (self.gain - 1.0) * self.active_mix;
            *s *= g;
        }
    }
}

impl Default for NoiseGate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> GateSettings {
        GateSettings { enabled: true, threshold_db: -30.0, attack_ms: 1.0, hold_ms: 10.0, release_ms: 20.0 }
    }

    fn run_for(g: &mut NoiseGate, amp: f32, n: usize) -> Vec<f32> {
        let mut buf: Vec<f32> = (0..n).map(|i| amp * ((i as f32) * 0.05).sin()).collect();
        // Process in small blocks like the real engine.
        for chunk in buf.chunks_mut(128) {
            g.process(chunk);
        }
        buf
    }

    #[test]
    fn quiet_signal_is_attenuated() {
        let mut g = NoiseGate::new();
        g.set_params(&settings());
        let out = run_for(&mut g, 0.003, 48_000); // ~ -50 dB
        let tail_peak = super::super::util::peak(&out[24_000..]);
        assert!(tail_peak < 0.003 * 0.01, "tail_peak={tail_peak}");
        assert!(!g.is_open());
    }

    #[test]
    fn loud_signal_passes() {
        let mut g = NoiseGate::new();
        g.set_params(&settings());
        let out = run_for(&mut g, 0.5, 48_000);
        let tail_peak = super::super::util::peak(&out[24_000..]);
        assert!(tail_peak > 0.49, "tail_peak={tail_peak}");
        assert!(g.is_open());
    }

    #[test]
    fn disabled_is_transparent() {
        let mut g = NoiseGate::new();
        let mut p = settings();
        p.enabled = false;
        g.set_params(&p);
        let out = run_for(&mut g, 0.003, 4_800);
        let reference: Vec<f32> = (0..4_800).map(|i| 0.003 * ((i as f32) * 0.05).sin()).collect();
        assert_eq!(out, reference);
    }

    #[test]
    fn closes_after_hold_and_release() {
        let mut g = NoiseGate::new();
        g.set_params(&settings());
        run_for(&mut g, 0.5, 4_800);
        assert!(g.is_open());
        run_for(&mut g, 0.0, 48_000);
        assert!(!g.is_open());
        assert!(g.gain() < 0.001);
    }
}
