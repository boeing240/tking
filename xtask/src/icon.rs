//! Replace the icon group of a built executable.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::BOOL;
use windows::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::core::PCWSTR;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const GROUP_ID: u16 = 1;

/// One image from the ICO directory.
struct Image {
    width: u8,
    height: u8,
    color_count: u8,
    planes: u16,
    bit_count: u16,
    data: Vec<u8>,
}

pub fn icon(root: &Path, args: &[String]) -> Result<(), String> {
    let exes: Vec<PathBuf> = match args {
        [] => {
            let release = root.join("target").join("release");
            vec![release.join("tking.exe"), release.join("tking-gui.exe")]
        }
        [flag, path] if flag == "--exe" => vec![PathBuf::from(path)],
        _ => return Err("usage: cargo xtask icon [--exe PATH]".to_owned()),
    };
    let source = root.join("assets").join("tking.ico");
    for exe in exes {
        patch_file(&exe, &source)?;
        println!("icon: {} ({})", exe.display(), source.display());
    }
    Ok(())
}

/// Replace the icon group of `exe` with the images in `source`.
pub fn patch_file(exe: &Path, source: &Path) -> Result<(), String> {
    let data =
        std::fs::read(source).map_err(|err| format!("cannot read {}: {err}", source.display()))?;
    let images = parse(&data)?;
    patch(exe, &images)?;
    verify(exe)
}

fn patch(exe: &Path, images: &[Image]) -> Result<(), String> {
    if !exe.is_file() {
        return Err(format!("{} is missing", exe.display()));
    }
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(images.len() as u16).to_le_bytes());
    for (index, image) in images.iter().enumerate() {
        group.push(image.width);
        group.push(image.height);
        group.push(image.color_count);
        group.push(0);
        group.extend_from_slice(&image.planes.to_le_bytes());
        group.extend_from_slice(&image.bit_count.to_le_bytes());
        group.extend_from_slice(&(image.data.len() as u32).to_le_bytes());
        group.extend_from_slice(&((index + 1) as u16).to_le_bytes());
    }

    let file = wide(&exe.to_string_lossy());
    // SAFETY: the path is null-terminated and stays alive for the call; the
    // returned handle is closed below on both paths.
    let handle = unsafe { BeginUpdateResourceW(PCWSTR(file.as_ptr()), BOOL(0)) }
        .map_err(|err| format!("cannot open {} for an icon update: {err}", exe.display()))?;

    let updated = (|| -> Result<(), String> {
        for (index, image) in images.iter().enumerate() {
            // SAFETY: `image.data` is a live slice and the id fits in a word.
            unsafe {
                UpdateResourceW(
                    handle,
                    resource(RT_ICON),
                    resource((index + 1) as u16),
                    0,
                    Some(image.data.as_ptr() as *const c_void),
                    image.data.len() as u32,
                )
            }
            .map_err(|err| format!("cannot write icon image {}: {err}", index + 1))?;
        }
        // SAFETY: the group buffer is a live slice of the declared length.
        unsafe {
            UpdateResourceW(
                handle,
                resource(RT_GROUP_ICON),
                resource(GROUP_ID),
                0,
                Some(group.as_ptr() as *const c_void),
                group.len() as u32,
            )
        }
        .map_err(|err| format!("cannot write the icon group: {err}"))
    })();

    // SAFETY: `handle` came from `BeginUpdateResourceW` and is closed once;
    // `discard` keeps a half-written icon group out of the file.
    let closed = unsafe { EndUpdateResourceW(handle, BOOL(i32::from(updated.is_err()))) }
        .map_err(|err| format!("cannot save the icon: {err}"));
    updated.and(closed)
}

/// Check that Windows can find an icon in `exe` the way Explorer does.
fn verify(exe: &Path) -> Result<(), String> {
    let file = wide(&exe.to_string_lossy());
    // SAFETY: the path is null-terminated and no icon handles are requested.
    let count = unsafe { ExtractIconExW(PCWSTR(file.as_ptr()), -1, None, None, 0) };
    if count == 0 {
        return Err(format!(
            "{} has no icon that Explorer can load",
            exe.display()
        ));
    }
    Ok(())
}

fn parse(data: &[u8]) -> Result<Vec<Image>, String> {
    let header = data
        .get(..6)
        .ok_or_else(|| "assets/tking.ico is too short".to_owned())?;
    let kind = u16::from_le_bytes([header[2], header[3]]);
    if kind != 1 {
        return Err("assets/tking.ico is not an icon file".to_owned());
    }
    let count = u16::from_le_bytes([header[4], header[5]]) as usize;
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        let raw = data
            .get(at..at + 16)
            .ok_or_else(|| "assets/tking.ico has a truncated directory".to_owned())?;
        let bytes = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
        let offset = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]) as usize;
        let image = data
            .get(offset..offset + bytes)
            .ok_or_else(|| format!("assets/tking.ico image {} is truncated", index + 1))?;
        images.push(Image {
            width: raw[0],
            height: raw[1],
            color_count: raw[2],
            planes: u16::from_le_bytes([raw[4], raw[5]]),
            bit_count: u16::from_le_bytes([raw[6], raw[7]]),
            data: image.to_vec(),
        });
    }
    if images.is_empty() {
        return Err("assets/tking.ico holds no images".to_owned());
    }
    Ok(images)
}

/// A resource type or name given as an integer id.
fn resource(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
