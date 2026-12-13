//! F12 screenshots: with `LARP_SCREENSHOT_DIR=<folder>`, F12 saves the
//! picture shown (the title's frame with its HUD, without the layer's F9 and
//! F10 panels) at full size as `jlvi-YYYYMMDD-HHMMSS.png` in that folder.
//! Unset (the default in JLVI), F12 is not taken and nothing changes.
//!
//! The frame of a screenshot is copied to a readback buffer at its present
//! (`host`, the path `capture` uses) and shown without frame generation's
//! pictures in front of it; its rows are taken from the buffer there, and
//! the picture is made and written by a thread of its own, one at a time, to
//! a `.part` file renamed when whole. 8-bit, 10-bit (HDR10, as is) and
//! 16-bit float (scRGB, to sRGB) back buffers are read.
//!
//! Ported from MiniXS v2.1.2 (Androtim, `crates/larp-gpu/src/capture.rs`
//! screenshots, GPL-3.0-or-later); MiniXS saves to
//! `%LOCALAPPDATA%\victory\screenshots` when the variable is unset.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Presses closer than this to the last taken are one.
const COOLDOWN_MS: u64 = 250;

/// The folder `LARP_SCREENSHOT_DIR` names (not empty); `None`: F12 does nothing.
pub fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER.get_or_init(|| folder_of(std::env::var_os("LARP_SCREENSHOT_DIR"))).as_ref()
}

fn folder_of(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.to_string_lossy().trim().is_empty()).map(PathBuf::from)
}

/// Whether F12 takes screenshots this run.
pub fn on() -> bool {
    folder().is_some()
}

static REQUESTED: AtomicBool = AtomicBool::new(false);
/// When the last request was taken (ms since [`epoch`]), `u64::MAX` before any.
static LAST_MS: AtomicU64 = AtomicU64::new(u64::MAX);
/// A picture is being made and written.
static WRITING: AtomicBool = AtomicBool::new(false);

fn epoch() -> &'static std::time::Instant {
    static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
    EPOCH.get_or_init(std::time::Instant::now)
}

/// A request at `now_ms`: taken unless one waits or the last was taken less
/// than [`COOLDOWN_MS`] ago.
fn request_at(requested: &AtomicBool, last_ms: &AtomicU64, now_ms: u64) -> bool {
    if requested.load(Ordering::Acquire) {
        return false;
    }
    let prev = last_ms.load(Ordering::Acquire);
    if prev != u64::MAX && now_ms.saturating_sub(prev) < COOLDOWN_MS {
        return false;
    }
    if last_ms.compare_exchange(prev, now_ms, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return false;
    }
    !requested.swap(true, Ordering::AcqRel)
}

/// F12 was pressed (`larp_hle`'s input): the next present is saved.
pub fn request() -> bool {
    if !on() {
        return false;
    }
    let taken = request_at(&REQUESTED, &LAST_MS, epoch().elapsed().as_millis() as u64);
    if taken {
        tracing::debug!("screenshot: asked for (F12)");
    }
    taken
}

/// At a present: whether its frame is to be saved (takes the request).
pub(crate) fn take_request() -> bool {
    REQUESTED.swap(false, Ordering::AcqRel)
}

fn bytes_per_pixel(format: DXGI_FORMAT) -> Option<usize> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM
        | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        | DXGI_FORMAT_B8G8R8A8_UNORM
        | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        | DXGI_FORMAT_R10G10B10A2_UNORM => Some(4),
        DXGI_FORMAT_R16G16B16A16_FLOAT => Some(8),
        _ => None,
    }
}

fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    sign * match exp {
        0 => man * 2f32.powi(-24),
        31 => {
            if man == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    }
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The PNG's filtered rows (a 0 filter byte, then RGB) of `height` rows of
/// `format` pixels `pitch` bytes apart; `None` for a format not read or
/// rows too short.
fn rgb_rows(width: u32, height: u32, pitch: usize, format: DXGI_FORMAT, rows: &[u8]) -> Option<Vec<u8>> {
    let bpp = bytes_per_pixel(format)?;
    let row_bytes = (width as usize).checked_mul(bpp)?;
    if width == 0 || height == 0 || pitch < row_bytes {
        return None;
    }
    let needed = (height as usize - 1).checked_mul(pitch)?.checked_add(row_bytes)?;
    if rows.len() < needed {
        return None;
    }
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let row = &rows[y * pitch..y * pitch + row_bytes];
        match format {
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => {
                for p in row.chunks_exact(4) {
                    raw.extend_from_slice(&p[..3]);
                }
            }
            DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => {
                for p in row.chunks_exact(4) {
                    raw.extend_from_slice(&[p[2], p[1], p[0]]);
                }
            }
            DXGI_FORMAT_R10G10B10A2_UNORM => {
                for p in row.chunks_exact(4) {
                    let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                    let c = |shift: u32| ((((v >> shift) & 0x3ff) * 255 + 511) / 1023) as u8;
                    raw.extend_from_slice(&[c(0), c(10), c(20)]);
                }
            }
            _ => {
                for p in row.chunks_exact(8) {
                    let c = |i: usize| linear_to_srgb_u8(half(u16::from_le_bytes([p[i], p[i + 1]])));
                    raw.extend_from_slice(&[c(0), c(2), c(4)]);
                }
            }
        }
    }
    Some(raw)
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

/// An 8-bit RGB PNG of [`rgb_rows`]' rows.
fn png(width: u32, height: u32, raw: &[u8]) -> Option<Vec<u8>> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, rc) = zlib_rs::compress_slice(&mut compressed, raw, zlib_rs::DeflateConfig::new(3));
    if rc != zlib_rs::ReturnCode::Ok {
        return None;
    }
    chunk(&mut png, b"IDAT", idat);
    chunk(&mut png, b"IEND", &[]);
    Some(png)
}

/// The local time as `YYYYMMDD-HHMMSS`.
fn stamp() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = SYSTEMTIME::default();
    // SAFETY: a structure of ours to fill.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Writes `png` as `jlvi-<stamp>.png` in `dir` (`-1`, `-2`... when taken),
/// through a `.part` file renamed when whole.
fn write_to(dir: &Path, stamp: &str, png: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    for n in 0..10_000u32 {
        let stem = if n == 0 { format!("jlvi-{stamp}") } else { format!("jlvi-{stamp}-{n}") };
        let path = dir.join(format!("{stem}.png"));
        let part = dir.join(format!("{stem}.png.part"));
        if path.exists() || part.exists() {
            continue;
        }
        let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = file.write_all(png).and_then(|()| file.flush());
        drop(file);
        if let Err(e) = written.and_then(|()| std::fs::rename(&part, &path)) {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        return Ok(path);
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "too many screenshots in the same second"))
}

