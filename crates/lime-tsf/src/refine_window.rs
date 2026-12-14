//! The hidden window that brings the neural engine's answers back to the STA thread.
//!
//! A message-only window belongs to the thread that created it, which is exactly
//! the thread the service lives on, so its procedure may touch the service's
//! state. The worker thread of `lime_client` only posts to it (see `refine_mail`).

use std::rc::Rc;
use std::sync::Arc;

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, HWND_MESSAGE,
    PostMessageW, RegisterClassExW, SetWindowLongPtrW, UnregisterClassW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WNDCLASSEXW,
};
use windows::core::{PCWSTR, Result, w};

use crate::dll::module_handle;
use crate::guard::guard;
use crate::refine_mail::Mailbox;

const CLASS_NAME: PCWSTR = w!("LIMEE.RefineWindow");
/// Answers are waiting in the mailbox.
const WM_ANSWERS: u32 = WM_APP + 1;

/// What the window procedure runs when answers are announced.
type OnMail = Rc<dyn Fn()>;

/// The state the window procedure reaches through `GWLP_USERDATA`.
struct Link {
    on_mail: OnMail,
}

pub struct RefineWindow {
    hwnd: HWND,
    mailbox: Arc<Mailbox>,
    /// Boxed so its address, stored in the window, never moves.
    _link: Box<Link>,
}

fn instance() -> HINSTANCE {
    let module = module_handle();
    if !module.is_invalid() {
        return module.into();
    }
    // The DLL's own handle is known only inside a loaded DLL; the unit tests run in an exe.
    // SAFETY: a null name asks for the handle of the calling process.
    unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map(Into::into)
        .unwrap_or_default()
}

/// Idempotent: the class is registered once per process, later calls see
/// `ERROR_CLASS_ALREADY_EXISTS`.
fn register_class() -> Result<()> {
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        hInstance: instance(),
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
    let _ = unsafe { UnregisterClassW(CLASS_NAME, Some(instance())) };
}

/// Posted by the mailbox from the worker thread. A failure means the window is gone
/// or the queue is full; either way the answer is not worth more effort.
pub fn post_answers(window: isize) -> bool {
    // SAFETY: posting to a handle that may be stale is harmless; the mailbox
    // stops posting before the window is destroyed.
    unsafe {
        PostMessageW(
            Some(HWND(window as *mut _)),
            WM_ANSWERS,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .is_ok()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != WM_ANSWERS {
        // SAFETY: default handling of a message we received unchanged.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    // SAFETY: GWLP_USERDATA is either 0 or the address of the boxed `Link`, which
    // `RefineWindow` zeroes before freeing. Both happen on this thread.
    let link = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Link).as_ref() };
    if let Some(link) = link {
        // Cloned: the handler may end up destroying this window (a COM call it makes can
        // run `Deactivate`), and the closure must outlive its own call.
        let on_mail = Rc::clone(&link.on_mail);
        let _ = guard(|| {
            on_mail();
            Ok(())
        });
    }
    LRESULT(0)
}

impl RefineWindow {
    /// Creates the window on the calling thread. `on_mail` runs on that thread
    /// whenever the mailbox announces answers.
    pub fn create(mailbox: Arc<Mailbox>, on_mail: OnMail) -> Result<Self> {
        register_class()?;
        // SAFETY: the class was registered above; a message-only window has no parent
        // window to outlive.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS_NAME,
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance()),
                None,
            )?
        };
        let link = Box::new(Link { on_mail });
        // SAFETY: `hwnd` is the window just created, on this thread; `link` is freed
        // only after `Drop` zeroes this slot.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(&*link) as isize);
        }
        mailbox.attach(hwnd.0 as isize);
        Ok(Self {
            hwnd,
            mailbox,
            _link: link,
        })
    }
}

impl Drop for RefineWindow {
    fn drop(&mut self) {
        // Stop posting first, then make the window deaf, then destroy it.
        self.mailbox.detach();
        // SAFETY: the window is ours; clearing the slot keeps the procedure from
        // reaching `link` after it is freed.
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0) };
        // SAFETY: destroying our own window; it fails harmlessly off the creating thread.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}
