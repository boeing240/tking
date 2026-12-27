//! Window frame colors, so the title bar matches the terminal theme.

use std::ffi::c_void;
use std::mem::size_of;

use tking_vt_sys::Rgb;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::UI::Controls::MARGINS;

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

/// Paint the caption, the border and the caption text in the theme colors.
///
/// The default Windows 11 caption is a dithered material that reads as a
/// different shade from the terminal background; a flat caption color keeps
/// the whole window one surface. Windows before build 22000 ignores the
/// attributes; the failures are not fatal.
pub fn set_colors(hwnd: isize, background: Rgb, foreground: Rgb) {
    let hwnd = HWND(hwnd as *mut c_void);
    let background = colorref(background);
    let foreground = colorref(foreground);
    // SAFETY: `hwnd` is the live window handle and each value outlives its call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &background as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &background as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &foreground as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
    }
}

/// The `COLORREF` DWM expects: `0x00BBGGRR`.
fn colorref(rgb: Rgb) -> u32 {
    u32::from(rgb.r) | (u32::from(rgb.g) << 8) | (u32::from(rgb.b) << 16)
}

/// Ask DWM for rounded window corners (Windows 11); older Windows ignores it.
pub fn set_rounded(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut c_void);
    let preference = DWMWCP_ROUND;
    // SAFETY: `hwnd` is the live window handle and `preference` outlives the call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const DWM_WINDOW_CORNER_PREFERENCE as *const c_void,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

/// Give the frameless window the drop shadow and the 1px frame DWM draws for
/// a normal window; without it the window looks pasted onto the desktop.
pub fn set_shadow(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut c_void);
    let margins = MARGINS {
        cxLeftWidth: 1,
        cyTopHeight: 1,
        cxRightWidth: 1,
        cyBottomHeight: 1,
    };
    // SAFETY: `hwnd` is the live window handle and `margins` outlives the call.
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Ask DWM for the acrylic backdrop, or drop it.
///
/// The window has no redirection bitmap (`WS_EX_NOREDIRECTIONBITMAP`): the
/// swap chain's alpha makes it translucent and DWM draws the backdrop behind
/// it. Windows before 11 22H2 ignores the attribute.
pub fn set_blur(hwnd: isize, enabled: bool) {
    let hwnd = HWND(hwnd as *mut c_void);
    let kind: DWM_SYSTEMBACKDROP_TYPE = if enabled {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };
    // SAFETY: `hwnd` is the live window handle and `kind` outlives the call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const DWM_SYSTEMBACKDROP_TYPE as *const c_void,
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
    }
}
