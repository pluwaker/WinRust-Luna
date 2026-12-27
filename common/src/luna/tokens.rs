//! Luna design tokens matching `tokens.json` and `luna05.json` (DIP at 96 DPI).

// Dark material palette (0xRRGGBB).
pub const CARD_BG: u32 = 0x17171A;
pub const CARD_ALPHA: u8 = 204; // 0.80
pub const SECONDARY_ALPHA: u8 = 235; // 0.92
pub const MENU_BG: u32 = 0x0D0E12;
pub const MENU_ALPHA: u8 = 240; // 0.94
pub const FG: u32 = 0xF5F5F7;
pub const MUTED: u32 = 0xC4C5CD;
pub const ACCENT: u32 = 0xFFBF39;
pub const ON_ACCENT: u32 = 0x161308;
pub const TODAY: u32 = 0xFF635B;
pub const SUCCESS: u32 = 0x44D688;
pub const OPAQUE_BG: u32 = 0x1A1B20;

// Dock metrics (DIP).
pub const DOCK_H: i32 = 58;
pub const DOCK_BOTTOM: i32 = 14;
pub const DOCK_RADIUS: i32 = 22;
pub const DOCK_SLOT: i32 = 44;
pub const DOCK_ICON: i32 = 32;
pub const DOCK_GAP: i32 = 2;

// Dynamic Island & top-right status capsule metrics (DIP).
pub const ISLAND_H: i32 = 40;
pub const ISLAND_MIN_W: i32 = 224;
pub const ISLAND_MAX_W: i32 = 304;
pub const SYS_CAP_H: i32 = 40;
pub const SYS_CAP_TOP: i32 = 12;
pub const SYS_CAP_RIGHT: i32 = 20;

// Dual-edge work-area reserves and widget corner radius (DIP).
pub const TOP_RESERVE: i32 = 64;
pub const BOTTOM_RESERVE: i32 = 80;
pub const WIDGET_RADIUS: i32 = 24;

/// Converts `0xRRGGBB` to Win32 BGR `COLORREF` (`0x00BBGGRR`).
pub const fn colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    r | (g << 8) | (b << 16)
}

/// Packs `0xRRGGBB` with alpha into `0xAARRGGBB`.
pub const fn argb(rgb: u32, a: u8) -> u32 {
    ((a as u32) << 24) | (rgb & 0x00FF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversions_match_win32_layouts() {
        assert_eq!(colorref(ACCENT), 0x0039_BFFF);
        assert_eq!(colorref(TODAY), 0x005B_63FF);
        assert_eq!(colorref(CARD_BG), 0x001A_1717);
        assert_eq!(argb(CARD_BG, CARD_ALPHA), 0xCC17_171A);
        assert_eq!(argb(MENU_BG, MENU_ALPHA), 0xF00D_0E12);
        assert_eq!(argb(0xFF00_1122, 0x80), 0x8000_1122);
    }
}
