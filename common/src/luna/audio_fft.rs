//! Pure 1024-point radix-2 FFT DSP core (Hann window, 32 log bands, attack/decay, 3s silence) (C10).
use std::f32::consts::PI;

pub const FFT_SIZE: usize = 1024;
pub const NUM_BANDS: usize = 32;
pub const MIN_HZ: f32 = 20.0;
pub const MAX_HZ: f32 = 16_000.0;
pub const ATTACK_MS: f32 = 40.0;
pub const DECAY_MS: f32 = 220.0;
pub const SILENCE_MS: f32 = 3000.0;
const SILENCE_RMS_EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    Idle,
    Running,
    Suspended,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectrumFrame {
    pub bands: [f32; NUM_BANDS],
    pub rms: f32,
    pub peak: f32,
    pub is_silent: bool,
    pub status: AudioStatus,
}

impl Default for SpectrumFrame {
    fn default() -> Self {
        Self { bands: [0.0; NUM_BANDS], rms: 0.0, peak: 0.0, is_silent: true, status: AudioStatus::Idle }
    }
}

/// Iterative in-place Cooley-Tukey radix-2 FFT (`re.len() == im.len()`, power of two).
pub fn fft_radix2_inplace(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n == im.len() && n.is_power_of_two());
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (wlen_re, wlen_im) = (ang.cos(), ang.sin());
        let half = len >> 1;
        for start in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..half {
                let (u_re, u_im) = (re[start + k], im[start + k]);
                let (v_re, v_im) = (
                    re[start + k + half] * wr - im[start + k + half] * wi,
                    re[start + k + half] * wi + im[start + k + half] * wr,
                );
                re[start + k] = u_re + v_re;
                im[start + k] = u_im + v_im;
                re[start + k + half] = u_re - v_re;
                im[start + k + half] = u_im - v_im;
                let nwr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = nwr;
            }
        }
        len <<= 1;
    }
}

pub fn hann_window(n: usize) -> Vec<f32> {
    if n <= 1 { return vec![1.0; n]; }
    (0..n).map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (n - 1) as f32).cos())).collect()
}

pub struct FftAnalyzer {
    sample_rate: f32,
    window: Vec<f32>,
    ring: Vec<f32>,
    ring_pos: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    bands: [f32; NUM_BANDS],
    silent_ms: f32,
    band_edges_hz: [f32; NUM_BANDS + 1],
}

