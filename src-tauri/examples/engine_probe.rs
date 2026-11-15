//! Headless probe: starts the real engine, publishes the virtual mic and
//! plays a 440 Hz tone through the soundboard for `secs` seconds.
//! Usage: cargo run --example engine_probe -- [secs]
use std::sync::Arc;
use std::time::Duration;
use voxforge_lib::audio::{types::*, AudioEngine, AudioNotification};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let mut cfg = EngineConfig::default();
    cfg.monitor.enabled = false;
    let engine = AudioEngine::start(cfg, |n| match n {
        AudioNotification::Status(s, c) => println!("STATUS {:?} cap={:?} vm={:?} mon={:?} input={:?} node={:?} consumers={:?} err={:?}", s.state, s.capture, s.virtual_mic, s.monitor, s.active_input, s.virtual_mic_node_id, c, s.last_error),
        AudioNotification::Devices(d) => { for x in d { println!("DEVICE {:?} {} ({}) default={}", x.kind, x.name, x.description, x.is_default); } }
        AudioNotification::Voice(id, st) => println!("VOICE {id} {st:?}"),
        AudioNotification::Error(e) => println!("ERROR {e}"),
    });
    let tone: Vec<f32> = (0..48_000 * 3).flat_map(|i| { let v = 0.4 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin(); [v, v] }).collect();
    engine.load_sound(1, Arc::new(SoundData { samples: tone }));
    std::thread::sleep(Duration::from_millis(800));
    engine.play(1, 1.0, true);
    let t = engine.telemetry();
    for _ in 0..secs * 2 {
        std::thread::sleep(Duration::from_millis(500));
        let m = t.snapshot();
        println!("METER mic_raw={:.4} mic_proc={:.4} sb={:.3} out={:.3} cb={} underruns={}", m.mic_raw, m.mic_processed, m.soundboard[0], m.output[0], m.callbacks, m.underruns);
    }
    engine.shutdown();
    println!("SHUTDOWN OK");
}
