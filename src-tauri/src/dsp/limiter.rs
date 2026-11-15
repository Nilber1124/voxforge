//! Output safety: transparent below the knee, smooth saturation above, never
//! exceeds full scale. Used on the final mix so stacking several loud sounds
//! with the voice cannot clip the virtual microphone.

const KNEE: f32 = 0.85;
const HEADROOM: f32 = 1.0 - KNEE;

#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let y = KNEE + HEADROOM * ((a - KNEE) / HEADROOM).tanh();
        y.copysign(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_below_knee() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.85), -0.85);
    }

    #[test]
    fn never_exceeds_full_scale() {
        for x in [0.9f32, 1.0, 2.0, 10.0, 1000.0] {
            assert!(soft_clip(x) <= 1.0);
            assert!(soft_clip(-x) >= -1.0);
            assert!(soft_clip(x) > 0.85);
        }
    }

    #[test]
    fn monotonic() {
        let mut prev = -2.0f32;
        for i in 0..2000 {
            let x = -2.0 + i as f32 * 0.002;
            let y = soft_clip(x);
            assert!(y >= prev - 1e-6);
            prev = y;
        }
    }
}
