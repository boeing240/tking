//! VM-only scenarios: these tests write the system clipboard and one opens
//! a real window with Win32 input, so they are compiled only with
//! `--features vm-tests` and run on a dedicated Windows VM with an active
//! desktop and host clipboard sync disabled.
//!
//! Run: cargo test -p tking-app --features vm-tests --test vm

#![cfg(all(windows, feature = "vm-tests"))]

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tking_ui::{Ui, UiConfig};
use windows::Win32::Foundation::{BOOL, GetLastError, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    MOUSEINPUT, MapVirtualKeyW, SendInput, SetFocus, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_MENU,
    VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CURSORINFO, EnumWindows, GetClientRect, GetCursorInfo, GetCursorPos,
    GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId, IDC_ARROW,
    IDC_SIZENWSE, IsWindow, IsWindowVisible, LoadCursorW, PW_RENDERFULLCONTENT, PostMessageW,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE,
    SetCursorPos, SetForegroundWindow, ShowWindow, WM_CLOSE, WindowFromPoint,
};
use windows::core::PCWSTR;

static CLIPBOARD: Mutex<()> = Mutex::new(());

/// Holds the suite mutex and puts the host clipboard back when the test ends.
struct SuiteGuard {
    _lock: MutexGuard<'static, ()>,
    clipboard: Option<String>,
}

impl Drop for SuiteGuard {
    fn drop(&mut self) {
        if let Some(text) = &self.clipboard {
            let _ = tking_app::clipboard::write_text(text);
        }
    }
}

fn lock() -> SuiteGuard {
    let guard = CLIPBOARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    SuiteGuard {
        _lock: guard,
        clipboard: tking_app::clipboard::read_text(),
    }
}

#[test]
fn clipboard_round_trips_unicode_text() {
    let _guard = lock();
    let text = "tking clipboard тест";
    tking_app::clipboard::write_text(text);
    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));
}

#[test]
fn reads_text_written_by_another_process() {
    let _guard = lock();
    let text = "tking cross-process тест";
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("Set-Clipboard -Value '{text}'"),
        ])
        .status()
        .expect("run powershell");
    assert!(status.success());

    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));
}

const HOLD_SCRIPT: &str = r#"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ClipboardHold {
    [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32.dll")] public static extern bool CloseClipboard();
}
"@
if (-not [ClipboardHold]::OpenClipboard([IntPtr]::Zero)) { exit 1 }
[IO.File]::WriteAllText($args[0], 'open')
Start-Sleep -Milliseconds 150
[ClipboardHold]::CloseClipboard() | Out-Null
"#;

#[test]
fn reads_text_while_another_process_holds_the_clipboard_open() {
    let _guard = lock();
    let text = "tking busy clipboard тест";
    assert!(tking_app::clipboard::write_text(text));

    let dir = std::env::temp_dir().join(format!("tking-clipboard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let script = dir.join("hold.ps1");
    let marker = dir.join("open");
    std::fs::write(&script, HOLD_SCRIPT).expect("write helper");

    let mut helper = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg(&marker)
        .spawn()
        .expect("run powershell");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !marker.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(marker.exists(), "helper never opened the clipboard");

    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));

    let status = helper.wait().expect("wait helper");
    assert!(status.success(), "helper failed: {status}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Windowed CLIP-01: the built `tking-gui` in a real window, driven by Win32
// input, on a VM with an active desktop and host clipboard sync disabled.
// ---------------------------------------------------------------------------

const WINDOW_TITLE: &str = "tking-clip01-window";
const WINDOW_ECHO_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
[Console]::SetCursorPosition(0, 0)
Write-Output 'привет мир'
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], $line, [System.Text.UTF8Encoding]::new($false))
";

