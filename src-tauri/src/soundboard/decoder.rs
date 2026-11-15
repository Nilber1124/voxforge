//! Audio file validation and decoding (MP3, WAV, OGG/Vorbis, FLAC) to the
//! engine format: interleaved stereo f32 at 48 kHz.
//!
//! Runs on a worker thread, never on the audio thread.

use std::fs::File;
use std::path::Path;

use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::audio::types::SoundData;
use crate::error::AppError;

pub const SUPPORTED_EXTENSIONS: [&str; 5] = ["mp3", "wav", "ogg", "flac", "oga"];
pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_DURATION_SECS: f64 = 15.0 * 60.0;
const TARGET_RATE: u32 = 48_000;

pub struct Decoded {
    pub data: SoundData,
    pub duration_ms: u64,
}

pub fn validate_path(path: &Path) -> Result<(), AppError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::invalid(format!(
            "Formato no soportado (.{ext}). Usa MP3, WAV, OGG o FLAC."
        )));
    }
    let meta = std::fs::metadata(path)
        .map_err(|e| AppError::invalid(format!("No se puede leer el archivo: {e}")))?;
    if !meta.is_file() {
        return Err(AppError::invalid("La ruta no es un archivo."));
    }
    if meta.len() == 0 {
        return Err(AppError::invalid("El archivo está vacío."));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(AppError::invalid("El archivo supera el límite de 100 MB."));
    }
    Ok(())
}

pub fn decode_file(path: &Path) -> Result<Decoded, AppError> {
    validate_path(path)?;
    let file = File::open(path).map_err(|e| AppError::invalid(format!("No se puede abrir: {e}")))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| AppError::invalid("El archivo no es un audio válido o está dañado."))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| AppError::invalid("El archivo no contiene pistas de audio."))?;
    let track_id = track.id;
    let source_rate = track.codec_params.sample_rate.unwrap_or(TARGET_RATE);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| AppError::invalid("Códec de audio no soportado."))?;

    let max_frames = (MAX_DURATION_SECS * source_rate as f64) as usize;
    let mut left: Vec<f32> = Vec::new();
    let mut right: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => {
                if left.is_empty() {
                    return Err(AppError::invalid(format!("Error al leer el audio: {e}")));
                }
                break;
            }
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) => continue, // skip corrupt frame
            Err(e) => return Err(AppError::invalid(format!("Error al decodificar: {e}"))),
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() * channels {
            *buf = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks_exact(channels) {
            let (l, r) = if channels == 1 { (frame[0], frame[0]) } else { (frame[0], frame[1]) };
            left.push(l);
            right.push(r);
        }
        if left.len() > max_frames {
            return Err(AppError::invalid("El sonido supera la duración máxima de 15 minutos."));
        }
    }

    if left.is_empty() {
        return Err(AppError::invalid("El archivo no contiene muestras de audio."));
    }

    let (left, right) = if source_rate != TARGET_RATE {
        (resample(&left, source_rate)?, resample(&right, source_rate)?)
    } else {
        (left, right)
    };

    let frames = left.len();
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        samples.push(sanitize(left[i]));
        samples.push(sanitize(right[i]));
    }
    Ok(Decoded {
        duration_ms: (frames as u64 * 1000) / TARGET_RATE as u64,
        data: SoundData { samples },
    })
}

#[inline]
fn sanitize(s: f32) -> f32 {
    if s.is_finite() {
        s.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn resample(input: &[f32], from_rate: u32) -> Result<Vec<f32>, AppError> {
    const CHUNK: usize = 1024;
    let mut resampler = FftFixedIn::<f32>::new(from_rate as usize, TARGET_RATE as usize, CHUNK, 2, 1)
        .map_err(|e| AppError::internal(format!("resampler: {e}")))?;
    let delay = resampler.output_delay();
    let expected = (input.len() as f64 * TARGET_RATE as f64 / from_rate as f64).round() as usize;
    let mut out = Vec::with_capacity(expected + CHUNK * 4);
    let mut pos = 0;
    let mut block = vec![0.0f32; CHUNK];
    while pos < input.len() + CHUNK * 2 {
        for (i, slot) in block.iter_mut().enumerate() {
            *slot = input.get(pos + i).copied().unwrap_or(0.0);
        }
        let res = resampler
            .process(&[&block[..]], None)
            .map_err(|e| AppError::internal(format!("resample: {e}")))?;
        out.extend_from_slice(&res[0]);
        pos += CHUNK;
        if out.len() >= expected + delay {
            break;
        }
    }
    let end = (delay + expected).min(out.len());
    Ok(out[delay.min(end)..end].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_wav(path: &Path, rate: u32, channels: u16, frames: usize) {
        let mut f = File::create(path).unwrap();
        let data_len = (frames * channels as usize * 2) as u32;
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_len).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&channels.to_le_bytes()).unwrap();
        f.write_all(&rate.to_le_bytes()).unwrap();
        f.write_all(&(rate * channels as u32 * 2).to_le_bytes()).unwrap();
        f.write_all(&(channels * 2).to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_len.to_le_bytes()).unwrap();
        for i in 0..frames {
            let v = ((i as f32 * 0.05).sin() * 16000.0) as i16;
            for _ in 0..channels {
                f.write_all(&v.to_le_bytes()).unwrap();
            }
        }
    }

    #[test]
    fn decodes_and_resamples_wav() {
        let dir = std::env::temp_dir().join(format!("vf-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        write_wav(&p, 44_100, 1, 44_100);
        let d = decode_file(&p).unwrap();
        // 1 s of audio at 48 kHz, stereo.
        assert!((d.data.frames() as i64 - 48_000).abs() < 10, "frames={}", d.data.frames());
        assert!((d.duration_ms as i64 - 1000).abs() <= 1);
        let pk = d.data.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(pk > 0.4 && pk <= 1.0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_bad_files() {
        let dir = std::env::temp_dir().join(format!("vf-test-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let txt = dir.join("x.txt");
        std::fs::write(&txt, "hola").unwrap();
        assert!(decode_file(&txt).is_err());
        let fake = dir.join("fake.mp3");
        std::fs::write(&fake, vec![0u8; 4096]).unwrap();
        assert!(decode_file(&fake).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
