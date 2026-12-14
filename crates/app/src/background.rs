//! Decode the configured background picture with Windows Imaging Component.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use tking_vt_sys::Image;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::PCWSTR;

/// Load the first frame of `path` (PNG, JPEG, BMP or GIF) as RGBA8 pixels.
pub fn load(path: &Path) -> Result<Image, String> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: the COM apartment is initialized on the UI thread and every
    // interface pointer is kept alive for the call that uses it.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|err| format!("WIC factory: {err}"))?;
        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|err| format!("cannot open {}: {err}", path.display()))?;
        let frame = decoder
            .GetFrame(0)
            .map_err(|err| format!("cannot decode {}: {err}", path.display()))?;
        let converter = factory
            .CreateFormatConverter()
            .map_err(|err| format!("WIC converter: {err}"))?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|err| format!("cannot convert {}: {err}", path.display()))?;
        let mut width = 0u32;
        let mut height = 0u32;
        converter
            .GetSize(&mut width, &mut height)
            .map_err(|err| format!("cannot size {}: {err}", path.display()))?;
        if width == 0 || height == 0 {
            return Err(format!("{} is empty", path.display()));
        }
        if width > 8192 || height > 8192 || width.saturating_mul(height) > 64 * 1024 * 1024 {
            return Err(format!(
                "{} is too large ({width}x{height})",
                path.display()
            ));
        }
        let stride = width * 4;
        let mut rgba = vec![0u8; (stride as usize) * (height as usize)];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut rgba)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        Ok(Image {
            width,
            height,
            rgba,
        })
    }
}