#[test]
fn clip_01_window_drag_and_ctrl_c_copies_the_unicode_word() {
    let _guard = lock();

    let desktop = DesktopGuard::save();
    let dir = TempDir::new("tking-clip01-window");
    let profile = dir.path().join("profile");
    for name in ["Roaming", "Local", "User", "Temp"] {
        fs::create_dir_all(profile.join(name)).expect("create profile dir");
    }
    let script = dir.path().join("child.ps1");
    let observed = dir.path().join("input.txt");
    let config_file = dir.path().join("config");
    fs::write(&script, format!("\u{feff}{WINDOW_ECHO_SCRIPT}")).expect("write child script");
    let config_text = format!(
        "title = {WINDOW_TITLE}\n\
         window-save-state = never\n\
         session-restore = false\n\
         update-check = false\n\
         auto-update = false\n\
         confirm-close-surface = false\n\
         shell-integration = false\n\
         command = powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\" \"{}\"\n",
        script.display(),
        observed.display()
    );
    fs::write(&config_file, config_text).expect("write config");
    let load = tking_app::load_config_at(Some(&config_file), &[]);
    assert!(load.errors.is_empty(), "config errors: {:?}", load.errors);
    let config = load.config;

    let mut child = ChildGuard::spawn(env!("CARGO_BIN_EXE_tking-gui"), &config_file, &profile);
    let window = wait_for_window(&mut child, Duration::from_secs(30));
    let client = wait_for_stable_client(window, Duration::from_secs(10));
    let client_size = (client.right - client.left, client.bottom - client.top);
    let dpi = unsafe { GetDpiForWindow(window) };
    let ui = ui_metrics(&config, dpi as f32 / 96.0);

    wait_for_frame(
        &mut child,
        window,
        &ui,
        client_size,
        Duration::from_secs(20),
    );
    focus_window(window, Duration::from_secs(10));

    let selection = [
        config.theme.selection_background.r,
        config.theme.selection_background.g,
        config.theme.selection_background.b,
    ];
    let start = cell_center(&ui, 0, 0);
    let end = cell_center(&ui, 5, 0);
    assert_points_at_window(
        window,
        &[
            client_to_screen(window, start),
            client_to_screen(window, end),
        ],
    );
    drag(window, &ui, client_size, (0, 0), (5, 0), selection);
    ctrl_c(window);
    wait_clipboard("привет", Duration::from_secs(10));

    // The second word sits in other cells; clicking an empty cell clears the
    // selection first, so a stable coordinate map copies it too.
    let empty = cell_center(&ui, 20, 3);
    let mir_start = cell_center(&ui, 7, 0);
    let mir_end = cell_center(&ui, 9, 0);
    assert_points_at_window(
        window,
        &[
            client_to_screen(window, empty),
            client_to_screen(window, mir_start),
            client_to_screen(window, mir_end),
        ],
    );
    click(window, empty);
    drag(window, &ui, client_size, (7, 0), (9, 0), selection);
    ctrl_c(window);
    wait_clipboard("мир", Duration::from_secs(10));

    type_ok_and_enter(window);
    wait_observed(&observed, "ok", Duration::from_secs(10));
    assert!(
        child.child.try_wait().expect("poll tking-gui").is_none(),
        "tking-gui exited while the program was running"
    );

    unsafe {
        PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0)).expect("post WM_CLOSE");
    }
    let status = child
        .exit_within(Duration::from_secs(10))
        .unwrap_or_else(|| panic!("tking-gui did not close after WM_CLOSE\n{}", child.log()));
    assert!(
        status.success(),
        "tking-gui exit: {status}\n{}",
        child.log()
    );

    drop(desktop);
    dir.close();
}

struct DesktopGuard {
    cursor: Option<POINT>,
    foreground: Option<HWND>,
}

impl DesktopGuard {
    fn save() -> DesktopGuard {
        let mut cursor = POINT::default();
        // SAFETY: `cursor` is a valid out pointer for the call.
        let cursor = unsafe { GetCursorPos(&mut cursor) }
            .is_ok()
            .then_some(cursor);
        // SAFETY: the call takes no pointers and always returns a handle.
        let foreground = unsafe { GetForegroundWindow() };
        DesktopGuard {
            cursor,
            foreground: (!foreground.is_invalid()).then_some(foreground),
        }
    }
}

