//! Unit tests for the pure-Rust QR decoder using synthesized Version 1 QR matrices.

use super::qr::{decode_bgra, is_function_for_test, mask_bit_for_test};

fn build_v1_qr_bgra(payload: &[u8], mask: u8, scale: usize) -> (i32, i32, Vec<u8>) {
    let n = 21usize;
    let mut g = vec![0u8; n * n];
    let set = |g: &mut [u8], r: usize, c: usize, v: u8| { g[r * n + c] = v; };
    for &(or, oc) in &[(0, 0), (0, n - 7), (n - 7, 0)] {
        for dr in 0..7 { for dc in 0..7 {
            let dark = dr == 0 || dr == 6 || dc == 0 || dc == 6 || ((2..=4).contains(&dr) && (2..=4).contains(&dc));
            set(&mut g, or + dr, oc + dc, dark as u8);
        } }
    }
    for i in 8..n - 8 { set(&mut g, 6, i, (i % 2 == 0) as u8); set(&mut g, i, 6, (i % 2 == 0) as u8); }
    set(&mut g, n - 8, 8, 1);

    const FMT_L: [u16; 8] = [0x77C4, 0x72F3, 0x7DAA, 0x789D, 0x662F, 0x6318, 0x6C41, 0x6976];
    let fmt = FMT_L[mask as usize & 7];
    let coords = [(8,0),(8,1),(8,2),(8,3),(8,4),(8,5),(8,7),(8,8),(7,8),(5,8),(4,8),(3,8),(2,8),(1,8),(0,8)];
    for (i, &(r, c)) in coords.iter().enumerate() {
        set(&mut g, r, c, ((fmt >> (14 - i)) & 1) as u8);
    }

    let mut bits = Vec::new();
    let push_bits = |bits: &mut Vec<u8>, v: u32, count: usize| {
        for i in (0..count).rev() { bits.push(((v >> i) & 1) as u8); }
    };
    push_bits(&mut bits, 0b0100, 4);
    push_bits(&mut bits, payload.len() as u32, 8);
    for &b in payload { push_bits(&mut bits, b as u32, 8); }
    push_bits(&mut bits, 0, 4);
    while bits.len() < 19 * 8 { bits.push(0); }

    let mut bi = 0usize;
    let mut col = n as i32 - 1;
    let mut up = true;
    while col > 0 {
        if col == 6 { col -= 1; }
        for step in 0..n {
            let r = if up { n - 1 - step } else { step };
            for off in 0..2 {
                let c = (col - off) as usize;
                if !is_function_for_test(n, 1, r, c) && bi < bits.len() {
                    set(&mut g, r, c, bits[bi] ^ (mask_bit_for_test(mask, r, c) as u8));
                    bi += 1;
                }
            }
        }
        up = !up; col -= 2;
    }

    let pad = 4usize;
    let side = (n + pad * 2) * scale;
    let mut bgra = vec![255u8; side * side * 4];
    for y in 0..side { for x in 0..side {
        let mr = (y / scale).checked_sub(pad);
        let mc = (x / scale).checked_sub(pad);
        let dark = matches!((mr, mc), (Some(r), Some(c)) if r < n && c < n && g[r * n + c] == 1);
        let v = if dark { 0u8 } else { 255u8 };
        let o = (y * side + x) * 4;
        bgra[o] = v; bgra[o + 1] = v; bgra[o + 2] = v; bgra[o + 3] = 255;
    } }
    (side as i32, side as i32, bgra)
}

#[test]
fn decodes_v1_byte_mode_qr_for_masks_0_and_3() {
    let url = "https://win.rs";
    for mask in [0u8, 3] {
        let (w, h, px) = build_v1_qr_bgra(url.as_bytes(), mask, 4);
        assert_eq!(decode_bgra(w, h, &px).as_deref(), Some(url), "failed for mask {mask}");
    }
    let blank = vec![255u8; 120 * 120 * 4];
    assert_eq!(decode_bgra(120, 120, &blank), None);
}
