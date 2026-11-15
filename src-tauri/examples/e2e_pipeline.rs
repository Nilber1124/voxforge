//! End-to-end test of the real audio pipeline through PipeWire.
//!
//! 1. Creates a temporary test source with `pw-loopback`
//!    (`voxforge_test.sink` -> `voxforge_test.src`), used as "microphone".
//! 2. Starts the real VOXFORGE engine capturing from that source.
//! 3. Plays known signals into the test sink with `pw-play`.
//! 4. Records `voxforge.virtual_mic` with `pw-record` (an external app) and
//!    measures the result for each scenario.
//!
//! Run: `cargo run --release --example e2e_pipeline`
//! Requires: pw-loopback, pw-play, pw-record (pipewire package).

use std::f32::consts::PI;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use voxforge_lib::audio::types::*;
use voxforge_lib::audio::{AudioEngine, AudioNotification};
use voxforge_lib::soundboard::decoder;

const RATE: u32 = 48_000;

fn write_wav(path: &Path, rate: u32, samples: &[f32]) {
    let mut f = std::fs::File::create(path).unwrap();
    let data_len = (samples.len() * 2) as u32;
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + data_len).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * 2).to_le_bytes()).unwrap();
    f.write_all(&2u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&data_len.to_le_bytes()).unwrap();
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).unwrap();
    }
}

fn sine(freq: f32, amp: f32, secs: f32, rate: u32) -> Vec<f32> {
    (0..(secs * rate as f32) as usize).map(|i| amp * (2.0 * PI * freq * i as f32 / rate as f32).sin()).collect()
}

fn brown(amp: f32, secs: f32) -> Vec<f32> {
    let mut x = 0x9e37_79b9u32;
    let mut acc = 0.0f32;
    (0..(secs * RATE as f32) as usize)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let w = (x as f32 / u32::MAX as f32) * 2.0 - 1.0;
            acc = acc * 0.98 + w * 0.02;
            acc * amp
        })
        .collect()
}

/// Reads the left channel of a float WAV written by pw-record.
fn read_left(path: &Path) -> Vec<f32> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let Some(pos) = bytes.windows(4).position(|w| w == b"data") else { return vec![] };
    let data = &bytes[pos + 8..];
    data.chunks_exact(8).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Magnitude of one frequency (Goertzel), normalised to sine amplitude.
