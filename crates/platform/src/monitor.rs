//! Monitor information, read fresh on every call (nothing to invalidate on changes).

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, MONITORINFOF_PRIMARY,
};
use windows_sys::core::BOOL;

use crate::Rect;
use crate::window::to_rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub work_area: Rect,
    /// The `n` of `\\.\DISPLAYn`, 0 if the device name has another form.
    pub number: u32,
    pub primary: bool,
    /// Effective DPI; 96 is 100 % scaling.
    pub dpi: u32,
}

pub fn monitors() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: `collect` only runs during this call, so the pointer to `handles`
    // passed as LPARAM stays valid and is not aliased.
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect),
            (&raw mut handles) as LPARAM,
        )
    };
    handles.into_iter().filter_map(monitor_info).collect()
}

pub fn cursor_monitor() -> Option<Monitor> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out pointer.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    // SAFETY: plain query.
    monitor_info(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
}

/// `None` if no window has the foreground.
pub fn foreground_monitor() -> Option<Monitor> {
    // SAFETY: plain query.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: plain query; a window that just died maps to the nearest monitor.
    monitor_info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}

pub(crate) fn monitor_info(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize announces the extended struct, so the OS may write all of `info`.
    let ok = unsafe { GetMonitorInfoW(handle, (&raw mut info).cast::<MONITORINFO>()) };
    (ok != 0).then(|| Monitor {
        work_area: to_rect(info.monitorInfo.rcWork),
        number: display_number(&info.szDevice),
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        dpi: effective_dpi(handle),
    })
}

fn effective_dpi(handle: HMONITOR) -> u32 {
    let (mut x, mut y) = (0, 0);
    // SAFETY: both are valid out pointers.
    let hr = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    if hr >= 0 && x != 0 { x } else { 96 }
}

unsafe extern "system" fn collect(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<HMONITOR>` passed by `monitors`.
    let handles = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
    handles.push(monitor);
    1 // continue enumeration
}

fn display_number(device: &[u16]) -> u32 {
    let len = device.iter().position(|&c| c == 0).unwrap_or(device.len());
    String::from_utf16_lossy(&device[..len])
        .strip_prefix(r"\\.\DISPLAY")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_display_number() {
        let number = |name: &str| display_number(&crate::wide(name));
        assert_eq!(number(r"\\.\DISPLAY1"), 1);
        assert_eq!(number(r"\\.\DISPLAY12"), 12);
        assert_eq!(number(r"\\.\DISPLAY"), 0);
        assert_eq!(number("WinDisc"), 0);
    }
}
