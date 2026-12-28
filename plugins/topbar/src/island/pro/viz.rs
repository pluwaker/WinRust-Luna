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
    prev_bands: [f32; NUM_BANDS],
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
            prev_bands: [0.0; NUM_BANDS],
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
        v.prev_bands = [0.0; NUM_BANDS];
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
            if !active && v.energy < 0.001 && v.bass < 0.001 && v.droplets.is_empty() && v.bands.iter().all(|&b| b < 0.001) {
                v.energy = 0.0; v.bass = 0.0; v.prev_bass = 0.0; v.bands = [0.0; NUM_BANDS]; v.prev_bands = [0.0; NUM_BANDS]; v.spawn_cd = 0.0;
                return;
            }
            let attack = 1.0 - (-dt * 28.0).exp();
            let release = 1.0 - (-dt * 11.0).exp();
            v.prev_bands = v.bands;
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
            if v.sub.is_some() { v.sub = None; }
            v.live = false;
            if v.energy < 0.001 && v.bass < 0.001 && v.droplets.is_empty() {
                v.energy = 0.0; v.bass = 0.0; v.prev_bass = 0.0; v.bands = [0.0; NUM_BANDS]; v.prev_bands = [0.0; NUM_BANDS]; v.spawn_cd = 0.0;
                return;
            }
            let decay = (-dt * 10.0).exp();
            for b in &mut v.bands { *b *= decay; }
            v.prev_bass = v.bass;
            v.bass *= decay;
            v.energy *= decay;
        }
        step_droplets(&mut v.droplets, dt, DROP_ROOM_DIP - 1.5);
        if v.live {
            maybe_spawn_droplets(&mut v.droplets, &v.bands, &v.prev_bands, v.energy, v.bass, v.prev_bass, &mut v.spawn_cd, &mut v.rng, dt);
        } else {
            v.spawn_cd = (v.spawn_cd - dt).max(0.0);
        }
    });
}

/// Whether live non-silent audio energy or detached droplets are actively animating.
pub(in crate::island) fn is_active() -> bool {
    VIZ.with_borrow(|v| (v.live && v.energy > 0.005) || !v.droplets.is_empty())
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

/// Averages `bands[0..28]` into `count` distinct ordered frequency lobes with gentle treble boost.
pub(super) fn frequency_lobes(bands: &[f32; NUM_BANDS], count: usize) -> Vec<f32> {
    let n = count.max(1);
    let usable = 28usize.min(NUM_BANDS);
    (0..n).map(|k| {
        let a = (k * usable) / n;
        let b = (((k + 1) * usable) / n).max(a + 1).min(NUM_BANDS);
        let avg = bands[a..b].iter().sum::<f32>() / (b - a) as f32;
        let treble_boost = 1.0 + 0.45 * (k as f32 / (n - 1).max(1) as f32);
        (avg * treble_boost).clamp(0.0, 1.0)
    }).collect()
}

/// Generates C1-tapered bottom-edge wave points where each lobe maps to its own frequency band when `live`.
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
    if span <= 1.0 { return Vec::new(); }
    let cycles = (span / sc(88).max(40) as f32).clamp(2.2, 6.0);
    let count = ((span / step.max(2.0)).ceil() as usize).clamp(24, 240);
    let lobe_n = (span / sc(38).max(26) as f32).round().clamp(6.0, 14.0) as usize;
    let lobes = if live { frequency_lobes(bands, lobe_n) } else { Vec::new() };
    let mut out = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let x = x0 + span * t;
        // Clamp >= 0 so f32 rounding at t=1.0 never produces NaN from powf; gentle taper keeps edge lobes expressive.
        let env = (t * PI).sin().max(0.0).powf(if live { 0.65 } else { 1.4 });
        let y = if live {
            let mut sum = 0.0f32;
            let mut wsum = 0.0f32;
            let lobe_w = 1.0 / lobe_n as f32;
            for (k, &lvl) in lobes.iter().enumerate() {
                let ck = (k as f32 + 0.5) * lobe_w;
                let dist = ((t - ck).abs() / (lobe_w * 0.85)).min(1.0);
                let bell = 0.5 * (1.0 + (dist * PI).cos());
                let shimmer = 1.0 + 0.08 * (phase * (3.5 + k as f32 * 0.7)).sin();
                sum += bell * lvl * shimmer;
                wsum += bell;
            }
            let h = if wsum > 1e-4 { sum / wsum } else { 0.0 };
            let wave_sign = (t * PI * lobe_n as f32).sin().abs();
            bot_base + env * (h * base_amp * (0.90 + 0.65 * wave_sign) + energy * 0.08 * base_amp)
        } else {
            let s = ((t * PI * 2.0 * cycles + phase * 4.2).sin() + 0.28 * (t * PI * 3.6 * cycles - phase * 2.6).sin()) / 1.28;
            bot_base + env * base_amp * s
        };
        out.push((x, y));
    }
    out
}

/// Pure per-lobe droplet emitter triggered where an individual frequency band spikes or stays hot.
#[allow(clippy::too_many_arguments)]
pub(super) fn maybe_spawn_droplets(
    droplets: &mut Vec<Droplet>,
    bands: &[f32; NUM_BANDS],
    prev_bands: &[f32; NUM_BANDS],
    _energy: f32,
    _bass: f32,
    _prev_bass: f32,
    spawn_cd: &mut f32,
    rng: &mut u32,
    dt: f32,
) {
    *spawn_cd = (*spawn_cd - dt).max(0.0);
    if *spawn_cd > 0.0 || droplets.len() >= MAX_DROPLETS { return; }
    const N: usize = 8;
    let cur = frequency_lobes(bands, N);
    let prev = frequency_lobes(prev_bands, N);
    let mut spawned = 0usize;
    for k in 0..N {
        if droplets.len() >= MAX_DROPLETS || spawned >= 3 { break; }
        let lvl = cur[k];
        let flux = (lvl - prev[k]).max(0.0);
        if lvl <= 0.52 && !(lvl > 0.38 && flux > 0.12) { continue; }
        let tk = (k as f32 + 0.5) / N as f32;
        let max_life = 0.40 + next_rand(rng) * 0.25;
        droplets.push(Droplet {
            t: (tk + (next_rand(rng) - 0.5) * (0.45 / N as f32)).clamp(0.08, 0.92),
            y_off: 1.5,
            vx: (next_rand(rng) - 0.5) * 0.04,
            vy: 14.0 + 24.0 * lvl * (0.85 + 0.30 * next_rand(rng)),
            radius: 1.4 + 1.4 * lvl * (0.7 + 0.3 * next_rand(rng)),
            life: 1.0,
            max_life,
        });
        spawned += 1;
    }
    if spawned > 0 { *spawn_cd = if spawned >= 2 { 0.06 } else { 0.10 }; }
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
