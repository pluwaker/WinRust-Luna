//! Shared critically-damped 1D spring, easing curve, and ARGB color interpolation.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring1D {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
}

impl Spring1D {
    pub const fn new(initial: f32) -> Self {
        Self { pos: initial, vel: 0.0, target: initial }
    }

    pub fn set_target(&mut self, t: f32) {
        self.target = t;
    }

    pub fn snap(&mut self, v: f32) {
        self.pos = v;
        self.vel = 0.0;
        self.target = v;
    }

    /// Advances the critically-damped spring analytically by `dt_s` seconds with natural frequency `omega`.
    pub fn step(&mut self, dt_s: f32, omega: f32) {
        if !dt_s.is_finite() || dt_s <= 0.0 || !omega.is_finite() || omega <= 0.0 {
            return;
        }
        let dt = dt_s.min(0.1);
        let x = self.pos - self.target;
        let v = self.vel;
        let exp = (-omega * dt).exp();
        let c2 = v + omega * x;
        self.pos = self.target + (x + c2 * dt) * exp;
        self.vel = (v - omega * c2 * dt) * exp;
    }

    pub fn is_settled(&self, eps: f32) -> bool {
        (self.pos - self.target).abs() <= eps && self.vel.abs() <= eps
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

pub fn lerp_argb(a: u32, b: u32, t: f32) -> u32 {
    let k = t.clamp(0.0, 1.0);
    let lerp_ch = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        ((ca + (cb - ca) * k).round().clamp(0.0, 255.0) as u32) << shift
    };
    lerp_ch(24) | lerp_ch(16) | lerp_ch(8) | lerp_ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_without_overshoot_and_settles() {
        let mut s = Spring1D::new(0.0);
        assert!(s.is_settled(1e-4));
        s.set_target(100.0);
        assert!(!s.is_settled(1e-2));
        for _ in 0..120 {
            s.step(1.0 / 60.0, 14.0);
            assert!(s.pos <= 100.001, "overshoot: {}", s.pos);
        }
        assert!(s.is_settled(0.05), "pos={} vel={}", s.pos, s.vel);
        s.snap(42.0);
        assert_eq!((s.pos, s.vel, s.target), (42.0, 0.0, 42.0));
        // Ignore non-positive / NaN dt.
        s.step(0.0, 10.0);
        s.step(f32::NAN, 10.0);
        assert_eq!(s.pos, 42.0);
    }

    #[test]
    fn easing_and_argb_lerp_bounds() {
        assert_eq!(ease_out_cubic(-1.0), 0.0);
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-6);
        assert_eq!(ease_out_cubic(2.0), 1.0);

        assert_eq!(lerp_argb(0x00_00_00_00, 0xFF_80_40_20, 0.0), 0x00_00_00_00);
        assert_eq!(lerp_argb(0x00_00_00_00, 0xFF_80_40_20, 0.5), 0x80_40_20_10);
        assert_eq!(lerp_argb(0x00_00_00_00, 0xFF_80_40_20, 1.5), 0xFF_80_40_20);
    }
}
