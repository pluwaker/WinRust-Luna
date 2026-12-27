//! Native photo picker (`IFileOpenDialog`) with bounded read, WIC dimension check, and safe import (B05).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{fs::File, io::Read, path::Path};
use winrust_common::{luna::assets, t, tf};
use windows::{
    Win32::{
        Foundation::HWND as WHWND,
        Graphics::Imaging::*,
        System::Com::*,
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, PCWSTR},
};
use windows_sys::Win32::Foundation::HWND;

pub(super) fn decode_wic_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > assets::MAX_PHOTO_BYTES { return None; }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let dec = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if assets::validate_dimensions(bytes.len(), w, h).is_err() { return None; }
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let stride = w.checked_mul(4)?;
        let total = (stride as usize).checked_mul(h as usize)?;
        let mut buf = vec![0u8; total];
        conv.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
        Some((w, h, buf))
    }
}

fn wic_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| t!("Не удалось инициализировать декодер изображений (WIC).", "Couldn't initialize image decoder (WIC).", tw: "無法初始化影像解碼器 (WIC)。").to_string())?;
        let stream = factory.CreateStream()
            .map_err(|_| t!("Не удалось прочитать изображение.", "Couldn't read image stream.", tw: "無法讀取影像串流。").to_string())?;
        stream.InitializeFromMemory(bytes)
            .map_err(|_| t!("Не удалось загрузить изображение в память.", "Couldn't load image into memory.", tw: "無法將影像載入記憶體。").to_string())?;
        let dec = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|_| t!("Файл повреждён или формат изображения не поддерживается.", "File is corrupted or image format isn't supported.", tw: "檔案已損毀或不支援該影像格式。").to_string())?;
        let frame = dec.GetFrame(0)
            .map_err(|_| t!("Не удалось прочитать кадр изображения.", "Couldn't read image frame.", tw: "無法讀取影像影格。").to_string())?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)
            .map_err(|_| t!("Не удалось определить размер изображения.", "Couldn't determine image dimensions.", tw: "無法取得影像尺寸。").to_string())?;
        Ok((w, h))
    }
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path)
        .map_err(|e| tf!("Не удалось открыть файл: {}", "Couldn't open file: {}", tw: "無法開啟檔案：{}", e))?;
    let meta = f.metadata().ok();
    if let Some(m) = meta {
        if m.len() > assets::MAX_PHOTO_BYTES as u64 {
            return Err(t!("Файл слишком большой (максимум 50 МиБ).", "File is too large (max 50 MiB).", tw: "檔案過大（上限 50 MiB）。").to_string());
        }
    }
    let mut bytes = Vec::new();
    f.by_ref().take(assets::MAX_PHOTO_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|e| tf!("Не удалось прочитать файл: {}", "Couldn't read file: {}", tw: "無法讀取檔案：{}", e))?;
    if bytes.is_empty() {
        return Err(t!("Выбран пустой файл.", "Selected file is empty.", tw: "所選檔案為空。").to_string());
    }
    if bytes.len() > assets::MAX_PHOTO_BYTES {
        return Err(t!("Файл слишком большой (максимум 50 МиБ).", "File is too large (max 50 MiB).", tw: "檔案過大（上限 50 MiB）。").to_string());
    }
    Ok(bytes)
}

unsafe fn open_dialog(owner: HWND) -> Option<std::path::PathBuf> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let label = HSTRING::from(t!("Изображения (*.jpg;*.jpeg;*.png;*.webp)", "Images (*.jpg;*.jpeg;*.png;*.webp)", tw: "影像 (*.jpg;*.jpeg;*.png;*.webp)"));
    let spec = HSTRING::from("*.jpg;*.jpeg;*.png;*.webp");
    let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }]);
    let title = HSTRING::from(t!("Выберите фото для виджета", "Choose a photo for the widget", tw: "選擇微件照片"));
    let _ = dialog.SetTitle(&title);
    dialog.Show(Some(WHWND(owner))).ok()?;
    let item = dialog.GetResult().ok()?;
    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = pw.to_string().ok();
    CoTaskMemFree(Some(pw.0.cast()));
    s.map(std::path::PathBuf::from)
}

fn validate_and_import(path: &Path) -> Result<String, String> {
    let bytes = read_bounded(path)?;
    if assets::detect_image_magic(&bytes).is_none() {
        return Err(t!("Поддерживаются только настоящие изображения JPEG, PNG или WEBP.", "Only valid JPEG, PNG, or WEBP images are supported.", tw: "僅支援有效的 JPEG、PNG 或 WEBP 影像。").to_string());
    }
    let (w, h) = wic_dimensions(&bytes)?;
    if (w as u64).saturating_mul(h as u64) > assets::MAX_PHOTO_PIXELS {
        return Err(t!("Изображение превышает лимит 64 МП.", "Image exceeds the 64 MP limit.", tw: "影像超過 6400 萬畫素限制。").to_string());
    }
    assets::import_photo_bytes(&bytes, (w, h))
        .map_err(|e| tf!("Не удалось импортировать фото: {}", "Couldn't import photo: {}", tw: "無法匯入照片：{}", e))
}

/// Opens native file picker, validates size/magic/dimensions, copies into `%APPDATA%\WinRust\luna\assets\`.
/// Original file is never modified or moved.
pub(crate) fn pick_and_import(owner: HWND) -> Option<String> {
    let path = unsafe { open_dialog(owner) }?;
    match validate_and_import(&path) {
        Ok(id) => Some(id),
        Err(msg) => {
            crate::warn(owner, &msg);
            None
        }
    }
}