impl Drop for DesktopGuard {
    fn drop(&mut self) {
        if let Some(cursor) = self.cursor {
            // SAFETY: the coordinates come from `GetCursorPos`.
            let _ = unsafe { SetCursorPos(cursor.x, cursor.y) };
        }
        if let Some(window) = self.foreground {
            // SAFETY: the saved handle is used only after `IsWindow` confirms
            // it still refers to a live visible window.
            unsafe {
                if IsWindow(window).as_bool() && IsWindowVisible(window).as_bool() {
                    let _ = SetForegroundWindow(window);
                }
            }
        }
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn close(self) {
        let path = self.0.clone();
        drop(self);
        assert!(!path.exists(), "temp dir removed: {}", path.display());
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct ChildGuard {
    child: Child,
    stderr: PathBuf,
}

impl ChildGuard {
    fn spawn(exe: &str, config: &Path, profile: &Path) -> ChildGuard {
        let stderr = profile.join("stderr.log");
        let log = fs::File::create(&stderr).expect("create stderr log");
        let child = Command::new(exe)
            .arg(format!("--config-file={}", config.display()))
            .env(
                "TKING_INSTANCE_NAME",
                format!("tking-clip01-window-{}", std::process::id()),
            )
            .env("APPDATA", profile.join("Roaming"))
            .env("LOCALAPPDATA", profile.join("Local"))
            .env("USERPROFILE", profile.join("User"))
            .env("TEMP", profile.join("Temp"))
            .env("TMP", profile.join("Temp"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .expect("start tking-gui");
        ChildGuard { child, stderr }
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.stderr).unwrap_or_default()
    }

    fn exit_within(&mut self, timeout: Duration) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait().expect("poll tking-gui") {
                Some(status) => return Some(status),
                None if Instant::now() >= deadline => return None,
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

struct WindowSearch {
    pid: u32,
    best: Option<(HWND, i64)>,
}

unsafe extern "system" fn find_window_callback(window: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `&mut WindowSearch` passed to `EnumWindows` and
    // stays alive until the call returns.
    let search = unsafe { &mut *(lparam.0 as *mut WindowSearch) };
    let mut pid = 0u32;
    // SAFETY: `window` is a handle supplied by `EnumWindows`.
    let _ = unsafe { GetWindowThreadProcessId(window, Some(std::ptr::from_mut(&mut pid))) };
    // SAFETY: `window` is a handle supplied by `EnumWindows`.
    if pid == search.pid && unsafe { IsWindowVisible(window) }.as_bool() {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid out pointer for the call.
        if unsafe { GetClientRect(window, &mut rect) }.is_ok() {
            let area = i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top);
            if area > 0 && search.best.is_none_or(|(_, best)| area > best) {
                search.best = Some((window, area));
            }
        }
    }
    BOOL(1)
}

fn find_window(pid: u32) -> Option<HWND> {
    let mut search = WindowSearch { pid, best: None };
    // SAFETY: `search` outlives the `EnumWindows` call; the callback only
    // dereferences the pointer during that call.
    let _ = unsafe {
        EnumWindows(
            Some(find_window_callback),
            LPARAM(std::ptr::from_mut(&mut search) as isize),
        )
    };
    search.best.map(|(window, _)| window)
}

fn wait_for_window(child: &mut ChildGuard, timeout: Duration) -> HWND {
    let pid = child.child.id();
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(window) = find_window(pid) {
            return window;
        }
        if let Some(status) = child.child.try_wait().expect("poll tking-gui") {
            panic!(
                "tking-gui exited before showing a window: {status}\n{}",
                child.log()
            );
        }
        if Instant::now() >= deadline {
            panic!(
                "tking-gui window did not appear within {timeout:?}\n{}",
                child.log()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn client_rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer for the call.
    unsafe { GetClientRect(window, &mut rect) }.expect("client rect");
    rect
}

fn wait_for_stable_client(window: HWND, timeout: Duration) -> RECT {
    let deadline = Instant::now() + timeout;
    let mut last_size = (-1, -1);
    let mut stable_since = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let now = client_rect(window);
        let size = (now.right - now.left, now.bottom - now.top);
        if size != last_size || size.0 <= 0 || size.1 <= 0 {
            last_size = size;
            stable_since = Instant::now();
        } else if stable_since.elapsed() >= Duration::from_millis(300) {
            return now;
        }
        if Instant::now() >= deadline {
            panic!("window client area did not settle: {size:?}");
        }
    }
}

fn ui_metrics(config: &tking_core::Config, scale: f32) -> Ui {
    Ui::new(UiConfig {
        scale,
        font_size: config.font_size,
        padding: config.padding(),
        font_families: config.font_families.clone(),
        font_family_bold: config.font_family_bold.clone(),
        font_family_italic: config.font_family_italic.clone(),
        font_family_bold_italic: config.font_family_bold_italic.clone(),
        font_features: config.font_features.clone(),
        selection_background: Some(config.theme.selection_background),
        selection_foreground: Some(config.theme.selection_foreground),
        cursor_text: config.theme.cursor_text,
        background: config.theme.background,
        foreground: config.theme.foreground,
        background_opacity: config.background_opacity,
        background_image_opacity: config.background_image_opacity,
        ..Default::default()
    })
    .expect("test ui")
}

fn cell_center(ui: &Ui, col: u16, row: u32) -> (i32, i32) {
    let cell = ui.cell_metrics();
    let cw = cell.cell_width as i32;
    let ch = cell.cell_height as i32;
    let x = ui.padding().0 as i32 + i32::from(col) * cw + cw / 2;
    let y = ui.header_height() as i32 + ui.padding().1 as i32 + row as i32 * ch + ch / 2;
    (x, y)
}

struct Capture {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
    offset: (i32, i32),
}

impl Capture {
    fn client_pixel(&self, x: i32, y: i32) -> [u8; 3] {
        let x = (x + self.offset.0).clamp(0, self.width - 1);
        let y = (y + self.offset.1).clamp(0, self.height - 1);
        let at = ((y * self.width + x) * 4) as usize;
        // A 32-bit BI_RGB DIB stores blue, green, red, alpha.
        [self.pixels[at + 2], self.pixels[at + 1], self.pixels[at]]
    }
}

fn capture_window(window: HWND) -> Option<Capture> {
    // SAFETY: every handle is created and released inside this function, and
    // each out pointer refers to a local that outlives the call.
    unsafe {
        let mut window_rect = RECT::default();
        GetWindowRect(window, &mut window_rect).ok()?;
        let width = window_rect.right - window_rect.left;
        let height = window_rect.bottom - window_rect.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(window, &mut origin).as_bool() {
            return None;
        }
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(mem_dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
        if bitmap.0.is_null() || bits.is_null() {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bitmap);
        let printed =
            PrintWindow(window, mem_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let _ = GdiFlush();
        let len = width as usize * height as usize * 4;
        let pixels = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ::from(bitmap));
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        if !printed {
            return None;
        }
        Some(Capture {
            width,
            height,
            pixels,
            offset: (origin.x - window_rect.left, origin.y - window_rect.top),
        })
    }
}

fn word_inked(window: HWND, ui: &Ui, client: (i32, i32)) -> bool {
    let Some(capture) = capture_window(window) else {
        return false;
    };
    let cell = ui.cell_metrics();
    let cw = cell.cell_width as i32;
    let ch = cell.cell_height as i32;
    if cw <= 0 || ch <= 0 {
        return false;
    }
    let (padding_x, padding_y) = ui.padding();
    let top = ui.header_height() as i32 + padding_y as i32;
    let (bg_x, bg_y) = cell_center(ui, 20, 2);
    if bg_x >= client.0 || bg_y >= client.1 {
        return false;
    }
    let background = capture.client_pixel(bg_x, bg_y);
    let mut inked = 0;
    for col in 0..6 {
        let x0 = padding_x as i32 + col * cw;
        let mut count = 0;
        for y in top..(top + ch).min(client.1) {
            for x in x0..(x0 + cw).min(client.0) {
                let pixel = capture.client_pixel(x, y);
                if pixel
                    .iter()
                    .zip(background.iter())
                    .any(|(a, b)| (i16::from(*a) - i16::from(*b)).abs() > 24)
                {
                    count += 1;
                }
            }
        }
        if count >= 8 {
            inked += 1;
        }
    }
    inked >= 5
}

fn wait_for_frame(
    child: &mut ChildGuard,
    window: HWND,
    ui: &Ui,
    client: (i32, i32),
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        if word_inked(window, ui, client) {
            return;
        }
        if let Some(status) = child.child.try_wait().expect("poll tking-gui") {
            panic!(
                "tking-gui exited before the frame showed the word: {status}\n{}",
                child.log()
            );
        }
        if Instant::now() >= deadline {
            panic!(
                "the frame did not show the word within {timeout:?}\n{}",
                child.log()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn focus_window(window: HWND, timeout: Duration) {
    let start = Instant::now();
    let deadline = start + timeout;
    loop {
        // SAFETY: `window` is a live handle of the spawned process.
        unsafe {
            if GetForegroundWindow() == window {
                return;
            }
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = BringWindowToTop(window);
            if start.elapsed() >= Duration::from_millis(300) {
                let alt = [vk_input(VK_MENU, false), vk_input(VK_MENU, true)];
                let _ = SendInput(&alt, std::mem::size_of::<INPUT>() as i32);
            }
            let target_thread = GetWindowThreadProcessId(window, None);
            let current_thread = GetCurrentThreadId();
            let foreground = GetForegroundWindow();
            let foreground_thread = if foreground.is_invalid() {
                0
            } else {
                GetWindowThreadProcessId(foreground, None)
            };
            let attached_target = target_thread != 0
                && target_thread != current_thread
                && AttachThreadInput(current_thread, target_thread, BOOL(1)).as_bool();
            let attached_foreground = foreground_thread != 0
                && foreground_thread != current_thread
                && foreground_thread != target_thread
                && AttachThreadInput(current_thread, foreground_thread, BOOL(1)).as_bool();
            let _ = SetForegroundWindow(window);
            let _ = SetFocus(window);
            if attached_foreground {
                let _ = AttachThreadInput(current_thread, foreground_thread, BOOL(0));
            }
            if attached_target {
                let _ = AttachThreadInput(current_thread, target_thread, BOOL(0));
            }
        }
        if Instant::now() >= deadline {
            panic!("the test window did not take the foreground");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn client_to_screen(window: HWND, (x, y): (i32, i32)) -> POINT {
    let mut point = POINT { x, y };
    // SAFETY: `point` is a valid in/out point for the call.
    let ok = unsafe { ClientToScreen(window, &mut point) }.as_bool();
    assert!(ok, "ClientToScreen failed for ({x}, {y})");
    point
}

fn assert_points_at_window(window: HWND, points: &[POINT]) {
    for point in points {
        // SAFETY: the call takes the point by value.
        let hit = unsafe { WindowFromPoint(*point) };
        assert_eq!(
            hit, window,
            "screen point ({}, {}) does not hit the test window",
            point.x, point.y
        );
    }
}

fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn vk_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // SAFETY: the call takes the virtual-key code by value.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    key_input(vk, scan, flags)
}

fn unicode_input(ch: char, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
    } else {
        KEYEVENTF_UNICODE
    };
    key_input(VIRTUAL_KEY(0), ch as u16, flags)
}

fn send_inputs(inputs: &[INPUT]) {
    // SAFETY: `inputs` is a slice of initialized `INPUT` values.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        inputs.len(),
        "SendInput delivered {sent} of {} events (error {})",
        inputs.len(),
        // SAFETY: the call takes no arguments and reads the last error.
        unsafe { GetLastError().0 }
    );
}

fn move_mouse(point: POINT) {
    // SAFETY: the metric calls take the index by value.
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
        )
    };
    let dx = ((i64::from(point.x - left) * 65_535 + i64::from(width - 1) / 2)
        / i64::from(width - 1)) as i32;
    let dy = ((i64::from(point.y - top) * 65_535 + i64::from(height - 1) / 2)
        / i64::from(height - 1)) as i32;
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        send_inputs(&[mouse_input(
            dx,
            dy,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )]);
        let mut cursor = POINT::default();
        // SAFETY: `cursor` is a valid out pointer for the call.
        unsafe { GetCursorPos(&mut cursor) }.expect("cursor position");
        if (cursor.x - point.x).abs() <= 1 && (cursor.y - point.y).abs() <= 1 {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "pointer at ({}, {}), expected ({}, {})",
            cursor.x,
            cursor.y,
            point.x,
            point.y
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Move the pointer to `point` and wait until the app's own `CursorMoved`
/// handler has run there: the top-left resize corner first shows its resize
/// cursor, then the arrow returns only after the move to `point`.
fn move_mouse_ready(window: HWND, point: POINT) {
    move_mouse(client_to_screen(window, (2, 2)));
    wait_cursor(IDC_SIZENWSE, "the resize cursor", Duration::from_secs(3));
    move_mouse(point);
    wait_cursor(IDC_ARROW, "the arrow cursor", Duration::from_secs(3));
}

fn wait_cursor(cursor: PCWSTR, name: &str, timeout: Duration) {
    // SAFETY: a system cursor id returns a shared handle owned by the system.
    let expected = unsafe { LoadCursorW(None, cursor) }.unwrap_or_default();
    let deadline = Instant::now() + timeout;
    loop {
        let mut info = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is initialized with its own size.
        let ok = unsafe { GetCursorInfo(&mut info) }.is_ok();
        if ok && info.hCursor == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the pointer cursor did not become {name} within {timeout:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn cell_highlighted(
    window: HWND,
    ui: &Ui,
    client: (i32, i32),
    col: u16,
    row: u32,
    selection: [u8; 3],
) -> bool {
    let Some(capture) = capture_window(window) else {
        return false;
    };
    let cell = ui.cell_metrics();
    let cw = cell.cell_width as i32;
    let ch = cell.cell_height as i32;
    let x0 = ui.padding().0 as i32 + i32::from(col) * cw;
    let y0 = ui.header_height() as i32 + ui.padding().1 as i32 + row as i32 * ch;
    let mut hits = 0;
    let mut total = 0;
    for y in (y0 + 1).max(0)..(y0 + ch - 1).min(client.1) {
        for x in (x0 + 1).max(0)..(x0 + cw - 1).min(client.0) {
            total += 1;
            let pixel = capture.client_pixel(x, y);
            if pixel
                .iter()
                .zip(selection.iter())
                .all(|(a, b)| (i16::from(*a) - i16::from(*b)).abs() <= 16)
            {
                hits += 1;
            }
        }
    }
    total > 0 && hits * 2 > total
}

fn wait_highlight(
    window: HWND,
    ui: &Ui,
    client: (i32, i32),
    cell: (u16, u32),
    selection: [u8; 3],
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        if cell_highlighted(window, ui, client, cell.0, cell.1, selection) {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "cell ({}, {}) was not highlighted within {timeout:?}",
                cell.0, cell.1
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn drag(
    window: HWND,
    ui: &Ui,
    client: (i32, i32),
    start_cell: (u16, u32),
    end_cell: (u16, u32),
    selection: [u8; 3],
) {
    let start = client_to_screen(window, cell_center(ui, start_cell.0, start_cell.1));
    let end = client_to_screen(window, cell_center(ui, end_cell.0, end_cell.1));
    move_mouse_ready(window, start);
    send_inputs(&[mouse_input(0, 0, MOUSEEVENTF_LEFTDOWN)]);
    wait_highlight(
        window,
        ui,
        client,
        start_cell,
        selection,
        Duration::from_secs(2),
    );
    for step in 1..=5 {
        let t = f64::from(step) / 5.0;
        let x = start.x + ((end.x - start.x) as f64 * t).round() as i32;
        let y = start.y + ((end.y - start.y) as f64 * t).round() as i32;
        move_mouse(POINT { x, y });
        std::thread::sleep(Duration::from_millis(20));
    }
    wait_highlight(
        window,
        ui,
        client,
        end_cell,
        selection,
        Duration::from_secs(2),
    );
    send_inputs(&[mouse_input(0, 0, MOUSEEVENTF_LEFTUP)]);
    std::thread::sleep(Duration::from_millis(80));
}

fn click(window: HWND, point: (i32, i32)) {
    move_mouse_ready(window, client_to_screen(window, point));
    send_inputs(&[mouse_input(0, 0, MOUSEEVENTF_LEFTDOWN)]);
    std::thread::sleep(Duration::from_millis(40));
    send_inputs(&[mouse_input(0, 0, MOUSEEVENTF_LEFTUP)]);
    std::thread::sleep(Duration::from_millis(100));
}

fn ctrl_c(window: HWND) {
    focus_window(window, Duration::from_secs(3));
    // SAFETY: the call returns the current foreground window handle.
    assert_eq!(
        unsafe { GetForegroundWindow() },
        window,
        "the test window must be foreground before Ctrl+C"
    );
    send_inputs(&[vk_input(VK_CONTROL, false)]);
    std::thread::sleep(Duration::from_millis(40));
    send_inputs(&[vk_input(VK_C, false)]);
    std::thread::sleep(Duration::from_millis(40));
    send_inputs(&[vk_input(VK_C, true)]);
    std::thread::sleep(Duration::from_millis(40));
    send_inputs(&[vk_input(VK_CONTROL, true)]);
}

fn wait_clipboard(expected: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let text = tking_app::clipboard::read_text();
        if text.as_deref() == Some(expected) {
            return;
        }
        if Instant::now() >= deadline {
            panic!("clipboard is {text:?}, expected {expected:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn type_ok_and_enter(window: HWND) {
    focus_window(window, Duration::from_secs(3));
    // SAFETY: the call returns the current foreground window handle.
    assert_eq!(
        unsafe { GetForegroundWindow() },
        window,
        "the test window must be foreground before typing"
    );
    for ch in ['o', 'k'] {
        send_inputs(&[unicode_input(ch, false)]);
        std::thread::sleep(Duration::from_millis(40));
        send_inputs(&[unicode_input(ch, true)]);
        std::thread::sleep(Duration::from_millis(40));
    }
    send_inputs(&[vk_input(VK_RETURN, false)]);
    std::thread::sleep(Duration::from_millis(40));
    send_inputs(&[vk_input(VK_RETURN, true)]);
}

fn wait_observed(path: &Path, expected: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && text.trim() == expected
        {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "observed input is {:?}, expected {expected:?}",
                fs::read_to_string(path).ok()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
