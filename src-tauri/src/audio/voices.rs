//! Soundboard voices: polyphonic playback of decoded sounds with
//! click-free start / stop / pause using short linear fades.

use super::types::{SoundHandle, VoiceState};
use crate::dsp::util::Smoothed;
use crate::dsp::SAMPLE_RATE;

pub const MAX_VOICES: usize = 32;
const FADE_IN_MS: f32 = 3.0;
const FADE_OUT_MS: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    /// Fading out, then becomes paused.
    Pausing,
    Paused,
    /// Fading out, then removed.
    Stopping,
}

pub struct Voice {
    pub sound_id: i64,
    data: SoundHandle,
    pos: usize,
    gain: Smoothed,
    looped: bool,
    phase: Phase,
    fade: f32,
}

/// Notification produced by the voice bank, forwarded to the UI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VoiceChange {
    State(i64, VoiceState),
    Ended(i64),
}

pub struct VoiceBank {
    voices: Vec<Voice>,
    fade_in_step: f32,
    fade_out_step: f32,
}

impl VoiceBank {
    pub fn new() -> Self {
        Self {
            voices: Vec::with_capacity(MAX_VOICES),
            fade_in_step: 1.0 / (FADE_IN_MS * 0.001 * SAMPLE_RATE),
            fade_out_step: 1.0 / (FADE_OUT_MS * 0.001 * SAMPLE_RATE),
        }
    }

    pub fn active_count(&self) -> usize {
        self.voices.len()
    }

    pub fn is_active(&self, sound_id: i64) -> bool {
        self.voices.iter().any(|v| v.sound_id == sound_id && v.phase != Phase::Stopping)
    }

    /// Starts a sound from the beginning. A voice of the same sound that is
    /// already active is faded out (retrigger). Returns `false` when the voice
    /// limit is reached.
    pub fn play(&mut self, sound_id: i64, data: SoundHandle, gain: f32, looped: bool) -> bool {
        for v in self.voices.iter_mut().filter(|v| v.sound_id == sound_id) {
            v.phase = Phase::Stopping;
        }
        if self.voices.len() >= MAX_VOICES {
            // Steal the oldest stopping voice if any, otherwise refuse.
            if let Some(idx) = self.voices.iter().position(|v| v.phase == Phase::Stopping) {
                self.voices.remove(idx);
            } else {
                return false;
            }
        }
        self.voices.push(Voice {
            sound_id,
            data,
            pos: 0,
            gain: Smoothed::new(gain, 15.0),
            looped,
            phase: Phase::Playing,
            fade: 0.0,
        });
        true
    }

    pub fn stop(&mut self, sound_id: i64) {
        for v in self.voices.iter_mut().filter(|v| v.sound_id == sound_id) {
            v.phase = Phase::Stopping;
        }
    }

    pub fn stop_all(&mut self) {
        for v in self.voices.iter_mut() {
            v.phase = Phase::Stopping;
        }
    }

    /// Toggles pause; returns the new state if the sound has a voice.
    pub fn toggle_pause(&mut self, sound_id: i64) -> Option<VoiceState> {
        let mut result = None;
        for v in self.voices.iter_mut().filter(|v| v.sound_id == sound_id) {
            match v.phase {
                Phase::Playing => {
                    v.phase = Phase::Pausing;
                    result = Some(VoiceState::Paused);
                }
                Phase::Paused | Phase::Pausing => {
                    v.phase = Phase::Playing;
                    result = Some(VoiceState::Playing);
                }
                Phase::Stopping => {}
            }
        }
        result
    }

    pub fn set_gain(&mut self, sound_id: i64, gain: f32) {
        for v in self.voices.iter_mut().filter(|v| v.sound_id == sound_id) {
            v.gain.set(gain);
        }
    }

    pub fn set_looped(&mut self, sound_id: i64, looped: bool) {
        for v in self.voices.iter_mut().filter(|v| v.sound_id == sound_id) {
            v.looped = looped;
        }
    }

    /// Removes every voice of a sound immediately (used when unloading).
    pub fn kill(&mut self, sound_id: i64) {
        self.voices.retain(|v| v.sound_id != sound_id);
    }

