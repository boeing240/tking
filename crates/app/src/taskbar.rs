//! Taskbar progress through `ITaskbarList3`.

use std::ffi::c_void;

use tking_core::ProgressState;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED,
    TBPFLAG, TaskbarList,
};

/// The taskbar flag and value a progress report maps to.
fn progress_flag(state: ProgressState, percent: Option<u8>) -> (TBPFLAG, Option<u8>) {
    match state {
        ProgressState::Remove => (TBPF_NOPROGRESS, None),
        ProgressState::Set => (TBPF_NORMAL, Some(percent.unwrap_or(0))),
        ProgressState::Error => (TBPF_ERROR, Some(percent.unwrap_or(100))),
        ProgressState::Indeterminate => (TBPF_INDETERMINATE, None),
        ProgressState::Pause => (TBPF_PAUSED, Some(percent.unwrap_or(0))),
    }
}

/// Mirrors the focused pane's progress onto the taskbar button.
pub struct Taskbar {
    window: HWND,
    list: Option<ITaskbarList3>,
}

impl Taskbar {
    pub fn new(hwnd: isize) -> Taskbar {
        // SAFETY: COM was initialized on this thread before the window
        // existed; the class id is a constant and the interface is owned by
        // the returned pointer.
        let list = unsafe {
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        }
        .ok();
        if let Some(list) = &list {
            // SAFETY: `list` is a live interface; HrInit must run before the
            // first Set* call.
            unsafe {
                let _ = list.HrInit();
            }
        }
        Taskbar {
            window: HWND(hwnd as *mut c_void),
            list,
        }
    }

    /// A taskbar with no COM interface, for headless tests.
    #[cfg(test)]
    pub(crate) fn headless() -> Taskbar {
        Taskbar {
            window: HWND(std::ptr::null_mut()),
            list: None,
        }
    }

    /// Apply a progress report; `Remove` clears the bar.
    pub fn set(&self, state: ProgressState, percent: Option<u8>) {
        let Some(list) = &self.list else {
            return;
        };
        let (flag, value) = progress_flag(state, percent);
        // SAFETY: the window and the interface are alive; the values are in
        // the range the API documents.
        unsafe {
            if let Some(value) = value {
                let _ = list.SetProgressValue(self.window, u64::from(value), 100);
            }
            let _ = list.SetProgressState(self.window, flag);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_progress_state_maps_to_a_taskbar_flag() {
        assert_eq!(
            progress_flag(ProgressState::Remove, Some(50)),
            (TBPF_NOPROGRESS, None)
        );
        assert_eq!(
            progress_flag(ProgressState::Set, Some(40)),
            (TBPF_NORMAL, Some(40))
        );
        assert_eq!(
            progress_flag(ProgressState::Set, None),
            (TBPF_NORMAL, Some(0))
        );
        assert_eq!(
            progress_flag(ProgressState::Error, None),
            (TBPF_ERROR, Some(100))
        );
        assert_eq!(
            progress_flag(ProgressState::Indeterminate, Some(40)),
            (TBPF_INDETERMINATE, None)
        );
        assert_eq!(
            progress_flag(ProgressState::Pause, Some(10)),
            (TBPF_PAUSED, Some(10))
        );
    }
}
