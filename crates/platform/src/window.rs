//! Queries and moves windows of other processes. Never reads titles or contents.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowRect, GetWindowThreadProcessId, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};

use crate::monitor::monitor_info;
use crate::{Point, Rect};

/// Identifies a window. Holding one does not keep the window alive; calls on a
/// destroyed window just fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowId(isize);

impl WindowId {
    pub(crate) fn from_hwnd(hwnd: HWND) -> Self {
        Self(hwnd as isize)
    }

    pub(crate) fn hwnd(self) -> HWND {
        self.0 as HWND
    }
}

/// Snapshot of a window at the time of the query.
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub class: String,
    /// File name of the owning executable, without the directory.
    pub exe: String,
    pub rect: Rect,
    /// Work area of the monitor the window is on (or nearest to).
    pub work_area: Rect,
    pub cloaked: bool,
    pub pid: u32,
    pub tid: u32,
}

/// `None` if the window is gone or any property cannot be read.
pub fn query_window(id: WindowId) -> Option<WindowInfo> {
    let hwnd = id.hwnd();
    let (pid, tid) = process_and_thread(id)?;
    let class = class_name(id)?;

    let rect = window_rect(id)?;

    let mut cloaked = 0u32;
    // SAFETY: the out buffer is a u32 and its exact size is passed.
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    if hr < 0 {
        return None;
    }

    Some(WindowInfo {
        class,
        exe: exe_name(pid)?,
        rect,
        work_area: work_area(id)?,
        cloaked: cloaked != 0,
        pid,
        tid,
    })
}

/// Asks the window's thread to move it; size, z-order and focus stay as they are.
/// Returns false if the request was rejected.
pub fn move_window(id: WindowId, to: Point) -> bool {
    // ASYNCWINDOWPOS: a hung target process must not block our message loop.
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: only repositions; an invalid or protected hwnd makes the call fail.
    unsafe { SetWindowPos(id.hwnd(), null_mut(), to.x, to.y, 0, 0, flags) != 0 }
}

/// Window class name. Cheap (no process handle), so use it to reject windows early.
pub(crate) fn class_name(id: WindowId) -> Option<String> {
    let mut class = [0u16; 256];
    // SAFETY: the buffer is valid for the length passed; a stale hwnd returns 0.
    let len = unsafe { GetClassNameW(id.hwnd(), class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(class.get(..len as usize)?))
}

pub(crate) fn window_rect(id: WindowId) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer; a stale hwnd returns 0.
    (unsafe { GetWindowRect(id.hwnd(), &mut rect) } != 0).then(|| to_rect(rect))
}

/// Work area of the monitor the window is on (or nearest to).
pub(crate) fn work_area(id: WindowId) -> Option<Rect> {
    // SAFETY: plain query; with DEFAULTTONEAREST any hwnd value is accepted.
    let monitor = unsafe { MonitorFromWindow(id.hwnd(), MONITOR_DEFAULTTONEAREST) };
    Some(monitor_info(monitor)?.work_area)
}

/// `(pid, tid)` of the thread that created the window.
pub(crate) fn process_and_thread(id: WindowId) -> Option<(u32, u32)> {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer; a stale hwnd returns 0.
    let tid = unsafe { GetWindowThreadProcessId(id.hwnd(), &mut pid) };
    (pid != 0 && tid != 0).then_some((pid, tid))
}

pub(crate) fn to_rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn exe_name(pid: u32) -> Option<String> {
    // SAFETY: plain call with a query-only access right.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is a freshly opened handle that nothing else owns.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the handle is open and `len` holds the capacity of `path`.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            path.as_mut_ptr(),
            &mut len,
        )
    };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(path.get(..len as usize)?);
    path.rsplit('\\').next().map(str::to_owned)
}
