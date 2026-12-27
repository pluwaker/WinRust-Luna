//! Safe photo asset storage (SHA-256 content-addressed copy) and Fill crop calculation.
use std::{io, path::{Path, PathBuf}};

use sha2::{Digest, Sha256};

use crate::style::write_atomic_bytes;

pub const MAX_PHOTO_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_PHOTO_PIXELS: u64 = 64_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Jpeg,
    Png,
    Webp,
}

impl ImageFormat {
    pub fn ext(&self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

/// Rejects empty IDs, traversal (`..`), path separators, drive colons, and control chars (B14).
pub fn is_safe_asset_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.contains("..")
        && !id.bytes().any(|b| b < 0x20 || b == 0x7F || matches!(b, b'/' | b'\\' | b':' | b'=' | b'\t'))
}

pub fn detect_image_magic(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        Some(ImageFormat::Jpeg)
    } else if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        Some(ImageFormat::Png)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else {
        None
    }
}

pub fn validate_dimensions(byte_len: usize, w: u32, h: u32) -> io::Result<()> {
    if byte_len == 0 || byte_len > MAX_PHOTO_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "photo byte size out of limits"));
    }
    let pixels = (w as u64).saturating_mul(h as u64);
    if w == 0 || h == 0 || pixels > MAX_PHOTO_PIXELS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "photo dimensions out of limits"));
    }
    Ok(())
}

/// Copies validated photo bytes into `<dir>/assets/<sha256>.<ext>` atomically without touching source (B05).
pub fn import_photo_bytes_in(dir: &Path, bytes: &[u8], dims: (u32, u32)) -> io::Result<String> {
    validate_dimensions(bytes.len(), dims.0, dims.1)?;
    let fmt = detect_image_magic(bytes)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unsupported image format"))?;
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest { hex.push_str(&format!("{b:02x}")); }
    let asset_id = format!("{hex}.{}", fmt.ext());
    let dest = dir.join("assets").join(&asset_id);
    if !dest.exists() { write_atomic_bytes(&dest, bytes)?; }
    Ok(asset_id)
}

pub fn import_photo_bytes(bytes: &[u8], dims: (u32, u32)) -> io::Result<String> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    import_photo_bytes_in(&d, bytes, dims)
}

pub fn asset_path(asset_id: &str) -> Option<PathBuf> {
    if !is_safe_asset_id(asset_id) { return None; }
    super::dir().map(|d| d.join("assets").join(asset_id))
}

/// Computes `[x, y, w, h]` source crop rect in Fill mode (`zoom` clamped `100..=300`, `crop_x/y` `0..=100`).
pub fn crop_source_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32, crop_x: u8, crop_y: u8, zoom: u16) -> [f32; 4] {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 { return [0.0, 0.0, src_w as f32, src_h as f32]; }
    let (sw, sh) = (src_w as f32, src_h as f32);
    let dst_aspect = dst_w as f32 / dst_h as f32;
    let src_aspect = sw / sh;
    let (base_w, base_h) = if src_aspect > dst_aspect { (sh * dst_aspect, sh) } else { (sw, sw / dst_aspect) };
    let z = zoom.clamp(100, 300) as f32 / 100.0;
    let cw = (base_w / z).min(sw);
    let ch = (base_h / z).min(sh);
    let x = ((sw - cw) * (crop_x.min(100) as f32 / 100.0)).max(0.0);
    let y = ((sh - ch) * (crop_y.min(100) as f32 / 100.0)).max(0.0);
    [x, y, cw, ch]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_safety_magic_and_dimensions() {
        assert!(is_safe_asset_id("deadbeef.jpg"));
        for bad in ["", "../a.jpg", "a/b.jpg", "a\\b.jpg", "C:a.jpg", "a\0b.jpg"] {
            assert!(!is_safe_asset_id(bad), "expected reject: {bad:?}");
        }
        assert_eq!(detect_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageFormat::Jpeg));
        assert_eq!(detect_image_magic(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]), Some(ImageFormat::Png));
        assert_eq!(detect_image_magic(b"RIFF1234WEBP"), Some(ImageFormat::Webp));
        assert_eq!(detect_image_magic(b"GIF89a"), None);
        assert!(validate_dimensions(100, 100, 100).is_ok());
        assert!(validate_dimensions(MAX_PHOTO_BYTES + 1, 10, 10).is_err());
        assert!(validate_dimensions(10, 10_000, 10_000).is_err());
    }

    #[test]
    fn b05_import_and_crop_fill_mode() {
        let d = std::env::temp_dir().join(format!("winrust-luna-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
        let id = import_photo_bytes_in(&d, &jpg, (800, 600)).unwrap();
        assert!(id.ends_with(".jpg") && id.len() == 68);
        assert_eq!(std::fs::read(d.join("assets").join(&id)).unwrap(), jpg);
        assert_eq!(import_photo_bytes_in(&d, &jpg, (800, 600)).unwrap(), id); // content-addressed
        let r = crop_source_rect(2000, 1000, 1000, 1000, 50, 50, 100);
        assert_eq!(r, [500.0, 0.0, 1000.0, 1000.0]);
        let zoomed = crop_source_rect(2000, 1000, 1000, 1000, 0, 100, 200);
        assert_eq!(zoomed, [0.0, 500.0, 500.0, 500.0]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
