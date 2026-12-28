//! Real-time WASAPI loopback music visualizer wave, droplets, and live mini-equalizer for Island Pro.

use super::super::*;
use std::f32::consts::PI;
pub(super) use super::viz_draw::{draw_droplets, draw_equalizer, fill_droplet_masks};
use winrust_common::luna::audio_capture::{AudioAnalyzer, AudioSubscription};
use winrust_common::luna::audio_fft::{AudioStatus, NUM_BANDS};

/// Extra transparent height (DIP) reserved below the bottom wave edge for flying droplets.
pub(super) const DROP_ROOM_DIP: f32 = 14.0;
const MAX_DROPLETS: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Droplet {
    pub(super) t: f32,        // normalized horizontal position along [wx0..wx1]
    pub(super) y_off: f32,    // DIP offset below bot_base
    pub(super) vx: f32,       // normalized t/sec drift
    pub(super) vy: f32,       // DIP/sec downward speed
    pub(super) radius: f32,   // base radius in DIP
    pub(super) life: f32,     // remaining life 1.0 -> 0.0
    pub(super) max_life: f32, // seconds
}

struct VizState {
    sub: Option<AudioSubscription>,
    bands: [f32; NUM_BANDS],
    energy: f32,
    bass: f32,
    prev_bass: f32,
    live: bool,
    droplets: Vec<Droplet>,
    spawn_cd: f32,
    rng: u32,
}

impl Default for VizState {
    fn default() -> Self {
        Self {
            sub: None,
            bands: [0.0; NUM_BANDS],
            energy: 0.0,
            bass: 0.0,
            prev_bass: 0.0,
            live: false,
            droplets: Vec::new(),
            spawn_cd: 0.0,
            rng: 0x9E37_79B9,
        }
    }
}

thread_local! {
    static VIZ: RefCell<VizState> = RefCell::new(VizState::default());
}

fn next_rand(rng: &mut u32) -> f32 {
    let mut x = *rng;
    if x == 0 { x = 0x6D2B_79F5; }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *rng = x;
    (x as f32) / (u32::MAX as f32)
}

/// Immediately releases the WASAPI loopback subscription and fades out visualizer energy.
pub(in crate::island) fn suspend() {
    VIZ.with_borrow_mut(|v| {
        v.sub = None;
        v.live = false;
        v.energy = 0.0;
        v.bass = 0.0;
        v.prev_bass = 0.0;
        v.bands = [0.0; NUM_BANDS];
        v.droplets.clear();
    });
}

/// Polls WASAPI loopback when `want_audio && !fullscreen`, releases it otherwise, and steps droplets.
pub(in crate::island) fn sync_and_step(want_audio: bool, fullscreen: bool, dt: f32, _phase: f32) {
    let dt = dt.clamp(0.001, 0.05);
    VIZ.with_borrow_mut(|v| {
        if want_audio && !fullscreen {
            if v.sub.is_none() {
                v.sub = Some(AudioAnalyzer::subscribe());
                AudioAnalyzer::set_suspended(false);
            }
            let frame = AudioAnalyzer::snapshot();
            let active = frame.status == AudioStatus::Running && !frame.is_silent;
            v.live = active;
            let attack = 1.0 - (-dt * 28.0).exp();
            let release = 1.0 - (-dt * 11.0).exp();
            for i in 0..NUM_BANDS {
                let target = if active { frame.bands[i].clamp(0.0, 1.0) } else { 0.0 };
                let k = if target > v.bands[i] { attack } else { release };
                v.bands[i] += (target - v.bands[i]) * k;
            }
            v.prev_bass = v.bass;
            let bass = v.bands[0..6].iter().sum::<f32>() / 6.0;
            let mid = v.bands[6..18].iter().sum::<f32>() / 12.0;
            let raw_e = (0.55 * bass + 0.35 * mid + 0.10 * frame.peak.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let k_e = if raw_e > v.energy { attack } else { release };
            v.bass = bass;
            v.energy += (raw_e - v.energy) * k_e;
        } else {
            if v.sub.is_some() {
                v.sub = None;
            }
            v.live = false;
            let decay = (-dt * 10.0).exp();
            for b in &mut v.bands { *b *= decay; }
            v.prev_bass = v.bass;
            v.bass *= decay;
            v.energy *= decay;
        }
        step_droplets(&mut v.droplets, dt, DROP_ROOM_DIP - 1.5);
        if v.live {
            maybe_spawn_droplets(&mut v.droplets, &v.bands, v.energy, v.bass, v.prev_bass, &mut v.spawn_cd, &mut v.rng, dt);
        } else {
            v.spawn_cd = (v.spawn_cd - dt).max(0.0);
        }
    });
}

pub(super) fn has_droplets() -> bool {
    VIZ.with_borrow(|v| !v.droplets.is_empty())
}

pub(super) fn snapshot_spectrum() -> ([f32; NUM_BANDS], f32, bool) {
    VIZ.with_borrow(|v| (v.bands, v.energy, v.live))
}

#[cfg(test)]
pub(super) fn seed_for_test(bands: [f32; NUM_BANDS], energy: f32, droplets: Vec<Droplet>) {
    VIZ.with_borrow_mut(|v| {
        v.bands = bands;
        v.energy = energy;
        v.live = true;
        v.droplets = droplets;
    });
}

#[cfg(test)]
pub(super) fn clear_for_test() {
    suspend();
}

/// Samples a bass-centered mirrored spectrum at normalized edge coordinate `t in [0, 1]`.
fn sample_mirrored_band(bands: &[f32; NUM_BANDS], t: f32) -> f32 {
    let u = (1.0 - (2.0 * t - 1.0).abs()).clamp(0.0, 1.0);
    // Center (u=1) -> bass bands[0..6], edges (u=0) -> upper-mid bands[16..26].
    let max_idx = 22.0f32;
    let pos = (1.0 - u) * max_idx;
    let i0 = (pos.floor() as usize).min(NUM_BANDS - 1);
    let i1 = (i0 + 1).min(NUM_BANDS - 1);
    let frac = pos - pos.floor();
    let v = bands[i0] * (1.0 - frac) + bands[i1] * frac;
    let il = i0.saturating_sub(1);
    let ir = (i1 + 1).min(NUM_BANDS - 1);
    (0.25 * bands[il] + 0.5 * v + 0.25 * bands[ir]).clamp(0.0, 1.0)
}

/// Generates C1-tapered bottom-edge wave points driven by live FFT spectrum when `live`, else dual-sine fallback.
#[allow(clippy::too_many_arguments)]
pub(super) fn wavy_bottom_points_from_spectrum(
    x0: f32,
    x1: f32,
    bot_base: f32,
    base_amp: f32,
    phase: f32,
    step: f32,
    bands: &[f32; NUM_BANDS],
    energy: f32,
    live: bool,
) -> Vec<(f32, f32)> {
    let span = (x1 - x0).max(0.0);
    if span <= 1.0 {
        return Vec::new();
    }
    let cycles = (span / sc(88).max(40) as f32).clamp(2.2, 6.0);
    let count = ((span / step.max(2.0)).ceil() as usize).clamp(16, 240);
    let mut out = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let x = x0 + span * t;
        // Clamp >= 0 so f32 rounding at t=1.0 never produces NaN from powf.
        let env = (t * PI).sin().max(0.0).powf(1.4);
        let y = if live {
            let b = sample_mirrored_band(bands, t);
            let carrier = ((t * PI * 2.0 * cycles + phase * (4.2 + 3.0 * energy)).sin()
                + 0.35 * (t * PI * 3.8 * cycles - phase * (2.6 + 2.0 * energy)).sin())
                / 1.35;
            let disp = 0.62 * b * (0.45 + 0.55 * carrier.abs()) + 0.38 * energy * carrier;
            // Slightly downward bias on strong beats so droplets visibly detach from crests.
            let bulge = (0.30 * b + 0.18 * energy) * base_amp;
            bot_base + env * (disp * base_amp * 1.15 + bulge)
        } else {
            let s = ((t * PI * 2.0 * cycles + phase * 4.2).sin()
                + 0.28 * (t * PI * 3.6 * cycles - phase * 2.6).sin())
                / 1.28;
            bot_base + env * base_amp * s
        };
        out.push((x, y));
    }
    out
}

