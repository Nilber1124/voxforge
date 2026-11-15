//! Noise reduction based on RNNoise (via the pure-Rust `nnnoiseless` port).
//!
//! RNNoise works on fixed 480-sample frames (10 ms at 48 kHz) and expects
//! samples in the i16 range. This wrapper:
//! * re-frames arbitrary block sizes into 480-sample frames with two FIFOs,
//!   adding a constant 10 ms of latency (always, even when bypassed, so that
//!   toggling the processor never causes a discontinuity);
//! * blends the dry (delayed) and denoised signal with a smoothed
//!   `intensity` (0 = bypass, 1 = full suppression);
//! * skips the neural network entirely while fully bypassed to save CPU.

use nnnoiseless::DenoiseState;

use super::util::Smoothed;

const FRAME: usize = DenoiseState::FRAME_SIZE; // 480
const I16_SCALE: f32 = 32_767.0;

pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    enabled: bool,
    mix: Smoothed,
    in_frame: [f32; FRAME],
    in_fill: usize,
    scaled_in: [f32; FRAME],
    scaled_out: [f32; FRAME],
    /// Output frame being drained (already blended).
    out_frame: [f32; FRAME],
    out_pos: usize,
    /// Voice activity probability reported by the last frame (0..1).
    vad: f32,
    network_warm: bool,
}

impl Denoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            enabled: false,
            mix: Smoothed::new(0.0, 30.0),
            in_frame: [0.0; FRAME],
            in_fill: 0,
            scaled_in: [0.0; FRAME],
            scaled_out: [0.0; FRAME],
            out_frame: [0.0; FRAME],
            out_pos: 0,
            vad: 0.0,
            network_warm: false,
        }
    }

    /// `intensity` in 0..=1.
    pub fn set_params(&mut self, enabled: bool, intensity: f32) {
        self.enabled = enabled;
        let target = if enabled { intensity.clamp(0.0, 1.0) } else { 0.0 };
        self.mix.set(target);
    }

    pub fn vad(&self) -> f32 {
        self.vad
    }

    /// Processes `buf` in place.
    pub fn process(&mut self, buf: &mut [f32]) {
        for sample in buf.iter_mut() {
            self.in_frame[self.in_fill] = *sample;
            self.in_fill += 1;
            if self.in_fill == FRAME {
                self.process_frame();
                self.in_fill = 0;
                self.out_pos = 0;
            }
            // Emit from the previous fully processed frame (constant FRAME delay).
            *sample = self.out_frame[self.out_pos.min(FRAME - 1)];
            self.out_pos += 1;
        }
    }

    fn process_frame(&mut self) {
        let mix_target_zero = self.mix.target() == 0.0 && self.mix.is_settled();
        if mix_target_zero {
            // Fully bypassed: no neural network work, just the delayed dry signal.
            self.out_frame.copy_from_slice(&self.in_frame);
            self.network_warm = false;
            self.vad = 0.0;
            return;
        }

        for (dst, src) in self.scaled_in.iter_mut().zip(self.in_frame.iter()) {
            *dst = (src * I16_SCALE).clamp(-I16_SCALE, I16_SCALE);
        }
        self.vad = self.state.process_frame(&mut self.scaled_out, &self.scaled_in);
        // RNNoise's first frame after (re)start contains fade-in artifacts.
        if !self.network_warm {
            self.network_warm = true;
            self.out_frame.copy_from_slice(&self.in_frame);
            return;
        }
        for i in 0..FRAME {
            let wet = self.scaled_out[i] / I16_SCALE;
            let dry = self.in_frame[i];
            let m = self.mix.next();
            self.out_frame[i] = dry + (wet - dry) * m;
        }
    }
}

impl Default for Denoiser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise generator (xorshift).
    struct Noise(u32);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
        }
    }

    #[test]
    fn bypass_is_pure_delay() {
        let mut d = Denoiser::new();
        let mut buf: Vec<f32> = (0..FRAME * 4).map(|i| (i as f32 * 0.01).sin()).collect();
        let orig = buf.clone();
        d.process(&mut buf);
        // Constant latency of FRAME - 1 samples (~10 ms).
        for i in FRAME..FRAME * 4 {
            assert!((buf[i] - orig[i - (FRAME - 1)]).abs() < 1e-6);
        }
    }

    /// Fan / room-like background noise (low-passed noise). RNNoise is
    /// trained on real-world noise; it barely touches synthetic *white*
    /// noise, which is expected and documented.
    #[test]
    fn reduces_background_noise() {
        let mut d = Denoiser::new();
        d.set_params(true, 1.0);
        let mut n = Noise(42);
        let len = 48_000 * 3;
        let mut acc = 0.0f32;
        let mut buf: Vec<f32> = (0..len)
            .map(|_| {
                acc = acc * 0.98 + n.next() * 0.02;
                acc * 0.5
            })
            .collect();
        let in_energy: f32 = buf[len / 2..].iter().map(|s| s * s).sum();
        d.process(&mut buf);
        let out_energy: f32 = buf[len / 2..].iter().map(|s| s * s).sum();
        let reduction_db = 10.0 * (in_energy / out_energy).log10();
        assert!(reduction_db > 20.0, "reduction_db={reduction_db}");
    }

    #[test]
    fn intensity_blends_dry_and_wet() {
        let make = || {
            let mut n = Noise(7);
            let mut acc = 0.0f32;
            (0..48_000 * 2)
                .map(|_| {
                    acc = acc * 0.98 + n.next() * 0.02;
                    acc * 0.5
                })
                .collect::<Vec<f32>>()
        };
        let energy = |intensity: f32| {
            let mut d = Denoiser::new();
            d.set_params(true, intensity);
            let mut buf = make();
            d.process(&mut buf);
            buf[48_000..].iter().map(|s| s * s).sum::<f32>()
        };
        let half = energy(0.5);
        let full = energy(1.0);
        assert!(half > full * 4.0, "half={half} full={full}");
    }
}
