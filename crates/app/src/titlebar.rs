//! Dark title bar, so the window frame matches a dark theme.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

/// Ask DWM to draw a dark or light title bar.
///
/// Windows before 1809 ignores the attribute; the failure is not fatal.
pub fn set_dark(hwnd: isize, dark: bool) {
    let hwnd = HWND(hwnd as *mut c_void);
    let value = BOOL(i32::from(dark));
    // SAFETY: `hwnd` is the live window handle and `value` outlives the call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const BOOL as *const c_void,
            size_of::<BOOL>() as u32,
        );
    }
}
