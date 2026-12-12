//! The single message loop: window events, tray messages and config folder changes.
//!
//! Everything runs on the thread that calls [`run`]. Win32 callbacks cannot carry
//! user data, so the state is in thread-locals. A callback can arrive while another
//! one is still running (menus and some API calls pump messages), so the app is only
//! reached through `try_borrow_mut`: a re-entrant event is dropped, never a panic.
//! So the app never shows balloons itself: it returns their text, and they are shown
//! after the borrow has ended.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::rc::Rc;

use windows_sys::Win32::Foundation::{
    HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::INFINITE;
use windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_UNCLOAKED, MSG, MSGFLT_ALLOW, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    OBJID_WINDOW, PM_REMOVE, PeekMessageW, PostQuitMessage, QS_ALLINPUT, RegisterClassW,
    RegisterWindowMessageW, SPI_SETWORKAREA, TranslateMessage, WM_APP, WM_CLOSE, WM_DISPLAYCHANGE,
    WM_ENDSESSION, WM_LBUTTONUP, WM_QUIT, WM_RBUTTONUP, WM_SETTINGCHANGE, WNDCLASSW,
};

use crate::tray::{MenuItem, Tray};
use crate::wide;
use crate::win_event::Hook;
use crate::window::{WindowId, process_and_thread};

const TRAY_MESSAGE: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowEvent {
    Uncloaked,
    /// Also sent if a watched window is destroyed without being cloaked first.
    Cloaked,
    /// Also sent for the watched window when the display layout or work area changes.
    Moved,
}

pub enum Flow {
    Continue,
    /// Continue, and show this text in a balloon.
    Notify(String),
    Quit,
}

/// What the application does; implemented by the `core` crate.
pub trait App {
    /// For `Uncloaked`: return true to also receive `Moved` for this window until it
    /// is cloaked. Only one window is watched at a time; the latest wins.
    fn window_event(&mut self, event: WindowEvent, window: WindowId) -> bool;
    fn menu(&mut self) -> Vec<MenuItem>;
    fn command(&mut self, id: u32) -> Flow;
    /// Something in the watched folder changed. May fire more than once per save.
    /// Returns the text of a balloon to show, if any.
    fn files_changed(&mut self) -> Option<String>;
    /// The folder watch broke while running: `files_changed` will not come again.
    /// Returns the text of a balloon to show.
    fn watch_lost(&mut self) -> String;
    /// Called once after the tray exists and the folder watch is set up.
    /// `watching` is false if the folder cannot be watched: `files_changed` never comes.
    /// Returns the texts of the balloons to show, in order.
    fn started(&mut self, watching: bool) -> Vec<String>;
}

