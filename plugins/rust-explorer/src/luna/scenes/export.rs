//! Offscreen WIC PNG export for Luna background scenes and M5 verification shots (`C10`).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{path::Path, ptr};
use winrust_common::luna::audio_fft::SpectrumFrame;
use windows::{
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::HSTRING,
};

use super::{
    draw::resolve_colors, draw_extra::render_scene_frame, host::current_scene_meta,
};
use super::super::widgets::surface::Canvas;

pub(crate) fn save_scene_png(path: &Path) -> Result<(), String> {
    let (cfg, pid, dpi) = current_scene_meta();
    let (w, h) = (1280i32, 720i32);
    let c = Canvas::new(w, h, dpi).ok_or_else(|| "failed to allocate scene canvas".to_string())?;
    let colors = resolve_colors(&cfg.base, &pid, None, cfg.sensitivity_pct);
    render_scene_frame(&c, cfg.base.scene_id, &cfg, &SpectrumFrame::default(), 0.0, &colors, None);
    save_canvas_to_png(&c, path)
}

pub(crate) fn save_canvas_to_png(c: &Canvas, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let (w, h) = (c.w as u32, c.h as u32);
    let stride = w * 4;
    let len = (stride * h) as usize;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let src = std::slice::from_raw_parts(c.bits.cast::<u8>(), len);
        let mut bgra = vec![0u8; len];
        for i in (0..len).step_by(4) {
            let a = src[i + 3] as u32;
            bgra[i] = src[i].saturating_add(((15u32 * (255 - a) + 127) / 255) as u8);
            bgra[i + 1] = src[i + 1].saturating_add(((11u32 * (255 - a) + 127) / 255) as u8);
            bgra[i + 2] = src[i + 2].saturating_add(((10u32 * (255 - a) + 127) / 255) as u8);
            bgra[i + 3] = 255;
        }
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let stream = factory.CreateStream().map_err(|e| e.to_string())?;
        stream.InitializeFromFilename(&HSTRING::from(path.to_string_lossy().as_ref()), GENERIC_WRITE.0).map_err(|e| e.to_string())?;
        let enc = factory.CreateEncoder(&GUID_ContainerFormatPng, ptr::null()).map_err(|e| e.to_string())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache).map_err(|e| e.to_string())?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        enc.CreateNewFrame(&mut frame, ptr::null_mut()).map_err(|e| e.to_string())?;
        let frame = frame.ok_or_else(|| "missing WIC frame".to_string())?;
        frame.Initialize(None).map_err(|e| e.to_string())?;
        frame.SetSize(w, h).map_err(|e| e.to_string())?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).map_err(|e| e.to_string())?;
        frame.WritePixels(h, stride, &bgra).map_err(|e| e.to_string())?;
        frame.Commit().map_err(|e| e.to_string())?;
        enc.Commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}
