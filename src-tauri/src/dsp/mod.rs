//! Native DSP processors for the microphone chain.
//!
//! Every processor in this module:
//! * works on mono `f32` samples at [`SAMPLE_RATE`],
//! * allocates only in its constructor (never in `process`),
//! * accepts parameter changes at any time and smooths them internally so a
//!   change never produces clicks.
//!
//! Signal order (fixed by product requirements):
//! `mic -> NoiseReduction -> NoiseGate -> Compressor -> mixer`.

pub mod compressor;
pub mod denoise;
pub mod gate;
pub mod limiter;
pub mod util;

pub use compressor::Compressor;
pub use denoise::Denoiser;
pub use gate::NoiseGate;

/// Internal processing rate. RNNoise is trained for 48 kHz, so the whole
/// engine runs at this rate and PipeWire's adapters convert device formats.
pub const SAMPLE_RATE: f32 = 48_000.0;
