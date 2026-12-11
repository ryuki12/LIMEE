//! Direct2D / DirectWrite drawing of a candidate `Page`. Geometry and colours
//! come from `candidate_layout`; this file only turns them into draw calls.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_UNKNOWN, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::core::{PCWSTR, Result, w};

use crate::candidate_layout::{
    FONT_SIZE, FOOTER_FONT_SIZE, FOOTER_HEIGHT, NUMBER_GAP, NUMBER_WIDTH, PADDING_X, PADDING_Y,
    Page, Palette, ROW_HEIGHT, ROW_RADIUS, row_top,
};

const FONT_FAMILY: PCWSTR = w!("Yu Gothic UI");
const FONT_LOCALE: PCWSTR = w!("ja-jp");
/// A row wider than this is clipped; candidates are short phrases.
const MEASURE_MAX_WIDTH: f32 = 2000.0;
const BASE_DPI: f32 = 96.0;
/// `D2DERR_RECREATE_TARGET`: the device behind the render target was lost.
const D2DERR_RECREATE_TARGET: i32 = 0x8899_000Cu32 as i32;

/// Window size, device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

pub struct Renderer {
    dwrite: IDWriteFactory,
    d2d: ID2D1Factory,
    row_format: IDWriteTextFormat,
    footer_format: IDWriteTextFormat,
    target: Option<(HWND, ID2D1HwndRenderTarget)>,
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

impl Renderer {
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory creation; the interfaces are owned by `Self`.
        let (dwrite, d2d) = unsafe {
            (
                DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?,
                D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
            )
        };
        let row_format = Self::text_format(&dwrite, FONT_SIZE)?;
        let footer_format = Self::text_format(&dwrite, FOOTER_FONT_SIZE)?;
        // SAFETY: setters on a format this function owns.
        unsafe { footer_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)? };
        Ok(Self {
            dwrite,
            d2d,
            row_format,
            footer_format,
            target: None,
        })
    }

    fn text_format(dwrite: &IDWriteFactory, size: f32) -> Result<IDWriteTextFormat> {
        // SAFETY: arguments are valid constants; the factory is alive.
        unsafe {
            let format = dwrite.CreateTextFormat(
                FONT_FAMILY,
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                FONT_LOCALE,
            )?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(format)
        }
    }

    /// Width of each row's text in DIPs.
    pub fn measure(&self, page: &Page) -> Result<Vec<f32>> {
        page.rows
            .iter()
            .map(|row| {
                let text: Vec<u16> = row.text.encode_utf16().collect();
                // SAFETY: the layout is created and read within this call.
                unsafe {
                    let layout = self.dwrite.CreateTextLayout(
                        &text,
                        &self.row_format,
                        MEASURE_MAX_WIDTH,
                        ROW_HEIGHT,
                    )?;
                    let mut metrics = DWRITE_TEXT_METRICS::default();
                    layout.GetMetrics(&mut metrics)?;
                    Ok(metrics.widthIncludingTrailingWhitespace)
                }
            })
            .collect()
    }

    fn target_for(&mut self, hwnd: HWND, size: PixelSize) -> Result<&ID2D1HwndRenderTarget> {
        if self
            .target
            .as_ref()
            .is_some_and(|(bound, _)| *bound != hwnd)
        {
            self.target = None;
        }
        if self.target.is_none() {
            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_UNKNOWN,
                    alphaMode: D2D1_ALPHA_MODE_UNKNOWN,
                },
                dpiX: 0.0,
                dpiY: 0.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: size.width,
                    height: size.height,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: `hwnd` is a live window of this thread; both structs outlive the call.
            let target = unsafe { self.d2d.CreateHwndRenderTarget(&properties, &window)? };
            self.target = Some((hwnd, target));
        }
        let (_, target) = self
            .target
            .as_ref()
            .ok_or_else(windows::core::Error::empty)?;
        // SAFETY: resizing a target bound to a live window.
        unsafe {
            target.Resize(&D2D_SIZE_U {
                width: size.width,
                height: size.height,
            })?
        };
        Ok(target)
    }

    pub fn draw(
        &mut self,
        hwnd: HWND,
        page: &Page,
        palette: Palette,
        size: PixelSize,
        dpi: u32,
    ) -> Result<()> {
        let dpi = dpi.max(1) as f32;
        let target = self.target_for(hwnd, size)?.clone();
        let dip = (
            size.width as f32 * BASE_DPI / dpi,
            size.height as f32 * BASE_DPI / dpi,
        );
        // SAFETY: all drawing happens between BeginDraw and EndDraw on a target of this thread.
        let ended = unsafe {
            target.SetDpi(dpi, dpi);
            target.BeginDraw();
            let drawn = self.paint(&target, page, palette, dip);
            let ended = target.EndDraw(None, None);
            drawn.and(ended)
        };
        if let Err(error) = &ended
            && error.code().0 == D2DERR_RECREATE_TARGET
        {
            self.target = None;
        }
        ended
    }

    /// # Safety
    /// Must run between `BeginDraw` and `EndDraw` of `target`.
    // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
    unsafe fn paint(
        &self,
        target: &ID2D1HwndRenderTarget,
        page: &Page,
        palette: Palette,
        (width, height): (f32, f32),
    ) -> Result<()> {
        // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
        unsafe {
            target.Clear(Some(&color(palette.background)));
            let brush = target.CreateSolidColorBrush(&color(palette.text), None)?;
            self.draw_border(target, &brush, palette, (width, height));
            for (index, row) in page.rows.iter().enumerate() {
                self.draw_row(
                    target,
                    &brush,
                    palette,
                    row,
                    index == page.highlight,
                    (width, row_top(index)),
                );
            }
            if let Some(footer) = &page.footer {
                brush.SetColor(&color(palette.number));
                let top = height - PADDING_Y - FOOTER_HEIGHT;
                let rect = rect_f(PADDING_X, top, width - PADDING_X, top + FOOTER_HEIGHT);
                draw_text(target, footer, &self.footer_format, &rect, &brush);
            }
        }
        Ok(())
    }

    /// # Safety
    /// Must run between `BeginDraw` and `EndDraw` of `target`.
    // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
    unsafe fn draw_border(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        palette: Palette,
        (width, height): (f32, f32),
    ) {
        // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
        unsafe {
            brush.SetColor(&color(palette.border));
            // Half a unit inside, so the 1-unit stroke is not clipped by the window edge.
            target.DrawRectangle(
                &rect_f(0.5, 0.5, width - 0.5, height - 0.5),
                brush,
                1.0,
                None,
            );
        }
    }

    /// # Safety
    /// Must run between `BeginDraw` and `EndDraw` of `target`.
    // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
    unsafe fn draw_row(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        palette: Palette,
        row: &crate::candidate_layout::Row,
        selected: bool,
        (width, top): (f32, f32),
    ) {
        let bottom = top + ROW_HEIGHT;
        let band = rect_f(PADDING_X / 2.0, top, width - PADDING_X / 2.0, bottom);
        let text_left = PADDING_X + NUMBER_WIDTH + NUMBER_GAP;
        // SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
        unsafe {
            if selected {
                brush.SetColor(&color(palette.highlight));
                let rounded = D2D1_ROUNDED_RECT {
                    rect: band,
                    radiusX: ROW_RADIUS,
                    radiusY: ROW_RADIUS,
                };
                target.FillRoundedRectangle(&rounded, brush);
            }
            let (number_color, text_color) = if selected {
                (palette.highlight_text, palette.highlight_text)
            } else {
                (palette.number, palette.text)
            };
            brush.SetColor(&color(number_color));
            let number_rect = rect_f(PADDING_X, top, PADDING_X + NUMBER_WIDTH, bottom);
            draw_text(
                target,
                &row.number.to_string(),
                &self.row_format,
                &number_rect,
                brush,
            );
            brush.SetColor(&color(text_color));
            let text_rect = rect_f(text_left, top, width - PADDING_X, bottom);
            draw_text(target, &row.text, &self.row_format, &text_rect, brush);
        }
    }
}

fn rect_f(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

/// # Safety
/// Must run between `BeginDraw` and `EndDraw` of `target`.
// SAFETY: Direct2D/DirectWrite call on objects owned by this renderer.
unsafe fn draw_text(
    target: &ID2D1HwndRenderTarget,
    text: &str,
    format: &IDWriteTextFormat,
    rect: &D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: forwarded from this function's contract.
    unsafe {
        target.DrawText(
            &utf16,
            format,
            rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_split_into_unit_channels() {
        let c = color(0x2D6AE3);
        assert!((c.r - 45.0 / 255.0).abs() < 1e-6);
        assert!((c.g - 106.0 / 255.0).abs() < 1e-6);
        assert!((c.b - 227.0 / 255.0).abs() < 1e-6);
        assert_eq!(c.a, 1.0);
    }
}
