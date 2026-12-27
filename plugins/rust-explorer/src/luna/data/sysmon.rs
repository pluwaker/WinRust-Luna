//! Shared CPU (`GetSystemTimes` delta) and RAM (`GlobalMemoryStatusEx`) sampler on a 2s tick.
//! First sample yields `None` (`—`, never `0%`). Gaps longer than `3 * interval` insert a break (B11).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    cell::RefCell,
    collections::VecDeque,
    mem::size_of,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

pub(crate) const SAMPLE_INTERVAL_MS: u32 = 2_000;
const INTERVAL: Duration = Duration::from_millis(SAMPLE_INTERVAL_MS as u64);
const SLEEP_GAP: Duration = Duration::from_millis(SAMPLE_INTERVAL_MS as u64 * 3);
const HISTORY_LEN: usize = 30; // 60 s at 2 s cadence

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RawCpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SysSample {
    pub at: Instant,
    /// `None` represents a sleep gap break or missing first sample.
    pub cpu_pct: Option<u8>,
    pub mem_pct: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SysSnapshot {
    pub cpu_pct: Option<u8>,
    pub mem_pct: Option<u8>,
    pub mem_avail_gib: f32,
    pub mem_total_gib: f32,
    pub cpu_history: Vec<Option<u8>>,
    pub mem_history: Vec<Option<u8>>,
}

struct Sampler {
    active_count: usize,
    prev_cpu: Option<RawCpuTimes>,
    last_at: Option<Instant>,
    mem_avail_gib: f32,
    mem_total_gib: f32,
    history: VecDeque<SysSample>,
}

impl Sampler {
    const fn new() -> Self {
        Self {
            active_count: 0,
            prev_cpu: None,
            last_at: None,
            mem_avail_gib: 0.0,
            mem_total_gib: 0.0,
            history: VecDeque::new(),
        }
    }

    fn push_sample(&mut self, sample: SysSample) {
        if self.history.len() >= HISTORY_LEN {
            self.history.pop_front();
        }
        self.history.push_back(sample);
    }

    fn ingest(&mut self, now: Instant, cpu_raw: Option<RawCpuTimes>, mem: Option<(u8, f32, f32)>) {
        if let Some(prev_at) = self.last_at {
            if now.saturating_duration_since(prev_at) > SLEEP_GAP {
                self.push_sample(SysSample { at: now, cpu_pct: None, mem_pct: None });
                self.prev_cpu = None;
            }
        }
        let cpu_pct = match (self.prev_cpu, cpu_raw) {
            (Some(prev), Some(cur)) => cpu_delta_pct(prev, cur),
            _ => None,
        };
        if cpu_raw.is_some() {
            self.prev_cpu = cpu_raw;
        }
        let mem_pct = mem.map(|(pct, avail, total)| {
            self.mem_avail_gib = avail;
            self.mem_total_gib = total;
            pct
        });
        self.last_at = Some(now);
        self.push_sample(SysSample { at: now, cpu_pct, mem_pct });
    }

    fn snapshot(&self) -> SysSnapshot {
        let last = self.history.back();
        SysSnapshot {
            cpu_pct: last.and_then(|s| s.cpu_pct),
            mem_pct: last.and_then(|s| s.mem_pct),
            mem_avail_gib: self.mem_avail_gib,
            mem_total_gib: self.mem_total_gib,
            cpu_history: self.history.iter().map(|s| s.cpu_pct).collect(),
            mem_history: self.history.iter().map(|s| s.mem_pct).collect(),
        }
    }

    fn reset(&mut self) {
        self.prev_cpu = None;
        self.last_at = None;
        self.history.clear();
    }
}

thread_local! {
    static SAMPLER: RefCell<Sampler> = const { RefCell::new(Sampler::new()) };
}

fn ft_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn cpu_delta_pct(prev: RawCpuTimes, cur: RawCpuTimes) -> Option<u8> {
    let d_idle = cur.idle.checked_sub(prev.idle)?;
    let d_kernel = cur.kernel.checked_sub(prev.kernel)?;
    let d_user = cur.user.checked_sub(prev.user)?;
    let total = d_kernel.saturating_add(d_user);
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(d_idle);
    let pct = (busy.saturating_mul(100) + total / 2) / total;
    Some(pct.min(100) as u8)
}

fn read_cpu_times() -> Option<RawCpuTimes> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (ok != 0).then(|| RawCpuTimes { idle: ft_u64(idle), kernel: ft_u64(kernel), user: ft_u64(user) })
}