thread_local! {
    static APP: RefCell<Option<Box<dyn App>>> = const { RefCell::new(None) };
    // `Rc` so a handler can keep using the tray while the cell is not borrowed.
    static TRAY: RefCell<Option<Rc<Tray>>> = const { RefCell::new(None) };
    // The window being watched, with its location and destroy hooks.
    static WATCH: RefCell<Option<(WindowId, [Hook; 2])>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Runs the app on the current thread until `Flow::Quit`, `WM_CLOSE` or logoff.
/// A folder that cannot be watched only disables `files_changed`.
pub fn run(app: Box<dyn App>, tooltip: &str, watch_dir: &Path) -> io::Result<()> {
    let window = hidden_window()?;
    let _cloak_hook = Hook::new(
        EVENT_OBJECT_CLOAKED,
        EVENT_OBJECT_UNCLOAKED,
        0,
        0,
        Some(on_win_event),
    )
    .ok_or_else(|| io::Error::other("SetWinEventHook failed"))?;

    // SAFETY: the string is NUL-terminated.
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    TASKBAR_CREATED.set(taskbar_created);
    if taskbar_created != 0 {
        // If the user runs us elevated, UIPI would block Explorer's broadcast. Only
        // this one message is let through.
        // SAFETY: our own window; the optional result pointer may be null.
        unsafe { ChangeWindowMessageFilterEx(window.0, taskbar_created, MSGFLT_ALLOW, null_mut()) };
    }
    APP.set(Some(app));
    // Armed before `started`: a change made after the app reads the file in
    // `started` is reported, an earlier one is covered by that read.
    let watch = ChangeWatch::new(watch_dir);
    let tray = Rc::new(Tray::new(window.0, TRAY_MESSAGE, tooltip));
    TRAY.set(Some(Rc::clone(&tray)));
    tray.add();
    let watching = watch.is_some();
    for text in with_app(|app| app.started(watching)).unwrap_or_default() {
        tray.balloon(&text);
    }
    drop(tray); // the thread-local now holds the only reference

    let result = message_loop(watch);

    WATCH.set(None);
    TRAY.set(None); // removes the icon while its window still exists
    APP.set(None);
    result
}

fn message_loop(mut watch: Option<ChangeWatch>) -> io::Result<()> {
    let mut msg = MSG::default();
    loop {
        let handle: HANDLE = watch.as_ref().map_or(null_mut(), |w| w.0);
        let count = u32::from(watch.is_some());
        // Sleeps until there is input or the folder changes: no timeout, no polling.
        // SAFETY: `handle` is a live change handle whenever `count` is 1.
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(count, &handle, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if woke == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        if count == 1 && woke == WAIT_OBJECT_0 {
            // Re-arm before reading, so a write during the reload is not missed.
            let lost = !watch.as_ref().is_some_and(ChangeWatch::rearm);
            if lost {
                watch = None; // a handle that stays signaled would spin the loop
            }
            if let Some(text) = with_app(|app| app.files_changed()).flatten() {
                balloon(&text);
            }
            // Reported once: without a watch this branch is not reached again.
            if lost && let Some(text) = with_app(|app| app.watch_lost()) {
                balloon(&text);
            }
        }
        // Window messages and out-of-context WinEvents are delivered in here.
        // SAFETY: `msg` is a valid out pointer.
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if msg.message == WM_QUIT {
                return Ok(());
            }
            // SAFETY: `msg` was just filled by PeekMessageW.
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Calls `f` with the app; `None` if the app is already in use further up the stack.
fn with_app<T>(f: impl FnOnce(&mut dyn App) -> T) -> Option<T> {
    APP.with(|cell| {
        let mut app = cell.try_borrow_mut().ok()?;
        Some(f(app.as_mut()?.as_mut()))
    })
}

fn current_tray() -> Option<Rc<Tray>> {
    TRAY.with(|cell| cell.try_borrow().ok()?.clone())
}

/// Must not be called inside `with_app`: `Shell_NotifyIconW` can deliver events while
/// it waits, and they would be dropped.
fn balloon(text: &str) {
    if let Some(tray) = current_tray() {
        tray.balloon(text);
    }
}

fn watched_window() -> Option<WindowId> {
    WATCH.with(|cell| Some(cell.try_borrow().ok()?.as_ref()?.0))
}

/// Installs (`Some`) or removes (`None`) the hooks of the watched window.
fn set_watch(watch: Option<(WindowId, [Hook; 2])>) {
    WATCH.with(|cell| {
        if let Ok(mut current) = cell.try_borrow_mut() {
            *current = watch;
        }
    });
}

/// Location and destroy events only from the thread that owns `window`, so that cursor
/// and caret movement elsewhere never wakes us.
fn watch_hooks(window: WindowId) -> Option<(WindowId, [Hook; 2])> {
    // Both are non-zero; 0 would turn this into a global hook.
    let (pid, tid) = process_and_thread(window)?;
    // Two single-event hooks: one range would also deliver everything in between.
    let hook = |event| Hook::new(event, event, pid, tid, Some(on_win_event));
    let hooks = [
        hook(EVENT_OBJECT_LOCATIONCHANGE)?,
        hook(EVENT_OBJECT_DESTROY)?,
    ];
    Some((window, hooks))
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != CHILDID_SELF as i32 {
        return;
    }
    let window = WindowId::from_hwnd(hwnd);
    match event {
        EVENT_OBJECT_UNCLOAKED => {
            let wanted = with_app(|app| app.window_event(WindowEvent::Uncloaked, window));
            if wanted == Some(true) {
                set_watch(watch_hooks(window));
            }
        }
        EVENT_OBJECT_CLOAKED => {
            // Unhook first: it must happen even if the app cannot take the event.
            if watched_window() == Some(window) {
                set_watch(None);
            }
            with_app(|app| app.window_event(WindowEvent::Cloaked, window));
        }
        // A window destroyed while uncloaked never reports `CLOAKED`.
        EVENT_OBJECT_DESTROY if watched_window() == Some(window) => {
            set_watch(None);
            with_app(|app| app.window_event(WindowEvent::Cloaked, window));
        }
        // The thread's other windows also report these events; skip them.
        EVENT_OBJECT_LOCATIONCHANGE if watched_window() == Some(window) => {
            with_app(|app| app.window_event(WindowEvent::Moved, window));
        }
        _ => {}
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        TRAY_MESSAGE => {
            if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
                open_menu();
            }
            0
        }
        // Not forwarded: `OwnedWindow::drop` destroys the window after the loop ends.
        WM_CLOSE => {
            // SAFETY: no preconditions.
            unsafe { PostQuitMessage(0) };
            0
        }
        // The session really ends: Windows may kill us right after we return.
        WM_ENDSESSION if wparam != 0 => {
            if let Some(tray) = current_tray() {
                tray.remove();
            }
            // SAFETY: no preconditions.
            unsafe { PostQuitMessage(0) };
            0
        }
        // FR-04: monitors or the taskbar changed; let the app re-place the watched toast.
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE
            if message == WM_DISPLAYCHANGE || wparam == SPI_SETWORKAREA as WPARAM =>
        {
            if let Some(window) = watched_window() {
                with_app(|app| app.window_event(WindowEvent::Moved, window));
            }
            0
        }
        // Explorer restarted and forgot our icon.
        other if other != 0 && other == TASKBAR_CREATED.get() => {
            if let Some(tray) = current_tray() {
                tray.add();
            }
            0
        }
        // SAFETY: forwards the arguments Windows gave us.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn open_menu() {
    let (Some(tray), Some(items)) = (current_tray(), with_app(|app| app.menu())) else {
        return;
    };
    // The app is not borrowed here, so events keep flowing while the menu is open.
    let Some(id) = tray.show_menu(&items) else {
        return;
    };
    match with_app(|app| app.command(id)) {
        Some(Flow::Notify(text)) => tray.balloon(&text),
        // SAFETY: no preconditions.
        Some(Flow::Quit) => unsafe { PostQuitMessage(0) },
        Some(Flow::Continue) | None => {}
    }
}

/// A window of this thread, destroyed on drop.
pub(crate) struct OwnedWindow(pub(crate) HWND);

/// Never shown. A top-level window rather than a message-only one, because the
/// latter does not receive the `TaskbarCreated` broadcast.
fn hidden_window() -> io::Result<OwnedWindow> {
    let class = wide("custom-windows-message.hidden");
    // SAFETY: a null name returns the handle of the running exe.
    let instance = unsafe { GetModuleHandleW(null()) };
    let definition = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // A failure (including "already registered") shows up in CreateWindowExW.
    // SAFETY: `definition` and the class name it points to are valid for the call.
    unsafe { RegisterClassW(&definition) };
    // SAFETY: the class name is NUL-terminated; the other pointers may be null.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(OwnedWindow(hwnd))
}

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        // SAFETY: created by this thread and destroyed only here.
        unsafe { DestroyWindow(self.0) };
    }
}

/// Signaled when a file in the folder is written, created, renamed or deleted.
struct ChangeWatch(HANDLE);

impl ChangeWatch {
    fn new(dir: &Path) -> Option<ChangeWatch> {
        let dir = wide(dir);
        let filter = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
        // SAFETY: `dir` is NUL-terminated.
        let handle = unsafe { FindFirstChangeNotificationW(dir.as_ptr(), 0, filter) };
        (handle != INVALID_HANDLE_VALUE).then(|| ChangeWatch(handle))
    }

    fn rearm(&self) -> bool {
        // SAFETY: the handle is open until drop.
        unsafe { FindNextChangeNotification(self.0) != 0 }
    }
}

impl Drop for ChangeWatch {
    fn drop(&mut self) {
        // SAFETY: from FindFirstChangeNotificationW and closed only here.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}
