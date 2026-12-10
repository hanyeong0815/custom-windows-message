//! Out-of-context WinEvent hooks: no DLL is injected into other processes.

use std::ptr::null_mut;

use windows_sys::Win32::UI::Accessibility::{
    HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent, WINEVENTPROC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};

/// Installed hook; unhooks on drop. The raw pointer makes this type `!Send`, so it is
/// always dropped on the thread that installed it, as `UnhookWinEvent` requires.
pub(crate) struct Hook(HWINEVENTHOOK);

impl Hook {
    /// `pid`/`tid` of 0 mean every process / thread.
    pub(crate) fn new(
        min: u32,
        max: u32,
        pid: u32,
        tid: u32,
        callback: WINEVENTPROC,
    ) -> Option<Hook> {
        // SAFETY: the callback is a static function. Events are delivered on the
        // calling thread while it pumps messages.
        let raw = unsafe {
            SetWinEventHook(
                min,
                max,
                null_mut(),
                callback,
                pid,
                tid,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        // `then` is lazy: no wrapper (and no unhook) is created for a null handle.
        (!raw.is_null()).then(|| Hook(raw))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: installed by this thread and removed only here.
        unsafe { UnhookWinEvent(self.0) };
    }
}
