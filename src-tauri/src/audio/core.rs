//! `EngineCore`: everything that happens to samples, independent of PipeWire.
//!
//! The PipeWire layer (`pw_engine`) owns one `EngineCore` and calls:
//! * [`EngineCore::process_capture`] from the microphone stream callback,
//! * [`EngineCore::render`] from whichever stream is the current *clock*
//!   (virtual mic > monitor > capture), producing the virtual-mic mix and the
//!   monitor mix in one pass,
//! * [`EngineCore::pull_monitor`] from the monitor stream when it is not
//!   the clock.
//!
//! Signal flow:
//! ```text
//! mic ─► NoiseReduction ─► NoiseGate ─► Compressor ─► [mic FIFO] ─► mic fader ─┐
//!                                                                              ├─► output fader ─► limiter ─► virtual mic
//! soundboard voices ─────────────────────────────────────────► sb fader ──────┘
//!        └─► (monitor mix: optional mic + soundboard) ─► monitor fader ─► limiter ─► monitor sink
//! ```
//! The monitor path is a *separate* sum that is never fed back into the
//! virtual-mic path, so monitoring cannot leak into what other apps hear.
//!
//! Everything here is allocation-free after construction, except loading /
//! unloading sounds which happens from the control path, not from `render`.

use std::collections::HashMap;
use std::sync::Arc;

use crossbeam_channel::Sender;

use super::fifo::Fifo;
use super::telemetry::Telemetry;
use super::types::{
    CompressorParams, DenoiseParams, GateParams, MixerParams, MonitorParams, SoundHandle, VoiceState,
};
use super::voices::{VoiceBank, VoiceChange};
use crate::dsp::util::{peak, Smoothed};
use crate::dsp::{limiter, Compressor, Denoiser, NoiseGate};

/// Largest block processed in one go; bigger requests are split.
pub const MAX_FRAMES: usize = 8192;
const GAIN_SMOOTH_MS: f32 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CoreEvent {
    Voice(i64, Option<VoiceState>),
    /// A play request referenced a sound that is not loaded.
    MissingSound(i64),
    VoiceLimit(i64),
}

pub struct EngineCore {
    denoiser: Denoiser,
    gate: NoiseGate,
    compressor: Compressor,
    voices: VoiceBank,
    sounds: HashMap<i64, SoundHandle>,

    mic_fifo: Fifo,
    monitor_fifo: Fifo,

    mic_gain: Smoothed,
    sb_gain: Smoothed,
    out_gain: Smoothed,
    mon_gain: Smoothed,
    mon_mic: Smoothed,
    mon_sb: Smoothed,

    scratch_mono: Vec<f32>,
    scratch_mic: Vec<f32>,
    scratch_sb: Vec<f32>,
    out_buf: Vec<f32>,
    mon_buf: Vec<f32>,

    /// Whether the monitor stream exists and should be fed.
    monitor_active: bool,
    /// Whether a capture stream is running (otherwise an empty mic FIFO is
    /// expected and not counted as underrun).
    capture_active: bool,
    /// Requested quantum, used to bound the mic FIFO latency.
    quantum: usize,

    telemetry: Arc<Telemetry>,
    events: Sender<CoreEvent>,
}

impl EngineCore {
    pub fn new(telemetry: Arc<Telemetry>, events: Sender<CoreEvent>) -> Self {
        Self {
            denoiser: Denoiser::new(),
            gate: NoiseGate::new(),
            compressor: Compressor::new(),
            voices: VoiceBank::new(),
            sounds: HashMap::with_capacity(256),
            mic_fifo: Fifo::with_capacity(MAX_FRAMES * 4),
            monitor_fifo: Fifo::with_capacity(MAX_FRAMES * 2 * 4),
            mic_gain: Smoothed::new(1.0, GAIN_SMOOTH_MS),
            sb_gain: Smoothed::new(1.0, GAIN_SMOOTH_MS),
            out_gain: Smoothed::new(1.0, GAIN_SMOOTH_MS),
            mon_gain: Smoothed::new(1.0, GAIN_SMOOTH_MS),
            mon_mic: Smoothed::new(0.0, GAIN_SMOOTH_MS),
            mon_sb: Smoothed::new(1.0, GAIN_SMOOTH_MS),
            scratch_mono: vec![0.0; MAX_FRAMES],
            scratch_mic: vec![0.0; MAX_FRAMES],
            scratch_sb: vec![0.0; MAX_FRAMES * 2],
            out_buf: vec![0.0; MAX_FRAMES * 2],
            mon_buf: vec![0.0; MAX_FRAMES * 2],
            monitor_active: false,
            capture_active: false,
            quantum: 512,
            telemetry,
            events,
        }
    }

