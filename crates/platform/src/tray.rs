//! Notification area icon, its context menu and balloon notifications.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, IDI_APPLICATION, LoadIconW,
    MF_CHECKED, MF_STRING, PostMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};

use crate::wide;

/// One entry of the tray menu.
pub struct MenuItem {
    /// Passed back to `App::command`; must not be 0.
    pub id: u32,
    pub label: &'static str,
    pub checked: bool,
}

/// The tray icon of the running app. Removed on drop.
pub struct Tray {
    data: NOTIFYICONDATAW,
    /// Title of the app's own balloons: the tooltip.
    title: String,
}

impl Tray {
    /// `message` is sent to `hwnd` for mouse input on the icon.
    pub(crate) fn new(hwnd: HWND, message: u32, tooltip: &str) -> Tray {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: message,
            // SAFETY: a null instance with IDI_APPLICATION loads a shared system
            // icon, which must not be destroyed.
            hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
            ..Default::default()
        };
        copy_wide(&mut data.szTip, tooltip);
        Tray {
            data,
            title: tooltip.to_string(),
        }
    }

    /// Adds the icon. Fails if the taskbar does not exist yet; `TaskbarCreated`
    /// tells us when to call this again.
    pub(crate) fn add(&self) {
        // SAFETY: `data` is initialized and cbSize matches its type.
        unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) };
    }

    pub(crate) fn remove(&self) {
        // SAFETY: same initialized struct as for NIM_ADD.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
    }

    /// A balloon titled like the tooltip.
    pub(crate) fn balloon(&self, text: &str) {
        self.notify(&self.title, text);
    }

    /// Shows a balloon, which Windows 11 renders as a toast.
    pub fn notify(&self, title: &str, text: &str) {
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, text);
        // SAFETY: `data` is a copy of the initialized struct with NUL-terminated strings.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    /// Shows the menu at the cursor and returns the chosen id.
    ///
    /// This runs a nested message loop: window events and window messages are
    /// delivered while it is open, so the caller must not hold any borrow.
    pub(crate) fn show_menu(&self, items: &[MenuItem]) -> Option<u32> {
        let menu = Menu::new()?;
        for item in items {
            let flags = MF_STRING | if item.checked { MF_CHECKED } else { 0 };
            let label = wide(item.label);
            // SAFETY: the menu is alive and `label` is NUL-terminated (it is copied).
            unsafe { AppendMenuW(menu.0, flags, item.id as usize, label.as_ptr()) };
        }
        let mut at = POINT::default();
        // SAFETY: `at` is a valid out pointer.
        unsafe { GetCursorPos(&mut at) };
        let hwnd = self.data.hWnd;
        // SAFETY: our own window. Without this the menu does not close on an outside click.
        unsafe { SetForegroundWindow(hwnd) };
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        // SAFETY: menu and window are valid; with TPM_RETURNCMD the result is the id.
        let id = unsafe { TrackPopupMenu(menu.0, flags, at.x, at.y, 0, hwnd, null()) };
        // SAFETY: documented companion of SetForegroundWindow for tray menus.
        unsafe { PostMessageW(hwnd, WM_NULL, 0, 0) };
        (id > 0).then_some(id as u32)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

struct Menu(HMENU);

impl Menu {
    fn new() -> Option<Menu> {
        // SAFETY: no preconditions.
        let raw = unsafe { CreatePopupMenu() };
        (!raw.is_null()).then(|| Menu(raw))
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: created by CreatePopupMenu and destroyed only here.
        unsafe { DestroyMenu(self.0) };
    }
}

/// Copies `text` into a fixed-size field, truncating and always NUL-terminating.
fn copy_wide(field: &mut [u16], text: &str) {
    field.fill(0);
    let room = field.len().saturating_sub(1);
    for (dst, src) in field.iter_mut().take(room).zip(text.encode_utf16()) {
        *dst = src;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_wide_truncates_and_terminates() {
        let mut field = [7u16; 4];
        copy_wide(&mut field, "abcdef");
        assert_eq!(field, [97, 98, 99, 0]);
        copy_wide(&mut field, "a");
        assert_eq!(field, [97, 0, 0, 0]);
    }
}
