//! The candidate popup: a Win32 window that never takes focus, owned by the
//! window of the document being edited. Everything it shows comes from
//! `candidate_layout::Page`; drawing is in `candidate_render`.
//!
//! The IME lives inside other people's processes, so nothing here changes
//! process-wide state (DPI awareness, for one). The DPI comes from the owner
//! window, which is whatever the host decided it should be.

use std::cell::RefCell;

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, ValidateRect,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW,
    IsWindowVisible, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow, UnregisterClassW, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use crate::candidate_layout::{Page, Palette, palette, place, scale, window_size};
use crate::candidate_render::{PixelSize, Renderer};
use crate::dll::module_handle;
use crate::theme::apps_use_dark_theme;

const CLASS_NAME: PCWSTR = w!("LIMEE.CandidateWindow");
const DEFAULT_DPI: u32 = 96;
/// `DWMWA_WINDOW_CORNER_PREFERENCE` takes a 4-byte enum.
const CORNER_PREFERENCE_SIZE: u32 = 4;

/// What the window procedure needs to repaint without the caller's help.
struct Painted {
    renderer: Renderer,
    page: Page,
    palette: Palette,
    dpi: u32,
}

pub struct CandidateWindow {
    /// The popup and the owner it was created for.
    hwnd: Option<(HWND, HWND)>,
    /// Boxed so its address, stored in the window, never moves.
    painted: Box<RefCell<Option<Painted>>>,
}

impl Default for CandidateWindow {
    fn default() -> Self {
        Self {
            hwnd: None,
            painted: Box::new(RefCell::new(None)),
        }
    }
}

/// Idempotent: the class is registered once per process, later calls see
/// `ERROR_CLASS_ALREADY_EXISTS`.
fn register_class() -> Result<()> {
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
        lpfnWndProc: Some(window_proc),
        hInstance: module_handle().into(),
        // SAFETY: loading a stock cursor needs no module handle.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    // SAFETY: `class` is fully initialised and the window procedure is `extern "system"`.
    if unsafe { RegisterClassExW(&class) } == 0 {
        // SAFETY: reads the calling thread's last error, set by the call above.
        if unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

/// Called when the DLL is unloaded. Fails harmlessly if windows of the class
/// still exist or the class was never registered.
pub fn unregister_class() {
    // SAFETY: plain call; the result is irrelevant at unload time.
    let _ = unsafe { UnregisterClassW(CLASS_NAME, Some(module_handle().into())) };
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // Clicks fall through to the window below; v1 has no mouse support.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            // SAFETY: GWLP_USERDATA is either 0 or the address of the boxed
            // `RefCell` that `CandidateWindow` clears before freeing.
            let cell = unsafe {
                (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Option<Painted>>).as_ref()
            };
            if let Some(cell) = cell
                && let Ok(mut painted) = cell.try_borrow_mut()
                && let Some(p) = painted.as_mut()
            {
                let size = client_size(hwnd);
                // A failed repaint leaves the old pixels; the next update redraws.
                let _ = p.renderer.draw(hwnd, &p.page, p.palette, size, p.dpi);
            }
            // SAFETY: validates this window's whole client area.
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            LRESULT(0)
        }
        // SAFETY: default handling of a message we received unchanged.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn client_size(hwnd: HWND) -> PixelSize {
    let mut rect = RECT::default();
    // SAFETY: `rect` outlives the call. On failure the rect stays empty.
    let _ = unsafe { GetClientRect(hwnd, &mut rect) };
    PixelSize {
        width: (rect.right - rect.left).max(0) as u32,
        height: (rect.bottom - rect.top).max(0) as u32,
    }
}

/// The owner's DPI is the one the host chose for the document's window.
fn window_dpi(owner: HWND, popup: HWND) -> u32 {
    // SAFETY: both calls tolerate any handle and return 0 for an invalid one.
    let dpi = unsafe { GetDpiForWindow(owner) };
    let dpi = if dpi == 0 {
        unsafe { GetDpiForWindow(popup) }
    } else {
        dpi
    };
    if dpi == 0 { DEFAULT_DPI } else { dpi }
}

fn work_area_near(anchor: &RECT) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is set; `anchor` is a valid rectangle.
    let found = unsafe {
        let monitor = MonitorFromRect(anchor, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if found {
        info.rcWork
    } else {
        // No monitor information: do not constrain the window.
        RECT {
            left: i32::MIN / 2,
            top: i32::MIN / 2,
            right: i32::MAX / 2,
            bottom: i32::MAX / 2,
        }
    }
}

impl CandidateWindow {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows `page` under `anchor` (screen coordinates, the text it belongs to).
    /// Returns an error only for UI trouble; callers treat that as "no popup".
    pub fn show(&mut self, owner: HWND, anchor: RECT, page: &Page) -> Result<()> {
        let hwnd = self.ensure_window(owner)?;
        let dpi = window_dpi(owner, hwnd);
        let renderer = self.take_renderer()?;
        let widths = renderer.measure(page)?;
        let (width_dip, height_dip) = window_size(&widths, page.footer.is_some());
        let size = PixelSize {
            width: scale(width_dip, dpi) as u32,
            height: scale(height_dip, dpi) as u32,
        };
        let at = place(
            anchor,
            (size.width as i32, size.height as i32),
            work_area_near(&anchor),
        );
        // The renderer moves into the cell so WM_PAINT can use it.
        *self.painted.borrow_mut() = Some(Painted {
            renderer,
            page: page.clone(),
            palette: palette(apps_use_dark_theme()),
            dpi,
        });
        // SAFETY: `hwnd` is a live window created by this object.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                at.x,
                at.y,
                size.width as i32,
                size.height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        self.redraw(hwnd, size)
    }

    fn take_renderer(&self) -> Result<Renderer> {
        match self.painted.borrow_mut().take() {
            Some(painted) => Ok(painted.renderer),
            None => Renderer::new(),
        }
    }

    fn redraw(&self, hwnd: HWND, size: PixelSize) -> Result<()> {
        let mut painted = self.painted.borrow_mut();
        let Some(p) = painted.as_mut() else {
            return Ok(());
        };
        p.renderer.draw(hwnd, &p.page, p.palette, size, p.dpi)
    }

    pub fn hide(&mut self) {
        let Some((hwnd, _)) = self.hwnd else { return };
        // SAFETY: `hwnd` is a live window created by this object.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    fn ensure_window(&mut self, owner: HWND) -> Result<HWND> {
        if let Some((hwnd, current_owner)) = self.hwnd {
            if current_owner == owner {
                return Ok(hwnd);
            }
            self.destroy();
        }
        register_class()?;
        // SAFETY: the class is registered; `owner` is the document's window or null.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                Some(owner),
                None,
                Some(module_handle().into()),
                None,
            )?
        };
        let cell: *const RefCell<Option<Painted>> = &*self.painted;
        // SAFETY: the pointer stays valid until `destroy` clears it.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell as isize) };
        let preference = DWMWCP_ROUND;
        // SAFETY: a 4-byte enum value, as the attribute requires. Older Windows
        // rejects the attribute; square corners are fine there.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const preference).cast(),
                CORNER_PREFERENCE_SIZE,
            )
        };
        self.hwnd = Some((hwnd, owner));
        Ok(hwnd)
    }

    fn destroy(&mut self) {
        if let Some((hwnd, _)) = self.hwnd.take() {
            // Detach first: if destruction fails (another thread), the window
            // procedure must not reach a cell that is about to go away.
            // SAFETY: clearing our own window's user data, then destroying it.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
            }
        }
        *self.painted.borrow_mut() = None;
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        self.destroy();
    }
}