    // ---------------------------------------------------------------- control

    pub fn set_denoise(&mut self, p: &DenoiseParams) {
        self.denoiser.set_params(p.enabled, p.intensity);
    }

    pub fn set_gate(&mut self, p: &GateParams) {
        self.gate.set_params(&p.into());
    }

    pub fn set_compressor(&mut self, p: &CompressorParams) {
        self.compressor.set_params(&p.into());
    }

    pub fn set_mixer(&mut self, p: &MixerParams) {
        self.mic_gain.set(p.mic.effective_gain());
        self.sb_gain.set(p.soundboard.effective_gain());
        self.out_gain.set(p.output.effective_gain());
        self.mon_gain.set(p.monitor.effective_gain());
    }

    pub fn set_monitor(&mut self, p: &MonitorParams) {
        self.mon_mic.set(if p.include_mic { 1.0 } else { 0.0 });
        self.mon_sb.set(if p.include_soundboard { 1.0 } else { 0.0 });
    }

    pub fn set_monitor_active(&mut self, active: bool) {
        self.monitor_active = active;
        if !active {
            self.monitor_fifo.clear();
        }
    }

    pub fn set_capture_active(&mut self, active: bool) {
        self.capture_active = active;
        if !active {
            self.mic_fifo.clear();
        }
    }

    pub fn set_quantum(&mut self, frames: usize) {
        self.quantum = frames.clamp(32, MAX_FRAMES);
    }

    pub fn load_sound(&mut self, id: i64, data: SoundHandle) {
        self.voices.kill(id);
        self.sounds.insert(id, data);
    }

    pub fn unload_sound(&mut self, id: i64) {
        if self.voices.is_active(id) {
            let _ = self.events.try_send(CoreEvent::Voice(id, None));
        }
        self.voices.kill(id);
        self.sounds.remove(&id);
    }

    pub fn play(&mut self, id: i64, gain: f32, looped: bool) {
        let Some(data) = self.sounds.get(&id).cloned() else {
            let _ = self.events.try_send(CoreEvent::MissingSound(id));
            return;
        };
        if self.voices.play(id, data, gain.clamp(0.0, 2.0), looped) {
            let _ = self.events.try_send(CoreEvent::Voice(id, Some(VoiceState::Playing)));
        } else {
            let _ = self.events.try_send(CoreEvent::VoiceLimit(id));
        }
    }

    pub fn stop(&mut self, id: i64) {
        self.voices.stop(id);
    }

    pub fn stop_all(&mut self) {
        self.voices.stop_all();
    }

    pub fn toggle_pause(&mut self, id: i64) {
        if let Some(state) = self.voices.toggle_pause(id) {
            let _ = self.events.try_send(CoreEvent::Voice(id, Some(state)));
        }
    }

    pub fn set_voice_gain(&mut self, id: i64, gain: f32) {
        self.voices.set_gain(id, gain.clamp(0.0, 2.0));
    }

    pub fn set_voice_loop(&mut self, id: i64, looped: bool) {
        self.voices.set_looped(id, looped);
    }

    // ------------------------------------------------------------- processing

    /// Runs the microphone chain on a mono block and queues the result.
    pub fn process_capture(&mut self, input: &[f32]) {
        for chunk in input.chunks(MAX_FRAMES) {
            let buf = &mut self.scratch_mono[..chunk.len()];
            buf.copy_from_slice(chunk);
            self.telemetry.mic_raw_peak.max(peak(buf));

            self.denoiser.process(buf);
            self.gate.process(buf);
            self.compressor.process(buf);

            self.telemetry.mic_processed_peak.max(peak(buf));
            self.telemetry.denoise_vad.store(self.denoiser.vad());
            self.telemetry.gate_gain.store(self.gate.gain());
            self.telemetry.gate_envelope_db.store(self.gate.envelope_db());
            self.telemetry.comp_reduction_db.max(self.compressor.take_max_reduction());

            self.mic_fifo.push(buf);
        }
    }

