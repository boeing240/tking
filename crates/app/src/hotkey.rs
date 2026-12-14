//! The system-wide hotkey that toggles the quick terminal.

use std::sync::mpsc::{self, Receiver, Sender};

use tking_core::{Action, Config, GhosttyKey, GhosttyMods};
use tking_vt_sys::{GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY};

const HOTKEY_ID: i32 = 1;
/// `WM_APP`, used to wake the hotkey thread for a new chord.
const WM_UPDATE: u32 = 0x8000;

/// A key chord registered with Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    mods: HOT_KEY_MODIFIERS,
    vk: u32,
}

/// The global chord that toggles the quick terminal, if one is bound.
pub fn spec_for(config: &Config) -> Option<Spec> {
    config
        .bindings
        .iter()
        .find(|binding| binding.global && binding.action == Action::ToggleQuickTerminal)
        .and_then(|binding| {
            Some(Spec {
                mods: modifiers(binding.mods) | MOD_NOREPEAT,
                vk: virtual_key(binding.key)?,
            })
        })
}

/// The hotkey thread; the registration lives until the process exits.
pub struct Hotkey {
    tx: Sender<Option<Spec>>,
    thread: u32,
}

impl Hotkey {
    /// Start the thread and register `initial`, calling `on_hotkey` for each press.
    pub fn spawn(initial: Option<Spec>, on_hotkey: impl Fn() + Send + 'static) -> Option<Hotkey> {
        let (tx, rx) = mpsc::channel::<Option<Spec>>();
        let (ready_tx, ready_rx) = mpsc::channel::<u32>();
        let spawned = std::thread::Builder::new()
            .name("tking-hotkey".to_owned())
            .spawn(move || run(initial, rx, ready_tx, on_hotkey));
        if let Err(err) = spawned {
            eprintln!("tking: {err}");
            return None;
        }
        let thread = ready_rx.recv().ok()?;
        Some(Hotkey { tx, thread })
    }

    /// Replace the registered chord; `None` unregisters it.
    pub fn set(&self, spec: Option<Spec>) {
        if self.tx.send(spec).is_ok() {
            // SAFETY: the thread id belongs to the hotkey thread this handle owns.
            let _ = unsafe { PostThreadMessageW(self.thread, WM_UPDATE, WPARAM(0), LPARAM(0)) };
        }
    }
}

fn run(
    initial: Option<Spec>,
    rx: Receiver<Option<Spec>>,
    ready: Sender<u32>,
    on_hotkey: impl Fn() + Send + 'static,
) {
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    let _ = ready.send(thread);
    let mut current = initial;
    register(current);
    loop {
        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid out pointer and a null hwnd reads this
        // thread's message queue, where WM_HOTKEY and WM_UPDATE arrive.
        let result = unsafe { GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0) };
        if result.0 <= 0 {
            break;
        }
        match msg.message {
            WM_HOTKEY => {
                if msg.wParam.0 == HOTKEY_ID as usize {
                    on_hotkey();
                }
            }
            WM_UPDATE => {
                let mut latest = current;
                while let Ok(spec) = rx.try_recv() {
                    latest = spec;
                }
                if latest != current {
                    unregister(current);
                    current = latest;
                    register(current);
                }
            }
            _ => {}
        }
    }
    unregister(current);
}

fn register(spec: Option<Spec>) {
    let Some(spec) = spec else {
        return;
    };
    // SAFETY: a null hwnd posts WM_HOTKEY to this thread's message queue.
    if let Err(err) =
        unsafe { RegisterHotKey(HWND(std::ptr::null_mut()), HOTKEY_ID, spec.mods, spec.vk) }
    {
        eprintln!("tking: cannot register the global hotkey: {err}");
    }
}

fn unregister(spec: Option<Spec>) {
    if spec.is_some() {
        // SAFETY: undoes the registration made by this thread.
        let _ = unsafe { UnregisterHotKey(HWND(std::ptr::null_mut()), HOTKEY_ID) };
    }
}