fn read_memory() -> Option<(u8, f32, f32)> {
    let mut ms: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    ms.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut ms) };
    if ok == 0 || ms.ullTotalPhys == 0 {
        return None;
    }
    let total = ms.ullTotalPhys as f64;
    let avail = ms.ullAvailPhys.min(ms.ullTotalPhys) as f64;
    let used_pct = (((total - avail) * 100.0) / total).round().clamp(0.0, 100.0) as u8;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    Some((used_pct, (avail / GIB) as f32, (total / GIB) as f32))
}

/// Formats an optional integer percentage (`—` when unavailable, never `0%`).
pub(crate) fn format_pct(pct: Option<u8>) -> String {
    match pct {
        Some(v) => format!("{v}%"),
        None => "\u{2014}".to_string(),
    }
}

/// Updates how many visible `CpuMemory` widgets exist; clears delta baseline when count drops to 0.
pub(crate) fn set_visible_count(count: usize) {
    SAMPLER.with_borrow_mut(|s| {
        let was_active = s.active_count > 0;
        s.active_count = count;
        if count == 0 && was_active {
            s.reset();
        }
    });
}

#[allow(dead_code)]
pub(crate) fn is_active() -> bool {
    SAMPLER.with_borrow(|s| s.active_count > 0)
}

/// Takes a sample if polling is active and enough time elapsed (or `force` on first visible frame).
pub(crate) fn tick(force: bool) -> bool {
    let should = SAMPLER.with_borrow(|s| {
        if s.active_count == 0 { return false; }
        force || s.last_at.is_none_or(|t| t.elapsed() >= INTERVAL.saturating_sub(Duration::from_millis(200)))
    });
    if !should { return false; }
    let now = Instant::now();
    let cpu = read_cpu_times();
    let mem = read_memory();
    SAMPLER.with_borrow_mut(|s| s.ingest(now, cpu, mem));
    true
}

pub(crate) fn snapshot() -> SysSnapshot {
    SAMPLER.with_borrow(|s| s.snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_is_dash_and_sleep_gap_inserts_break() {
        let mut s = Sampler::new();
        let t0 = Instant::now();
        s.ingest(t0, Some(RawCpuTimes { idle: 100, kernel: 200, user: 100 }), Some((42, 8.0, 16.0)));
        assert_eq!(s.snapshot().cpu_pct, None);
        assert_eq!(format_pct(s.snapshot().cpu_pct), "\u{2014}");
        assert_eq!(s.snapshot().mem_pct, Some(42));

        let t1 = t0 + Duration::from_secs(2);
        s.ingest(t1, Some(RawCpuTimes { idle: 150, kernel: 260, user: 140 }), Some((45, 7.5, 16.0)));
        assert_eq!(s.snapshot().cpu_pct, Some(50));

        // Sleep gap (> 6 s) must record a break and reset CPU delta baseline.
        let t2 = t1 + Duration::from_secs(10);
        s.ingest(t2, Some(RawCpuTimes { idle: 300, kernel: 500, user: 300 }), Some((40, 8.2, 16.0)));
        assert_eq!(s.snapshot().cpu_pct, None);
        assert!(s.snapshot().cpu_history.contains(&None));
    }

    #[test]
    fn ring_buffer_caps_at_60_seconds_and_zero_total_returns_none() {
        let mut s = Sampler::new();
        let t0 = Instant::now();
        for i in 0..50u64 {
            s.ingest(
                t0 + Duration::from_secs(i * 2),
                Some(RawCpuTimes { idle: i * 10, kernel: i * 20, user: i * 20 }),
                Some((30, 10.0, 16.0)),
            );
        }
        assert_eq!(s.history.len(), HISTORY_LEN);
        assert_eq!(cpu_delta_pct(RawCpuTimes { idle: 5, kernel: 5, user: 5 }, RawCpuTimes { idle: 5, kernel: 5, user: 5 }), None);
    }
}
