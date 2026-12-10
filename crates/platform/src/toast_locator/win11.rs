use super::ToastLocator;
use crate::WindowInfo;
use crate::constants::{TOAST_CLASS, TOAST_EXE};

pub(super) struct Win11;

impl ToastLocator for Win11 {
    fn is_toast(&self, window: &WindowInfo) -> bool {
        window.class == TOAST_CLASS
            && window.exe.eq_ignore_ascii_case(TOAST_EXE)
            // The notification center shares class and exe but fills the work area.
            && window.rect.height() < window.work_area.height()
    }
}