/// Saves a frame read back at its present (`capture::read_back`; the copy
/// has run): the rows are taken now, the picture made and written by a
/// thread of its own. Dropped, with a line in the log, while one is written.
pub(crate) fn save(buffer: &ID3D12Resource, footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
    let Some(dir) = folder().cloned() else { return };
    let f = footprint.Footprint;
    if bytes_per_pixel(f.Format).is_none() {
        tracing::warn!(format = f.Format.0, "screenshot: not saved, the back buffer's format is not read");
        return;
    }
    if WRITING.swap(true, Ordering::AcqRel) {
        tracing::warn!("screenshot: not saved, the last one is still being written");
        return;
    }
    let len = f.RowPitch as usize * f.Height as usize;
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished (the present's list was waited for); the
    // mapping spans the footprint's rows.
    let rows = unsafe {
        if buffer.Map(0, None, Some(&mut data)).is_err() || data.is_null() {
            WRITING.store(false, Ordering::Release);
            tracing::warn!("screenshot: not saved, the readback buffer does not map");
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), len).to_vec();
        buffer.Unmap(0, None);
        rows
    };
    let (width, height, pitch, format) = (f.Width, f.Height, f.RowPitch as usize, f.Format);
    let stamp = stamp();
    let write = move || {
        let made = rgb_rows(width, height, pitch, format, &rows).and_then(|raw| png(width, height, &raw));
        match made {
            None => tracing::warn!(format = format.0, width, height, "screenshot: not saved, the picture was not made"),
            Some(png) => match write_to(&dir, &stamp, &png) {
                Ok(path) => tracing::info!(path = %path.display(), width, height, "screenshot: saved (F12)"),
                Err(e) => tracing::warn!(error = %e, dir = %dir.display(), "screenshot: not saved"),
            },
        }
        WRITING.store(false, Ordering::Release);
    };
    if let Err(e) = std::thread::Builder::new().name("screenshot".into()).spawn(write) {
        WRITING.store(false, Ordering::Release);
        tracing::warn!(error = %e, "screenshot: not saved, no thread for it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_is_off_without_a_folder() {
        assert_eq!(folder_of(None), None);
        assert_eq!(folder_of(Some("".into())), None);
        assert_eq!(folder_of(Some("  ".into())), None);
        assert_eq!(folder_of(Some(r"D:\Shots".into())), Some(PathBuf::from(r"D:\Shots")));
    }

    #[test]
    fn screenshot_requests_are_coalesced_and_spaced() {
        let requested = AtomicBool::new(false);
        let last = AtomicU64::new(u64::MAX);
        assert!(request_at(&requested, &last, 1_000));
        assert!(!request_at(&requested, &last, 2_000), "one waits");
        assert!(requested.swap(false, Ordering::AcqRel));
        assert!(!request_at(&requested, &last, 1_100), "inside the cooldown");
        assert!(request_at(&requested, &last, 1_000 + COOLDOWN_MS));
    }

    #[test]
    fn screenshot_rows_of_each_back_buffer_format() {
        // Two pixels a row, two rows, 4 bytes of padding a row.
        let bgra = [10, 20, 30, 255, 40, 50, 60, 255, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 9];
        let raw = rgb_rows(2, 2, 12, DXGI_FORMAT_B8G8R8A8_UNORM, &bgra).unwrap();
        assert_eq!(raw, [0, 30, 20, 10, 60, 50, 40, 0, 3, 2, 1, 7, 6, 5]);
        let rgba = rgb_rows(2, 2, 12, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, &bgra).unwrap();
        assert_eq!(rgba, [0, 10, 20, 30, 40, 50, 60, 0, 1, 2, 3, 5, 6, 7]);
        // 10-bit: full red.
        let r10 = 0x3ffu32.to_le_bytes();
        assert_eq!(rgb_rows(1, 1, 4, DXGI_FORMAT_R10G10B10A2_UNORM, &r10).unwrap(), [0, 255, 0, 0]);
        // 16-bit float: 1.0, 0.0, 0.5 linear.
        let fp: Vec<u8> = [0x3c00u16, 0, 0x3800, 0x3c00].iter().flat_map(|h| h.to_le_bytes()).collect();
        assert_eq!(rgb_rows(1, 1, 8, DXGI_FORMAT_R16G16B16A16_FLOAT, &fp).unwrap(), [0, 255, 0, 188]);
        // Formats not read, short rows, a pitch under a row.
        assert!(rgb_rows(1, 1, 4, DXGI_FORMAT_R32_FLOAT, &[0; 4]).is_none());
        assert!(rgb_rows(2, 2, 12, DXGI_FORMAT_B8G8R8A8_UNORM, &bgra[..19]).is_none());
        assert!(rgb_rows(2, 1, 4, DXGI_FORMAT_B8G8R8A8_UNORM, &bgra).is_none());
    }

    #[test]
    fn screenshot_png_is_whole_and_named_once() {
        let raw = rgb_rows(1, 1, 4, DXGI_FORMAT_B8G8R8A8_UNORM, &[1, 2, 3, 4]).unwrap();
        let png = png(1, 1, &raw).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        let dir = std::env::temp_dir().join(format!("jlvi-screenshot-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = write_to(&dir, "20261212-120000", &png).unwrap();
        let second = write_to(&dir, "20261212-120000", &png).unwrap();
        assert_eq!(first.file_name().unwrap(), "jlvi-20261212-120000.png");
        assert_eq!(second.file_name().unwrap(), "jlvi-20261212-120000-1.png");
        assert_eq!(std::fs::read(&first).unwrap(), png);
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().path().to_string_lossy().ends_with(".part")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
