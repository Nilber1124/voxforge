//! Lock-free meters written by the audio callbacks and read by the UI poller.
//!
//! The audio side only performs relaxed atomic stores of `f32` bit patterns,
//! so it can never block on the UI. Peak values are "max-hold until read":
//! the reader swaps them back to 0, giving it the true peak of the whole
//! interval between two reads instead of a random block.

use serde::Serialize;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    #[inline]
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed);
    }
    #[inline]
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    /// Raise to `v` if larger (peak hold).
    #[inline]
    pub fn max(&self, v: f32) {
        let mut cur = self.0.load(Ordering::Relaxed);
        while v > f32::from_bits(cur) {
            match self.0.compare_exchange_weak(cur, v.to_bits(), Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(c) => cur = c,
            }
        }
    }
    #[inline]
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Ordering::Relaxed))
    }
}

#[derive(Default)]
pub struct Telemetry {
    /// Raw microphone peak before any processing.
    pub mic_raw_peak: AtomicF32,
    /// Microphone peak after the DSP chain (before the mixer fader).
    pub mic_processed_peak: AtomicF32,
    pub mic_channel_peak_l: AtomicF32,
    pub soundboard_peak_l: AtomicF32,
    pub soundboard_peak_r: AtomicF32,
    pub output_peak_l: AtomicF32,
    pub output_peak_r: AtomicF32,
    pub monitor_peak_l: AtomicF32,
    pub monitor_peak_r: AtomicF32,
    pub gate_gain: AtomicF32,
    pub gate_envelope_db: AtomicF32,
    pub comp_reduction_db: AtomicF32,
    pub denoise_vad: AtomicF32,
    /// Samples where the output limiter engaged (|x| > knee).
    pub limiter_hits: AtomicU64,
    /// Callbacks where the mic FIFO ran dry (clock drift / xrun indicator).
    pub underruns: AtomicU64,
    pub callbacks: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterSnapshot {
    pub mic_raw: f32,
    pub mic_processed: f32,
    pub mic_channel: f32,
    pub soundboard: [f32; 2],
    pub output: [f32; 2],
    pub monitor: [f32; 2],
    pub gate_gain: f32,
    pub gate_envelope_db: f32,
    pub comp_reduction_db: f32,
    pub voice_activity: f32,
    pub limiter_hits: u64,
    pub underruns: u64,
    pub callbacks: u64,
}

impl Telemetry {
    pub fn snapshot(&self) -> MeterSnapshot {
        MeterSnapshot {
            mic_raw: self.mic_raw_peak.take(),
            mic_processed: self.mic_processed_peak.take(),
            mic_channel: self.mic_channel_peak_l.take(),
            soundboard: [self.soundboard_peak_l.take(), self.soundboard_peak_r.take()],
            output: [self.output_peak_l.take(), self.output_peak_r.take()],
            monitor: [self.monitor_peak_l.take(), self.monitor_peak_r.take()],
            gate_gain: self.gate_gain.load(),
            gate_envelope_db: self.gate_envelope_db.load(),
            comp_reduction_db: self.comp_reduction_db.take(),
            voice_activity: self.denoise_vad.load(),
            limiter_hits: self.limiter_hits.load(Ordering::Relaxed),
            underruns: self.underruns.load(Ordering::Relaxed),
            callbacks: self.callbacks.load(Ordering::Relaxed),
        }
    }
}