impl FftAnalyzer {
    pub fn new(sample_rate_hz: f32) -> Self {
        let mut edges = [0.0f32; NUM_BANDS + 1];
        let ratio = MAX_HZ / MIN_HZ;
        for (i, e) in edges.iter_mut().enumerate() {
            *e = MIN_HZ * ratio.powf(i as f32 / NUM_BANDS as f32);
        }
        Self {
            sample_rate: sample_rate_hz.max(8_000.0),
            window: hann_window(FFT_SIZE),
            ring: vec![0.0; FFT_SIZE],
            ring_pos: 0,
            re: vec![0.0; FFT_SIZE],
            im: vec![0.0; FFT_SIZE],
            bands: [0.0; NUM_BANDS],
            silent_ms: SILENCE_MS,
            band_edges_hz: edges,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate_hz: f32) {
        self.sample_rate = sample_rate_hz.max(8_000.0);
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.ring_pos = 0;
        self.bands = [0.0; NUM_BANDS];
        self.silent_ms = SILENCE_MS;
    }

    /// Returns the index of the log band containing `freq_hz`.
    pub fn band_index_for_hz(freq_hz: f32) -> usize {
        let f = freq_hz.clamp(MIN_HZ, MAX_HZ);
        let t = (f / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln();
        ((t * NUM_BANDS as f32).floor() as usize).min(NUM_BANDS - 1)
    }

    pub fn process_samples(&mut self, samples: &[f32], dt_ms: f32) -> SpectrumFrame {
        let dt = dt_ms.max(0.0);
        for &s in samples {
            let clean = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
            self.ring[self.ring_pos] = clean;
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        }
        let mut sum_sq = 0.0f32;
        let mut peak = 0.0f32;
        for i in 0..FFT_SIZE {
            let sample = self.ring[(self.ring_pos + i) % FFT_SIZE];
            sum_sq += sample * sample;
            peak = peak.max(sample.abs());
            self.re[i] = sample * self.window[i];
            self.im[i] = 0.0;
        }
        let rms = (sum_sq / FFT_SIZE as f32).sqrt();
        fft_radix2_inplace(&mut self.re, &mut self.im);

        let nyquist_bins = FFT_SIZE / 2;
        let bin_hz = self.sample_rate / FFT_SIZE as f32;
        let norm = 2.0 / (FFT_SIZE as f32 * 0.5); // Hann coherent gain compensation
        let attack_alpha = if dt > 0.0 { 1.0 - (-dt / ATTACK_MS).exp() } else { 1.0 };
        let decay_alpha = if dt > 0.0 { 1.0 - (-dt / DECAY_MS).exp() } else { 1.0 };

        for b in 0..NUM_BANDS {
            let f0 = self.band_edges_hz[b];
            let f1 = self.band_edges_hz[b + 1];
            let i0 = (f0 / bin_hz).floor() as usize;
            let i1 = (f1 / bin_hz).ceil() as usize;
            let raw = if i0 <= nyquist_bins && i1 > i0 {
                let mut acc = 0.0f32;
                let mut cnt = 0usize;
                for k in i0.max(1)..=i1.min(nyquist_bins) {
                    let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
                    acc = acc.max(mag);
                    cnt += 1;
                }
                if cnt > 0 { acc } else { 0.0 }
            } else {
                // Linear interpolation between adjacent bins for narrow low-frequency bands.
                let pos = ((f0 + f1) * 0.5 / bin_hz).clamp(1.0, (nyquist_bins - 1) as f32);
                let lo = pos.floor() as usize;
                let frac = pos - lo as f32;
                let m0 = (self.re[lo] * self.re[lo] + self.im[lo] * self.im[lo]).sqrt() * norm;
                let m1 = (self.re[lo + 1] * self.re[lo + 1] + self.im[lo + 1] * self.im[lo + 1]).sqrt() * norm;
                m0 + (m1 - m0) * frac
            };
            let target = raw.clamp(0.0, 1.0);
            let alpha = if target > self.bands[b] { attack_alpha } else { decay_alpha };
            self.bands[b] = (self.bands[b] + (target - self.bands[b]) * alpha).clamp(0.0, 1.0);
        }

        if rms < SILENCE_RMS_EPS {
            self.silent_ms = (self.silent_ms + dt).min(SILENCE_MS);
        } else {
            self.silent_ms = 0.0;
        }
        let is_silent = self.silent_ms >= SILENCE_MS;
        SpectrumFrame { bands: self.bands, rms, peak, is_silent, status: AudioStatus::Running }
    }
}

#[cfg(feature = "audio")]
pub use super::audio_capture::{AudioAnalyzer, AudioSubscription};

#[cfg(not(feature = "audio"))]
pub struct AudioSubscription;

#[cfg(not(feature = "audio"))]
impl AudioSubscription {
    pub fn snapshot(&self) -> SpectrumFrame {
        SpectrumFrame { status: AudioStatus::Unavailable, ..SpectrumFrame::default() }
    }
}

#[cfg(not(feature = "audio"))]
pub struct AudioAnalyzer;

#[cfg(not(feature = "audio"))]
impl AudioAnalyzer {
    pub fn subscribe() -> AudioSubscription { AudioSubscription }
    pub fn set_suspended(_suspended: bool) {}
    pub fn snapshot() -> SpectrumFrame {
        SpectrumFrame { status: AudioStatus::Unavailable, ..SpectrumFrame::default() }
    }
    pub fn status() -> AudioStatus { AudioStatus::Unavailable }
    pub fn subscriber_count() -> usize { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c10_fft_pure_tone_peak_attack_decay_and_3s_silence() {
        let sr = 48_000.0;
        let tone_hz = 1_000.0;
        let mut analyzer = FftAnalyzer::new(sr);
        let samples: Vec<f32> = (0..FFT_SIZE).map(|i| 0.8 * (2.0 * PI * tone_hz * i as f32 / sr).sin()).collect();
        let mut frame = SpectrumFrame::default();
        for _ in 0..8 {
            frame = analyzer.process_samples(&samples, 16.0);
        }
        assert!(!frame.is_silent);
        let peak_band = frame.bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let expected = FftAnalyzer::band_index_for_hz(tone_hz);
        assert!(peak_band.abs_diff(expected) <= 1, "peak={peak_band} expected~{expected}");

        // Attack (40ms) rises noticeably faster than decay (220ms) falls.
        let mut a2 = FftAnalyzer::new(sr);
        let after_attack = a2.process_samples(&samples, 40.0).bands[peak_band];
        assert!(after_attack > 0.35, "attack too slow: {after_attack}");
        let mut peak_val = after_attack;
        for _ in 0..10 { peak_val = a2.process_samples(&samples, 40.0).bands[peak_band]; }
        let silence = vec![0.0f32; FFT_SIZE];
        let after_decay = a2.process_samples(&silence, 40.0).bands[peak_band];
        let rise_frac = after_attack / peak_val.max(1e-4);
        let drop_frac = (peak_val - after_decay) / peak_val.max(1e-4);
        assert!(rise_frac > drop_frac, "expected faster attack ({rise_frac}) than decay ({drop_frac})");

        // 3000 ms silence sets is_silent = true.
        let mut f_sil = SpectrumFrame::default();
        for _ in 0..30 { f_sil = a2.process_samples(&silence, 100.0); }
        assert!(f_sil.is_silent);
    }
}