    /// Mixes all voices into `out` (interleaved stereo, *added*).
    /// `notify` receives voices that finished during this block.
    pub fn render(&mut self, out: &mut [f32], mut notify: impl FnMut(VoiceChange)) {
        let frames = out.len() / 2;
        let fade_in = self.fade_in_step;
        let fade_out = self.fade_out_step;
        let mut i = 0;
        while i < self.voices.len() {
            let v = &mut self.voices[i];
            let total = v.data.frames();
            let samples = &v.data.samples;
            let mut finished = false;
            if v.phase != Phase::Paused {
                for f in 0..frames {
                    if v.pos >= total {
                        if v.looped && total > 0 {
                            v.pos = 0;
                        } else {
                            finished = true;
                            break;
                        }
                    }
                    match v.phase {
                        Phase::Playing => v.fade = (v.fade + fade_in).min(1.0),
                        Phase::Pausing | Phase::Stopping => {
                            v.fade -= fade_out;
                            if v.fade <= 0.0 {
                                v.fade = 0.0;
                                if v.phase == Phase::Stopping {
                                    finished = true;
                                } else {
                                    v.phase = Phase::Paused;
                                }
                                break;
                            }
                        }
                        Phase::Paused => break,
                    }
                    let g = v.gain.next() * v.fade;
                    out[2 * f] += samples[2 * v.pos] * g;
                    out[2 * f + 1] += samples[2 * v.pos + 1] * g;
                    v.pos += 1;
                }
            }
            if finished {
                let id = v.sound_id;
                self.voices.swap_remove(i);
                if !self.voices.iter().any(|o| o.sound_id == id) {
                    notify(VoiceChange::Ended(id));
                }
            } else {
                i += 1;
            }
        }
    }
}

impl Default for VoiceBank {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::types::SoundData;
    use std::sync::Arc;

    fn sound(frames: usize, value: f32) -> SoundHandle {
        Arc::new(SoundData { samples: vec![value; frames * 2] })
    }

    #[test]
    fn plays_to_end_and_notifies() {
        let mut bank = VoiceBank::new();
        bank.play(1, sound(1000, 0.5), 1.0, false);
        let mut out = vec![0.0; 2 * 2048];
        let mut ended = vec![];
        bank.render(&mut out, |c| ended.push(c));
        assert_eq!(ended, vec![VoiceChange::Ended(1)]);
        assert_eq!(bank.active_count(), 0);
        // After the fade-in the signal reaches full level.
        assert!((out[2 * 500] - 0.5).abs() < 1e-3);
        assert_eq!(out[2 * 1500], 0.0);
    }

    #[test]
    fn simultaneous_voices_sum() {
        let mut bank = VoiceBank::new();
        bank.play(1, sound(48_000, 0.25), 1.0, false);
        bank.play(2, sound(48_000, 0.25), 1.0, false);
        let mut out = vec![0.0; 2 * 1024];
        bank.render(&mut out, |_| {});
        assert!((out[2 * 1000] - 0.5).abs() < 1e-3);
        assert_eq!(bank.active_count(), 2);
    }

    #[test]
    fn loop_keeps_playing() {
        let mut bank = VoiceBank::new();
        bank.play(1, sound(100, 0.5), 1.0, true);
        let mut out = vec![0.0; 2 * 4096];
        let mut ended = 0;
        bank.render(&mut out, |_| ended += 1);
        assert_eq!(ended, 0);
        assert!(out[2 * 4000].abs() > 0.4);
    }

    #[test]
    fn stop_fades_out_without_click() {
        let mut bank = VoiceBank::new();
        bank.play(1, sound(48_000, 1.0), 1.0, false);
        let mut out = vec![0.0; 2 * 512];
        bank.render(&mut out, |_| {});
        bank.stop(1);
        let mut out = vec![0.0; 2 * 2048];
        let mut ended = vec![];
        bank.render(&mut out, |c| ended.push(c));
        assert_eq!(ended, vec![VoiceChange::Ended(1)]);
        // Monotonic decrease (no step).
        for f in 1..600 {
            assert!(out[2 * f] <= out[2 * (f - 1)] + 1e-6);
        }
    }

    #[test]
    fn pause_and_resume() {
        let mut bank = VoiceBank::new();
        bank.play(1, sound(48_000, 1.0), 1.0, false);
        let mut out = vec![0.0; 2 * 512];
        bank.render(&mut out, |_| {});
        assert_eq!(bank.toggle_pause(1), Some(VoiceState::Paused));
        let mut out = vec![0.0; 2 * 2048];
        bank.render(&mut out, |_| {});
        assert_eq!(out[2 * 2000], 0.0);
        assert_eq!(bank.active_count(), 1);
        assert_eq!(bank.toggle_pause(1), Some(VoiceState::Playing));
        let mut out = vec![0.0; 2 * 1024];
        bank.render(&mut out, |_| {});
        assert!(out[2 * 1000] > 0.9);
    }
}
