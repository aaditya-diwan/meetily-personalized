//! Thin platform glue for the overlay window. No decisions here: see `geometry.rs` and
//! `mod.rs` for the logic, which is unit-tested.
//!
//! On Windows the overlay is shown and hidden through Win32 directly, because tao's `show()`
//! uses `SW_SHOW`, which activates the window and would take focus from the browser.

use tauri::{Runtime, WebviewWindow};

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW, IsWindowVisible,
        SetForegroundWindow, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_HIDE,
        SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    fn hwnd<R: Runtime>(window: &WebviewWindow<R>) -> Option<HWND> {
        window.hwnd().ok()
    }

    /// Keep the overlay out of Alt-Tab (tool window) and make sure it never activates.
    pub fn apply_overlay_styles<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
        let hwnd = hwnd(window).ok_or("overlay window handle unavailable")?;
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let wanted = (style | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize)
                & !(WS_EX_APPWINDOW.0 as isize);
            if wanted != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
            }
        }
        Ok(())
    }

    pub fn show_without_focus<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
        let hwnd = hwnd(window).ok_or("overlay window handle unavailable")?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    pub fn hide<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
        let hwnd = hwnd(window).ok_or("overlay window handle unavailable")?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        Ok(())
    }

    pub fn is_visible<R: Runtime>(window: &WebviewWindow<R>) -> bool {
        hwnd(window)
            .map(|hwnd| unsafe { IsWindowVisible(hwnd) }.as_bool())
            .unwrap_or(false)
    }

    /// The window's display affinity as Windows reports it, or `None` if it can't be read.
    pub fn display_affinity<R: Runtime>(window: &WebviewWindow<R>) -> Option<u32> {
        let hwnd = hwnd(window)?;
        let mut affinity = 0u32;
        unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.ok()?;
        Some(affinity)
    }

    /// Let the overlay take keyboard focus (the Ask box) and activate it. Returns the window
    /// that had focus, so it can be given back. Works from a hotkey: the process that
    /// receives `WM_HOTKEY` may take the foreground.
    pub fn begin_text_input<R: Runtime>(window: &WebviewWindow<R>) -> Option<isize> {
        let hwnd = hwnd(window)?;
        unsafe {
            let previous = GetForegroundWindow();
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
            let _ = SetForegroundWindow(hwnd);
            (!previous.is_invalid() && previous != hwnd).then_some(previous.0 as isize)
        }
    }

    /// Make the overlay non-activating again and give focus back to `previous`.
    pub fn end_text_input<R: Runtime>(window: &WebviewWindow<R>, previous: Option<isize>) {
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            }
        }
        if let Some(previous) = previous {
            unsafe {
                let _ = SetForegroundWindow(HWND(previous as *mut core::ffi::c_void));
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn apply_overlay_styles<R: Runtime>(_window: &WebviewWindow<R>) -> Result<(), String> {
        Ok(())
    }

    pub fn show_without_focus<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
        window.show().map_err(|e| e.to_string())
    }

    pub fn hide<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
        window.hide().map_err(|e| e.to_string())
    }

    pub fn is_visible<R: Runtime>(window: &WebviewWindow<R>) -> bool {
        window.is_visible().unwrap_or(false)
    }

    pub fn begin_text_input<R: Runtime>(window: &WebviewWindow<R>) -> Option<isize> {
        let _ = window.set_focus();
        None
    }

    pub fn end_text_input<R: Runtime>(_window: &WebviewWindow<R>, _previous: Option<isize>) {}

    pub fn display_affinity<R: Runtime>(_window: &WebviewWindow<R>) -> Option<u32> {
        None
    }
}

pub use imp::*;
