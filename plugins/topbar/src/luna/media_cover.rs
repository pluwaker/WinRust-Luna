//! Thumbnail stream reader and WIC transcode helper (WebP/JPEG/BMP/PNG -> PNG) for Luna media covers.

use windows::core::Interface;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapEncoder};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProps;
use windows::Storage::Streams::{DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream};

const MAX_COVER_BYTES: usize = 4 * 1024 * 1024;

fn is_png(b: &[u8]) -> bool { b.len() >= 8 && &b[0..8] == b"\x89PNG\r\n\x1a\n" }
fn is_jpeg(b: &[u8]) -> bool { b.len() >= 3 && b[0..3] == [0xFF, 0xD8, 0xFF] }

fn transcode_to_png(src: &IRandomAccessStream) -> Option<Vec<u8>> {
    let decoder = BitmapDecoder::CreateAsync(src).ok()?.join().ok()?;
    let bitmap = decoder.GetSoftwareBitmapAsync().ok()?.join().ok()?;
    let out = InMemoryRandomAccessStream::new().ok()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId().ok()?, &out).ok()?.join().ok()?;
    encoder.SetSoftwareBitmap(&bitmap).ok()?;
    encoder.FlushAsync().ok()?.join().ok()?;
    let size = out.Size().ok()? as usize;
    if size == 0 || size > MAX_COVER_BYTES { return None; }
    let reader = DataReader::CreateDataReader(&out.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()? as usize;
    let mut buf = vec![0u8; loaded];
    reader.ReadBytes(&mut buf).ok()?;
    is_png(&buf).then_some(buf)
}

fn transcode_bytes_to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mem = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&mem.GetOutputStreamAt(0).ok()?).ok()?;
    writer.WriteBytes(bytes).ok()?;
    writer.StoreAsync().ok()?.join().ok()?;
    writer.FlushAsync().ok()?.join().ok()?;
    let _ = writer.DetachStream();
    let _ = mem.Seek(0);
    mem.cast::<IRandomAccessStream>().ok().and_then(|s| transcode_to_png(&s))
}

/// Reads GSMTC thumbnail bytes and transcodes non-PNG formats (WebP, JPEG, BMP, etc.) to PNG via WIC.
pub(super) fn read_thumbnail_bytes(p: &MediaProps) -> Option<Vec<u8>> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > MAX_COVER_BYTES { return None; }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()? as usize;
    let mut buf = vec![0u8; loaded];
    reader.ReadBytes(&mut buf).ok()?;
    if buf.is_empty() { return None; }
    if is_png(&buf) { return Some(buf); }
    let _ = stream.Seek(0);
    stream.cast::<IRandomAccessStream>().ok().and_then(|s| transcode_to_png(&s))
        .or_else(|| transcode_bytes_to_png(&buf))
        .or_else(|| is_jpeg(&buf).then_some(buf))
}
