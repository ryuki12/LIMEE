//! Draws a one-glyph icon ("あ" or "A") for the language bar, so no icon
//! resource has to be shipped.
//!
//! The glyph is drawn white on black with anti-aliasing; the brightness of each
//! pixel is then taken as its coverage and used as alpha for a flat foreground
//! colour, which gives a transparent icon in whatever colour the taskbar needs.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
    FF_DONTCARE, FW_NORMAL, GetDC, HBITMAP, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, ReleaseDC,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON,
};
use windows::core::{Error, Result, w};

/// Fallback when the system metric is unavailable.
const DEFAULT_ICON_SIZE: i32 = 16;
/// Glyph height as a fraction of the icon, leaving a margin around it.
const GLYPH_RATIO: f32 = 0.85;

/// Foreground for a dark or a light taskbar, as `0xRRGGBB`.
pub fn foreground(dark_taskbar: bool) -> u32 {
    if dark_taskbar { 0xFFFFFF } else { 0x1B1B1B }
}

/// Premultiplied `0xAARRGGBB` for a pixel with the given coverage.
pub fn pixel(coverage: u8, foreground: u32) -> u32 {
    let alpha = u32::from(coverage);
    let premultiply = |shift: u32| (((foreground >> shift) & 0xFF) * alpha + 127) / 255;
    (alpha << 24) | (premultiply(16) << 16) | (premultiply(8) << 8) | premultiply(0)
}

/// Per-pixel coverage of a white-on-black rendering.
fn coverage(pixel: u32) -> u8 {
    let channels = [pixel & 0xFF, (pixel >> 8) & 0xFF, (pixel >> 16) & 0xFF];
    channels.into_iter().max().unwrap_or(0) as u8
}

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: releases the DC obtained from `GetDC(None)`.
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: deletes the DC created by `CreateCompatibleDC`.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: deletes a bitmap this wrapper owns and that is no longer selected.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

fn dib_header(size: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            // Negative: top-down rows.
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn draw_glyph(dc: HDC, glyph: &str, size: i32) {
    let height = -((size as f32 * GLYPH_RATIO).round() as i32);
    let mut text: Vec<u16> = glyph.encode_utf16().collect();
    let mut area = RECT {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };
    // SAFETY: `dc` is a valid memory DC with a bitmap selected; the font is
    // selected only for the draw and deleted afterwards.
    unsafe {
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Yu Gothic UI"),
        );
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(dc, previous);
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
}

/// An icon showing `glyph`. The caller owns the returned `HICON` (the
/// language bar destroys it).
pub fn create_icon(glyph: &str, dark_taskbar: bool) -> Result<HICON> {
    // SAFETY: plain metric query.
    let size = match unsafe { GetSystemMetrics(SM_CXSMICON) } {
        0 => DEFAULT_ICON_SIZE,
        size => size,
    };
    // SAFETY: every GDI object created here is owned by a guard above or
    // deleted before returning; `bits` points into the DIB while it lives.
    unsafe {
        let screen = ScreenDc(GetDC(None));
        let memory = MemoryDc(CreateCompatibleDC(Some(screen.0)));
        let mut bits = std::ptr::null_mut();
        let color = Bitmap(CreateDIBSection(
            Some(memory.0),
            &dib_header(size),
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )?);
        if bits.is_null() {
            return Err(Error::from_thread());
        }
        let original = SelectObject(memory.0, HGDIOBJ(color.0.0));
        draw_glyph(memory.0, glyph, size);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size * size) as usize);
        let fg = foreground(dark_taskbar);
        for p in pixels.iter_mut() {
            *p = pixel(coverage(*p), fg);
        }
        SelectObject(memory.0, original);
        let mask = Bitmap(CreateBitmap(size, size, 1, 1, None));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask.0,
            hbmColor: color.0,
        };
        CreateIconIndirect(&info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_coverage_is_the_opaque_foreground() {
        assert_eq!(pixel(255, 0xFFFFFF), 0xFFFF_FFFF);
        assert_eq!(pixel(255, 0x1B1B1B), 0xFF1B_1B1B);
    }

    #[test]
    fn no_coverage_is_fully_transparent() {
        assert_eq!(pixel(0, 0xFFFFFF), 0);
    }

    #[test]
    fn partial_coverage_is_premultiplied() {
        let p = pixel(128, 0xFF0000);
        assert_eq!(p >> 24, 128);
        assert_eq!((p >> 16) & 0xFF, 128);
        assert_eq!((p >> 8) & 0xFF, 0);
    }

    #[test]
    fn coverage_is_the_brightest_channel() {
        assert_eq!(coverage(0x0000_0000), 0);
        assert_eq!(coverage(0x00FF_FFFF), 255);
        assert_eq!(coverage(0x0010_2030), 0x30);
    }

    #[test]
    fn foreground_follows_the_taskbar_theme() {
        assert_eq!(foreground(true), 0xFFFFFF);
        assert_ne!(foreground(false), 0xFFFFFF);
    }
}