fn tone_amp(x: &[f32], freq: f32) -> f32 {
    let w = 2.0 * PI * freq / RATE as f32;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &v in x {
        let s0 = v + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = s1 * s1 + s2 * s2 - c * s1 * s2;
    2.0 * power.max(0.0).sqrt() / x.len() as f32
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Plays `signal` into the test sink while recording the virtual mic.
fn capture(dir: &Path, name: &str, signal: &Path, secs: f32) -> Vec<f32> {
    let out = dir.join(format!("{name}.wav"));
    let _ = std::fs::remove_file(&out);
    let player = Kill(
        Command::new("pw-play")
            .args(["--target", "voxforge_test.sink"])
            .arg(signal)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("pw-play"),
    );
    std::thread::sleep(Duration::from_millis(300));
    let rec = Command::new("timeout")
        .arg(format!("{secs}"))
        .args(["pw-record", "--target", "voxforge.virtual_mic", "--rate", "48000", "--channels", "2", "--format", "f32"])
        .arg(&out)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    drop(player);
    assert!(rec.is_ok(), "pw-record failed");
    let all = read_left(&out);
    // Skip the first 0.8 s (stream start, gate/compressor settling).
    let skip = (0.8 * RATE as f32) as usize;
    if all.len() > skip {
        all[skip..].to_vec()
    } else {
        all
    }
}

fn main() {
    let dir: PathBuf = std::env::temp_dir().join(format!("voxforge-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // Test signals.
    let tone_1k = dir.join("mic_1k.wav");
    write_wav(&tone_1k, RATE, &sine(1000.0, 0.25, 6.0, RATE)); // -12 dBFS "voice"
    let loud_1k = dir.join("mic_loud.wav");
    write_wav(&loud_1k, RATE, &sine(1000.0, 0.9, 6.0, RATE)); // -1 dBFS
    let noise = dir.join("mic_noise.wav");
    write_wav(&noise, RATE, &brown(0.5, 6.0));
    let quiet = dir.join("mic_quiet.wav");
    write_wav(&quiet, RATE, &brown(0.01, 6.0));
    // Soundboard sound at 44.1 kHz to exercise decoding + resampling.
    let sb_file = dir.join("sb_440.wav");
    write_wav(&sb_file, 44_100, &sine(440.0, 0.3, 8.0, 44_100));

    // Temporary test device pair.
    let spawn_loop = || Kill(
        Command::new("pw-loopback")
            .args([
                "--capture-props=media.class=Audio/Sink node.name=voxforge_test.sink node.description=VOXFORGE-TEST-SINK priority.session=1 priority.driver=1",
                "--playback-props=media.class=Audio/Source node.name=voxforge_test.src node.description=VOXFORGE-TEST-SRC priority.session=1 priority.driver=1",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("pw-loopback"),
    );
    #[allow(unused_assignments)]
    let mut test_device = Some(spawn_loop());
    std::thread::sleep(Duration::from_millis(800));

    let base = {
        let mut c = EngineConfig::default();
        c.input_device = Some("voxforge_test.src".into());
        c.monitor.enabled = false;
        c.denoise.enabled = false;
        c.gate.enabled = false;
        c.compressor.enabled = false;
        c
    };
    let engine = AudioEngine::start(base.clone(), |n| {
        if let AudioNotification::Error(e) = n {
            eprintln!("engine error: {e}");
        }
    });
    let decoded = decoder::decode_file(&sb_file).expect("decode soundboard wav");
    println!("decoded 44.1k sound -> {} frames @48k ({} ms)", decoded.data.frames(), decoded.duration_ms);
    engine.load_sound(1, Arc::new(decoded.data));
    std::thread::sleep(Duration::from_millis(1500));
    let (st, _) = engine.status();
    println!("engine: capture={:?} virtual={:?} input={:?}", st.capture, st.virtual_mic, st.active_input);

    let mut failures = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("[{}] {name}: {detail}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            failures += 1;
        }
    };

    // 1. Clean passthrough.
    let set = |f: &dyn Fn(&mut EngineConfig)| {
        engine.update_config(|c| {
            *c = base.clone();
            f(c);
        });
        std::thread::sleep(Duration::from_millis(400));
    };
    set(&|_| {});
    let a = capture(&dir, "passthrough", &tone_1k, 3.0);
    let amp = tone_amp(&a, 1000.0);
    check("voz llega al micrófono virtual", (amp - 0.25).abs() < 0.04, format!("1 kHz amp={amp:.3} (esperado 0.25), muestras={}", a.len()));

    // 2. Mic + soundboard simultaneously.
    engine.play(1, 1.0, false);
    let a = capture(&dir, "mix", &tone_1k, 3.0);
    let (v, s) = (tone_amp(&a, 1000.0), tone_amp(&a, 440.0));
    check("voz + soundboard simultáneos", v > 0.2 && (s - 0.3).abs() < 0.05, format!("voz 1k={v:.3}, soundboard 440Hz={s:.3}"));
    engine.stop_all();
    std::thread::sleep(Duration::from_millis(300));

    // 3. Mixer: soundboard independent from mic.
    set(&|c| c.mixer.mic.muted = true);
    engine.play(1, 1.0, false);
    let a = capture(&dir, "mic_muted", &tone_1k, 3.0);
    let (v, s) = (tone_amp(&a, 1000.0), tone_amp(&a, 440.0));
    check("mute del micrófono sin afectar al soundboard", v < 0.005 && s > 0.25, format!("voz={v:.4}, soundboard={s:.3}"));
    engine.stop_all();

    // 4. Noise reduction.
    set(&|_| {});
    let off = rms(&capture(&dir, "noise_off", &noise, 3.0));
    set(&|c| {
        c.denoise.enabled = true;
        c.denoise.intensity = 1.0;
    });
    let on = rms(&capture(&dir, "noise_on", &noise, 3.0));
    check("Noise Reduction reduce ruido de fondo", db(on) < db(off) - 15.0, format!("off={:.1} dBFS, on={:.1} dBFS", db(off), db(on)));

    // 5. Noise gate.
    set(&|_| {});
    let open_lvl = rms(&capture(&dir, "gate_off", &quiet, 3.0));
    set(&|c| {
        c.gate.enabled = true;
        c.gate.threshold_db = -30.0;
    });
    let closed = rms(&capture(&dir, "gate_on", &quiet, 3.0));
    let voice_through = tone_amp(&capture(&dir, "gate_voice", &tone_1k, 3.0), 1000.0);
    check(
        "Noise Gate cierra en silencio y abre con voz",
        db(closed) < db(open_lvl) - 40.0 && voice_through > 0.2,
        format!("ruido sin gate={:.1} dB, con gate={:.1} dB, voz={voice_through:.3}", db(open_lvl), db(closed)),
    );

    // 6. Compressor.
    set(&|c| {
        c.compressor.enabled = true;
        c.compressor.threshold_db = -20.0;
        c.compressor.ratio = 4.0;
        c.compressor.makeup_db = 0.0;
    });
    let p = peak(&capture(&dir, "comp", &loud_1k, 3.0));
    // -1 dBFS in, 19 dB over at 4:1 -> ~ -15 dBFS (detector ripple allowed).
    check("Compressor reduce los picos", db(p) < -10.0 && db(p) > -19.0, format!("entrada -0.9 dBFS -> salida {:.1} dBFS", db(p)));

    // 7. Limiter: nothing exceeds full scale even when overdriven.
    set(&|c| {
        c.mixer.mic.volume = 1.5;
        c.mixer.output.volume = 1.5;
    });
    engine.play(1, 2.0, false);
    let p = peak(&capture(&dir, "limit", &loud_1k, 3.0));
    check("sin clipping en la salida", p <= 1.0, format!("pico={p:.3}"));
    engine.stop_all();

    // 8. Virtual mic toggle really removes / re-creates the node.
    set(&|c| c.virtual_mic_enabled = false);
    std::thread::sleep(Duration::from_millis(500));
    let listed = |_: ()| {
        String::from_utf8_lossy(&Command::new("pactl").args(["list", "sources", "short"]).output().unwrap().stdout)
            .contains("voxforge.virtual_mic")
    };
    let gone = !listed(());
    set(&|c| c.virtual_mic_enabled = true);
    std::thread::sleep(Duration::from_millis(800));
    let back = listed(());
    check("activar/desactivar micrófono virtual", gone && back, format!("eliminado={gone}, recreado={back}"));

    // 9. Microphone unplugged and plugged back in.
    test_device = None;
    std::thread::sleep(Duration::from_millis(1000));
    let (st, _) = engine.status();
    let missing = st.input_missing && st.virtual_mic == StreamStatus::Running;
    test_device = Some(spawn_loop());
    std::thread::sleep(Duration::from_millis(1500));
    let a = capture(&dir, "replug", &tone_1k, 2.5);
    let amp = tone_amp(&a, 1000.0);
    check(
        "desconexión y reconexión del micrófono",
        missing && amp > 0.2,
        format!("detectada desconexión={missing} (mic virtual sigue activo), voz tras reconectar={amp:.3}"),
    );
    drop(test_device);

    let (st, _) = engine.status();
    println!("underruns reported: {}", engine.telemetry().snapshot().underruns);
    println!("final status: capture={:?} virtual={:?}", st.capture, st.virtual_mic);
    engine.shutdown();
    std::thread::sleep(Duration::from_millis(300));
    let still = String::from_utf8_lossy(&Command::new("pactl").args(["list", "sources", "short"]).output().unwrap().stdout)
        .contains("voxforge.virtual_mic");
    // Note: the GUI app may be running and publishing its own node with the same name.
    println!("virtual mic present after engine shutdown (GUI may own one): {still}");
    let _ = std::fs::remove_dir_all(&dir);
    if failures > 0 {
        println!("{failures} check(s) failed");
        std::process::exit(1);
    }
    println!("ALL E2E CHECKS PASSED");
}
