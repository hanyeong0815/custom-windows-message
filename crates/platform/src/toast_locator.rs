//! Decides whether a window is a toast. One implementation per OS generation.

mod win11;

use crate::WindowInfo;
use crate::constants::WINDOWS_11_BUILD;

pub trait ToastLocator {
    fn is_toast(&self, window: &WindowInfo) -> bool;
}

/// `None` if this build is not supported.
pub fn toast_locator_for(build: u32) -> Option<Box<dyn ToastLocator>> {
    if build >= WINDOWS_11_BUILD {
        Some(Box::new(win11::Win11))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    fn window(class: &str, exe: &str, height: i32) -> WindowInfo {
        let rect = |bottom| Rect {
            left: 0,
            top: 0,
            right: 396,
            bottom,
        };
        WindowInfo {
            class: class.into(),
            exe: exe.into(),
            rect: rect(height),
            work_area: rect(1392),
            cloaked: false,
            pid: 1,
            tid: 1,
        }
    }

    #[test]
    fn win11_toast_rules() {
        let Some(locator) = toast_locator_for(22000) else {
            panic!("22000 is supported");
        };
        let class = "Windows.UI.Core.CoreWindow";
        let exe = "ShellExperienceHost.exe";
        // Height 0 is the first animation frame.
        for height in [0, 152] {
            assert!(locator.is_toast(&window(class, exe, height)));
        }
        assert!(locator.is_toast(&window(class, "shellexperiencehost.EXE", 152)));
        // Notification center: same window kind, full work area height.
        assert!(!locator.is_toast(&window(class, exe, 1392)));
        assert!(!locator.is_toast(&window("ControlCenterWindow", exe, 152)));
        assert!(!locator.is_toast(&window(class, "ShellHost.exe", 152)));
        assert!(toast_locator_for(21999).is_none());
    }
}
