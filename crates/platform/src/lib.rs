//! Win32 wrappers. The only crate allowed to contain `unsafe`;
//! every `unsafe` block must carry a `// SAFETY:` comment.
// This code runs in a resident process built with `panic = "abort"`.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod app_loop;
pub mod autostart;
mod constants;
mod form;
mod kakao_popup;
mod monitor;
mod os_version;
mod shell;
mod toast_locator;
mod tray;
mod win_event;
mod window;

pub use app_loop::{App, Flow, WindowEvent, run};
pub use constants::TOAST_SIZE_96DPI;
pub use form::{FormAction, FormLabels, FormReply, FormValues, focus_form, run_form};
pub use kakao_popup::run_kakao_popup_probe;
pub use monitor::{Monitor, cursor_monitor, foreground_monitor, monitors};
pub use os_version::{os_build, ui_language};
pub use placement::{Point, Rect, Size};
pub use shell::{InstanceGuard, open_in_notepad, single_instance};
pub use toast_locator::{ToastLocator, toast_locator_for};
pub use tray::{MenuItem, Tray};
pub use window::{WindowId, WindowInfo, move_window, query_window};

/// NUL-terminated UTF-16, the string form the `...W` Win32 functions expect.
fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain(Some(0)).collect()
}
