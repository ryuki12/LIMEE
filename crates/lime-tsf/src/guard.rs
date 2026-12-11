//! Panic firewall for every function Windows calls into this DLL.
//!
//! A panic unwinding out of an `extern "system"` function aborts the process,
//! and this DLL lives inside the user's applications. Each COM entry point
//! therefore runs its body through one of these helpers, which turn a panic
//! into an error code (or "key not eaten") after running a recovery step.

use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::E_FAIL;
use windows::core::{BOOL, Error, HRESULT, Result};

/// Runs `f`; on panic runs `recover` and returns `None`.
fn catch<T>(recover: impl FnOnce(), f: impl FnOnce() -> Result<T>) -> Option<Result<T>> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => Some(result),
        Err(_) => {
            // A panicking recovery must not escape either.
            let _ = catch_unwind(AssertUnwindSafe(recover));
            None
        }
    }
}

/// A panic in `f` becomes `E_FAIL`.
pub fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    guard_recovering(|| {}, f)
}

/// Like [`guard`], and `recover` runs after a panic so the next call starts clean.
pub fn guard_recovering<T>(recover: impl FnOnce(), f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch(recover, f).unwrap_or_else(|| Err(Error::from(E_FAIL)))
}

/// For key handlers: a panic means "key not eaten" so the keystroke reaches the app.
pub fn guard_key(recover: impl FnOnce(), f: impl FnOnce() -> Result<BOOL>) -> Result<BOOL> {
    catch(recover, f).unwrap_or(Ok(BOOL::from(false)))
}

/// For `HRESULT`-returning DLL exports; a panic becomes `E_FAIL`.
pub fn guard_hresult(f: impl FnOnce() -> Result<()>) -> HRESULT {
    guard(f).into()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows::Win32::Foundation::{E_ABORT, E_FAIL, S_OK};
    use windows::core::Error;

    use super::*;

    #[test]
    fn normal_result_passes_through() {
        assert_eq!(guard(|| Ok(7)).unwrap(), 7);
        assert_eq!(
            guard::<()>(|| Err(Error::from(E_ABORT)))
                .unwrap_err()
                .code(),
            E_ABORT
        );
    }

    #[test]
    fn panic_becomes_e_fail() {
        let result = guard::<()>(|| panic!("boom"));
        assert_eq!(result.unwrap_err().code(), E_FAIL);
    }

    #[test]
    fn recovery_runs_only_after_a_panic() {
        let recovered = Cell::new(0);
        let _ = guard_recovering(|| recovered.set(recovered.get() + 1), || Ok(()));
        assert_eq!(recovered.get(), 0);
        let _ = guard_recovering(
            || recovered.set(recovered.get() + 1),
            || -> Result<()> { panic!() },
        );
        assert_eq!(recovered.get(), 1);
    }

    #[test]
    fn panicking_recovery_is_contained() {
        let result = guard_recovering(|| panic!("again"), || -> Result<()> { panic!("first") });
        assert_eq!(result.unwrap_err().code(), E_FAIL);
    }

    #[test]
    fn panicking_key_handler_does_not_eat_the_key() {
        let eaten = guard_key(|| {}, || panic!("boom")).unwrap();
        assert!(!eaten.as_bool());
        let eaten = guard_key(|| {}, || Ok(BOOL::from(true))).unwrap();
        assert!(eaten.as_bool());
    }

    #[test]
    fn hresult_wrapper_maps_ok_error_and_panic() {
        assert_eq!(guard_hresult(|| Ok(())), S_OK);
        assert_eq!(guard_hresult(|| Err(Error::from(E_ABORT))), E_ABORT);
        assert_eq!(guard_hresult(|| panic!("boom")), E_FAIL);
    }
}
