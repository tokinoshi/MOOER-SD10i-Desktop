// Windows only: one copy of the app at a time, and the window kept the page's shape while it is resized (tao has no
// way to keep a window's aspect ratio).
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClientRect, GetWindowRect, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, WMSZ_BOTTOM, WMSZ_TOP, WMSZ_TOPLEFT,
    WMSZ_TOPRIGHT, WM_SIZING,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Whether this is the only copy running. If another is, it is brought to the front.
pub fn first_instance(title: &str) -> bool {
    let name = wide("SD10iControl-one-at-a-time");
    // The handle is kept for as long as the app runs: that is what marks it as running.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if mutex.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return true;
    }
    let title = wide(title);
    let other = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if !other.is_null() {
        unsafe {
            if IsIconic(other) != 0 {
                ShowWindow(other, SW_RESTORE);
            }
            SetForegroundWindow(other);
        }
    }
    false
}

/// Keeps the window's inner area at this width-to-height ratio while the user drags its edges or corners.
pub fn keep(hwnd: isize, ratio: f64) {
    unsafe { SetWindowSubclass(hwnd as HWND, Some(sizing), 1, ratio.to_bits() as usize) };
}

unsafe extern "system" fn sizing(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, data: usize) -> LRESULT {
    if message != WM_SIZING {
        return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    }
    let ratio = f64::from_bits(data as u64);
    let rect = unsafe { &mut *(lparam as *mut RECT) };
    // The title bar and borders are not part of the shape kept.
    let (mut outer, mut inner) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
    unsafe {
        GetWindowRect(hwnd, &mut outer);
        GetClientRect(hwnd, &mut inner);
    }
    let frame_width = (outer.right - outer.left) - (inner.right - inner.left);
    let frame_height = (outer.bottom - outer.top) - (inner.bottom - inner.top);
    let width = f64::from(rect.right - rect.left - frame_width);
    let height = f64::from(rect.bottom - rect.top - frame_height);
    let edge = wparam as u32;
    if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
        // Dragging the top or bottom edge: the width follows.
        rect.right = rect.left + (height * ratio).round() as i32 + frame_width;
    } else {
        // Dragging a side or a corner: the height follows, growing away from the corner held.
        let new_height = (width / ratio).round() as i32 + frame_height;
        if edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT {
            rect.top = rect.bottom - new_height;
        } else {
            rect.bottom = rect.top + new_height;
        }
    }
    1
}