fn modifiers(mods: GhosttyMods) -> HOT_KEY_MODIFIERS {
    let mut out = HOT_KEY_MODIFIERS(0);
    if mods & GHOSTTY_MODS_CTRL != 0 {
        out |= MOD_CONTROL;
    }
    if mods & GHOSTTY_MODS_SHIFT != 0 {
        out |= MOD_SHIFT;
    }
    if mods & GHOSTTY_MODS_ALT != 0 {
        out |= MOD_ALT;
    }
    if mods & GHOSTTY_MODS_SUPER != 0 {
        out |= MOD_WIN;
    }
    out
}

/// The Windows virtual-key code for a key the config can bind.
fn virtual_key(key: GhosttyKey) -> Option<u32> {
    use GhosttyKey::*;
    Some(match key {
        A => b'A' as u32,
        B => b'B' as u32,
        C => b'C' as u32,
        D => b'D' as u32,
        E => b'E' as u32,
        F => b'F' as u32,
        G => b'G' as u32,
        H => b'H' as u32,
        I => b'I' as u32,
        J => b'J' as u32,
        K => b'K' as u32,
        L => b'L' as u32,
        M => b'M' as u32,
        N => b'N' as u32,
        O => b'O' as u32,
        P => b'P' as u32,
        Q => b'Q' as u32,
        R => b'R' as u32,
        S => b'S' as u32,
        T => b'T' as u32,
        U => b'U' as u32,
        V => b'V' as u32,
        W => b'W' as u32,
        X => b'X' as u32,
        Y => b'Y' as u32,
        Z => b'Z' as u32,
        Digit0 => b'0' as u32,
        Digit1 => b'1' as u32,
        Digit2 => b'2' as u32,
        Digit3 => b'3' as u32,
        Digit4 => b'4' as u32,
        Digit5 => b'5' as u32,
        Digit6 => b'6' as u32,
        Digit7 => b'7' as u32,
        Digit8 => b'8' as u32,
        Digit9 => b'9' as u32,
        Backquote => 0xC0,
        Backslash => 0xDC,
        BracketLeft => 0xDB,
        BracketRight => 0xDD,
        Comma => 0xBC,
        Equal => 0xBB,
        Minus => 0xBD,
        Period => 0xBE,
        Quote => 0xDE,
        Semicolon => 0xBA,
        Slash => 0xBF,
        Space => 0x20,
        Tab => 0x09,
        Enter => 0x0D,
        Backspace => 0x08,
        Escape => 0x1B,
        Insert => 0x2D,
        Delete => 0x2E,
        Home => 0x24,
        End => 0x23,
        PageUp => 0x21,
        PageDown => 0x22,
        ArrowLeft => 0x25,
        ArrowUp => 0x26,
        ArrowRight => 0x27,
        ArrowDown => 0x28,
        F1 => 0x70,
        F2 => 0x71,
        F3 => 0x72,
        F4 => 0x73,
        F5 => 0x74,
        F6 => 0x75,
        F7 => 0x76,
        F8 => 0x77,
        F9 => 0x78,
        F10 => 0x79,
        F11 => 0x7A,
        F12 => 0x7B,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tking_core::Config;

    #[test]
    fn the_default_quick_terminal_chord_is_ctrl_backquote() {
        let spec = spec_for(&Config::default()).expect("a default global chord");
        assert_eq!(spec.mods, MOD_CONTROL | MOD_NOREPEAT);
        assert_eq!(spec.vk, 0xC0);
    }

    #[test]
    fn a_custom_global_chord_replaces_the_default() {
        let (config, errors) =
            Config::parse("keybind = global:super+alt+f12=toggle_quick_terminal\n");
        assert!(errors.is_empty(), "{errors:?}");
        let spec = spec_for(&config).expect("the custom chord");
        assert_eq!(spec.mods, MOD_WIN | MOD_ALT | MOD_NOREPEAT);
        assert_eq!(spec.vk, 0x7B);
    }

    #[test]
    fn no_global_binding_means_no_hotkey() {
        let (config, errors) = Config::parse("keybind = clear\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(spec_for(&config).is_none());
    }
}