    /// Produces `frames` frames of the virtual-mic mix and the monitor mix.
    /// Returns `(virtual_mic, monitor)`, both interleaved stereo.
    pub fn render(&mut self, frames: usize) -> (&[f32], &[f32]) {
        let frames = frames.min(MAX_FRAMES);
        self.telemetry.callbacks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        // --- microphone: take exactly `frames` samples, bounding latency.
        let max_backlog = frames + self.quantum * 2 + 960;
        if self.mic_fifo.len() > max_backlog {
            // Capture clock ran ahead (drift / first cycles): drop the excess.
            let excess = self.mic_fifo.len() - frames - self.quantum;
            self.mic_fifo.discard(excess);
        }
        let mic = &mut self.scratch_mic[..frames];
        let got = self.mic_fifo.pop_into(mic);
        if got < frames {
            mic[got..].fill(0.0);
            if self.capture_active && got > 0 {
                self.telemetry.underruns.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }

        // --- soundboard
        let sb = &mut self.scratch_sb[..frames * 2];
        sb.fill(0.0);
        let events = &self.events;
        self.voices.render(sb, |change| {
            let ev = match change {
                VoiceChange::Ended(id) => CoreEvent::Voice(id, None),
                VoiceChange::State(id, s) => CoreEvent::Voice(id, Some(s)),
            };
            let _ = events.try_send(ev);
        });

        // --- mix
        let out = &mut self.out_buf[..frames * 2];
        let mon = &mut self.mon_buf[..frames * 2];
        let (mut mic_pk, mut sb_l, mut sb_r) = (0.0f32, 0.0f32, 0.0f32);
        let (mut out_l, mut out_r, mut mon_l, mut mon_r) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut hits = 0u64;
        for f in 0..frames {
            let mg = self.mic_gain.next();
            let sg = self.sb_gain.next();
            let og = self.out_gain.next();
            let vg = self.mon_gain.next();
            let mm = self.mon_mic.next();
            let ms = self.mon_sb.next();

            let m = mic[f] * mg;
            let l = sb[2 * f] * sg;
            let r = sb[2 * f + 1] * sg;
            mic_pk = mic_pk.max(m.abs());
            sb_l = sb_l.max(l.abs());
            sb_r = sb_r.max(r.abs());

            let ol = (m + l) * og;
            let or = (m + r) * og;
            if ol.abs() > 0.85 || or.abs() > 0.85 {
                hits += 1;
            }
            out[2 * f] = limiter::soft_clip(ol);
            out[2 * f + 1] = limiter::soft_clip(or);
            out_l = out_l.max(out[2 * f].abs());
            out_r = out_r.max(out[2 * f + 1].abs());

            let ml = limiter::soft_clip((m * mm + l * ms) * vg);
            let mr = limiter::soft_clip((m * mm + r * ms) * vg);
            mon[2 * f] = ml;
            mon[2 * f + 1] = mr;
            mon_l = mon_l.max(ml.abs());
            mon_r = mon_r.max(mr.abs());
        }

        let t = &self.telemetry;
        t.mic_channel_peak_l.max(mic_pk);
        t.soundboard_peak_l.max(sb_l);
        t.soundboard_peak_r.max(sb_r);
        t.output_peak_l.max(out_l);
        t.output_peak_r.max(out_r);
        if self.monitor_active {
            t.monitor_peak_l.max(mon_l);
            t.monitor_peak_r.max(mon_r);
        }
        if hits > 0 {
            t.limiter_hits.fetch_add(hits, std::sync::atomic::Ordering::Relaxed);
        }

        (&self.out_buf[..frames * 2], &self.mon_buf[..frames * 2])
    }

    /// Queues the monitor mix produced by the last `render` (when the
    /// monitor stream is not the clock).
    pub fn queue_monitor(&mut self, frames: usize) {
        if self.monitor_active {
            let frames = frames.min(MAX_FRAMES);
            // Bound monitor latency the same way as the mic FIFO.
            let max_backlog = (frames + self.quantum * 2 + 960) * 2;
            if self.monitor_fifo.len() > max_backlog {
                let excess = self.monitor_fifo.len() - (frames + self.quantum) * 2;
                self.monitor_fifo.discard(excess);
            }
            let (_, mon) = (&self.out_buf, &self.mon_buf[..frames * 2]);
            self.monitor_fifo.push(mon);
        }
    }

    /// Fills `out` (interleaved stereo) from the monitor FIFO.
    pub fn pull_monitor(&mut self, out: &mut [f32]) {
        let got = self.monitor_fifo.pop_into(out);
        out[got..].fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::types::{ChannelParams, SoundData};

    fn core() -> (EngineCore, crossbeam_channel::Receiver<CoreEvent>) {
        let (tx, rx) = crossbeam_channel::bounded(64);
        let mut c = EngineCore::new(Arc::new(Telemetry::default()), tx);
        // Neutral processing for deterministic tests.
        c.set_denoise(&DenoiseParams { enabled: false, intensity: 0.0 });
        c.set_gate(&GateParams { enabled: false, ..Default::default() });
        c.set_compressor(&CompressorParams { enabled: false, ..Default::default() });
        c.set_capture_active(true);
        (c, rx)
    }

    #[test]
    fn mic_reaches_output() {
        let (mut c, _rx) = core();
        let input: Vec<f32> = (0..4800).map(|i| 0.3 * ((i as f32) * 0.02).sin()).collect();
        let mut max_out = 0.0f32;
        for block in input.chunks(480) {
            c.process_capture(block);
            let (out, _) = c.render(480);
            max_out = max_out.max(peak(out));
        }
        assert!(max_out > 0.25, "max_out={max_out}");
    }

    #[test]
    fn soundboard_and_mic_are_mixed_and_mutable() {
        let (mut c, rx) = core();
        c.load_sound(7, Arc::new(SoundData { samples: vec![0.2; 48_000 * 2] }));
        c.play(7, 1.0, false);
        assert_eq!(rx.try_recv().unwrap(), CoreEvent::Voice(7, Some(VoiceState::Playing)));
        let mut mixer = MixerParams::default();
        c.set_mixer(&mixer);
        let mic = vec![0.1f32; 480];
        let mut last = 0.0;
        for _ in 0..20 {
            c.process_capture(&mic);
            let (out, _) = c.render(480);
            last = out[2 * 400];
        }
        assert!((last - 0.3).abs() < 0.01, "last={last}");

        // Mute the soundboard channel: only the mic remains.
        mixer.soundboard = ChannelParams { volume: 1.0, muted: true };
        c.set_mixer(&mixer);
        for _ in 0..20 {
            c.process_capture(&mic);
            let (out, _) = c.render(480);
            last = out[2 * 400];
        }
        assert!((last - 0.1).abs() < 0.01, "last={last}");
    }

    #[test]
    fn monitor_never_affects_virtual_output() {
        let (mut c, _rx) = core();
        c.set_monitor_active(true);
        let mic = vec![0.1f32; 480];
        let mut mixer = MixerParams::default();
        c.set_mixer(&mixer);
        // Warm up past the fixed 10 ms denoiser latency.
        for _ in 0..4 {
            c.process_capture(&mic);
            c.render(480);
        }
        c.process_capture(&mic);
        let reference = c.render(480).0.to_vec();
        mixer.monitor = ChannelParams { volume: 0.0, muted: true };
        c.set_mixer(&mixer);
        c.set_monitor(&MonitorParams { include_mic: true, ..Default::default() });
        for _ in 0..10 {
            c.process_capture(&mic);
            c.render(480);
        }
        c.process_capture(&mic);
        let after = c.render(480).0.to_vec();
        assert!((after[800] - reference[800]).abs() < 1e-3);
    }

    #[test]
    fn missing_sound_reports_event() {
        let (mut c, rx) = core();
        c.play(99, 1.0, false);
        assert_eq!(rx.try_recv().unwrap(), CoreEvent::MissingSound(99));
    }

    #[test]
    fn output_never_clips() {
        let (mut c, _rx) = core();
        for id in 0..8 {
            c.load_sound(id, Arc::new(SoundData { samples: vec![0.9; 48_000 * 2] }));
            c.play(id, 1.5, false);
        }
        c.set_mixer(&MixerParams {
            soundboard: ChannelParams { volume: 1.5, muted: false },
            output: ChannelParams { volume: 1.5, muted: false },
            ..Default::default()
        });
        for _ in 0..50 {
            let (out, _) = c.render(512);
            assert!(out.iter().all(|s| s.abs() <= 1.0));
        }
    }
}