/// Pure droplet emitter triggered only at high audio intensity or strong bass transients.
#[allow(clippy::too_many_arguments)]
pub(super) fn maybe_spawn_droplets(
    droplets: &mut Vec<Droplet>,
    bands: &[f32; NUM_BANDS],
    energy: f32,
    bass: f32,
    prev_bass: f32,
    spawn_cd: &mut f32,
    rng: &mut u32,
    dt: f32,
) {
    *spawn_cd = (*spawn_cd - dt).max(0.0);
    if *spawn_cd > 0.0 || droplets.len() >= MAX_DROPLETS {
        return;
    }
    let flux = (bass - prev_bass).max(0.0);
    if energy <= 0.50 && !(bass > 0.40 && flux > 0.09) {
        return;
    }
    let strong = energy > 0.72 || flux > 0.18;
    let burst = if strong { 2 + (next_rand(rng) > 0.45) as usize } else { 1 };
    let intensity = energy.max(bass).clamp(0.45, 1.0);
    for _ in 0..burst {
        if droplets.len() >= MAX_DROPLETS { break; }
        let mut t = 0.16 + next_rand(rng) * 0.68;
        // Nudge toward active local peak between two candidates.
        let t2 = 0.16 + next_rand(rng) * 0.68;
        if sample_mirrored_band(bands, t2) > sample_mirrored_band(bands, t) {
            t = t2;
        }
        let max_life = 0.40 + next_rand(rng) * 0.25;
        droplets.push(Droplet {
            t,
            y_off: 1.5,
            vx: (next_rand(rng) - 0.5) * 0.05,
            vy: 14.0 + 24.0 * intensity * (0.85 + 0.30 * next_rand(rng)),
            radius: 1.4 + 1.4 * intensity * (0.7 + 0.3 * next_rand(rng)),
            life: 1.0,
            max_life,
        });
    }
    *spawn_cd = if strong { 0.055 } else { 0.11 };
}

/// Pure gravity + fade integrator for detached liquid droplets.
pub(super) fn step_droplets(droplets: &mut Vec<Droplet>, dt: f32, max_y: f32) {
    droplets.retain_mut(|d| {
        d.y_off += d.vy * dt;
        d.vy += 40.0 * dt;
        d.t = (d.t + d.vx * dt).clamp(0.06, 0.94);
        d.life -= dt / d.max_life.max(0.1);
        d.life > 0.0 && d.y_off < max_y
    });
}

pub(super) fn with_droplets<R>(f: impl FnOnce(&[Droplet]) -> R) -> R {
    VIZ.with_borrow(|v| f(&v.droplets))
}
