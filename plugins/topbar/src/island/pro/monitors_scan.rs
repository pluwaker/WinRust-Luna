//! Low-level system scanners for Island Pro monitors: Steam ACF, Downloads, Privacy registry, and OBS process check.

use super::super::*;
use super::monitors::DownloadInfo;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW};

/// Parses a Steam `appmanifest_*.acf` file into `(name, downloaded_bytes, total_bytes)`.
pub(super) fn parse_steam_acf(text: &str) -> Option<(String, u64, u64)> {
    let mut name = String::new();
    let (mut down, mut total, mut state_flags) = (0u64, 0u64, 0u64);
    for line in text.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() < 4 { continue; }
        match parts[1] {
            "name" => name = parts[3].to_string(),
            "BytesDownloaded" => down = parts[3].parse().unwrap_or(0),
            "BytesToDownload" => total = total.max(parts[3].parse().unwrap_or(0)),
            "SizeOnDisk" if total == 0 => total = parts[3].parse().unwrap_or(0),
            "StateFlags" => state_flags = parts[3].parse().unwrap_or(0),
            _ => {}
        }
    }
    let active = (state_flags & 1024) != 0 || (total > 0 && down > 0 && down < total);
    (active && !name.is_empty()).then_some((name, down, total))
}

pub(super) fn scan_steam_downloads(sizes: &mut HashMap<PathBuf, (u64, u64)>, now_ms: u64) -> Option<DownloadInfo> {
    let roots = [r"C:\Program Files (x86)\Steam\steamapps", r"D:\SteamLibrary\steamapps", r"E:\SteamLibrary\steamapps"];
    for root in roots {
        let p = Path::new(root);
        let Ok(entries) = std::fs::read_dir(p) else { continue };
        for ent in entries.flatten() {
            let path = ent.path();
            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") { continue; }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some((name, down, total)) = parse_steam_acf(&text) else { continue };
            let pct = if total > 0 { ((down as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as u8 } else { 0 };
            let mb_s = speed_mb_s(sizes, path, down, now_ms);
            return Some(DownloadInfo { name, pct, mb_s, steam: true });
        }
    }
    None
}

pub(super) fn scan_browser_downloads(sizes: &mut HashMap<PathBuf, (u64, u64)>, now_ms: u64) -> Option<DownloadInfo> {
    let profile = std::env::var_os("USERPROFILE")?;
    let dir = PathBuf::from(profile).join("Downloads");
    let entries = std::fs::read_dir(dir).ok()?;
    for ent in entries.flatten() {
        let path = ent.path();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "crdownload" | "part" | "tmp") { continue; }
        let Ok(meta) = ent.metadata() else { continue };
        let bytes = meta.len();
        let mb_s = speed_mb_s(sizes, path.clone(), bytes, now_ms);
        if mb_s <= 0.01 && bytes == 0 { continue; }
        let raw_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Download");
        let pct = ((bytes as f64 / (bytes as f64 + 8_000_000.0)) * 100.0).clamp(1.0, 99.0) as u8;
        return Some(DownloadInfo { name: raw_name.to_string(), pct, mb_s, steam: false });
    }
    None
}

fn speed_mb_s(sizes: &mut HashMap<PathBuf, (u64, u64)>, path: PathBuf, bytes: u64, now_ms: u64) -> f32 {
    if let Some(&(prev_b, prev_t)) = sizes.get(&path) {
        let dt_ms = now_ms.saturating_sub(prev_t);
        sizes.insert(path, (bytes, now_ms));
        if dt_ms > 200 && bytes >= prev_b {
            return (bytes - prev_b) as f32 / (dt_ms as f32 / 1000.0) / 1_048_576.0;
        }
    } else {
        sizes.insert(path, (bytes, now_ms));
    }
    0.0
}

pub(super) unsafe fn reg_device_in_use(subkey: &str) -> bool {
    check_consent_key(subkey) || check_consent_key(&format!(r"{subkey}\NonPackaged"))
}

unsafe fn check_consent_key(subkey: &str) -> bool {
    let mut hk = null_mut();
    if RegOpenKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, KEY_READ, &mut hk) != 0 { return false; }
    let (mut idx, mut active) = (0u32, false);
    loop {
        let (mut name, mut nlen) = ([0u16; 256], 256u32);
        if RegEnumKeyExW(hk, idx, name.as_mut_ptr(), &mut nlen, null_mut(), null_mut(), null_mut(), null_mut()) != 0 { break; }
        idx += 1;
        let child = String::from_utf16_lossy(&name[..nlen as usize]);
        if child.eq_ignore_ascii_case("NonPackaged") { continue; }
        let mut ck = null_mut();
        if RegOpenKeyExW(hk, wide(&child).as_ptr(), 0, KEY_READ, &mut ck) == 0 {
            let (mut val, mut sz, mut ty) = (0u64, 8u32, 0u32);
            if RegQueryValueExW(ck, wide("LastUsedTimeStop").as_ptr(), null(), &mut ty, (&mut val as *mut u64).cast(), &mut sz) == 0 && val == 0 {
                let (mut st, mut ssz) = (0u64, 8u32);
                if RegQueryValueExW(ck, wide("LastUsedTimeStart").as_ptr(), null(), &mut ty, (&mut st as *mut u64).cast(), &mut ssz) == 0 && st != 0 {
                    active = true;
                }
            }
            RegCloseKey(ck);
        }
        if active { break; }
    }
    RegCloseKey(hk);
    active
}

pub(super) unsafe fn process_running(exe_name: &str) -> bool {
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if snap == INVALID_HANDLE_VALUE { return false; }
    let mut entry: PROCESSENTRY32W = zeroed();
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut found = false;
    if Process32FirstW(snap, &mut entry) != 0 {
        loop {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe_name) { found = true; break; }
            if Process32NextW(snap, &mut entry) == 0 { break; }
        }
    }
    CloseHandle(snap);
    found
}
