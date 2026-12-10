//! Phase 0 measurement tool (docs/design/phase0.md). Not product code.
//!
//! Prints one line per WinEvent on a top-level window. Never reads window titles or contents.
//!
//! Usage: poc_probe [--seconds N] [--move x,y] [--tray]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TOAST_CLASS: &str = "Windows.UI.Core.CoreWindow";
const TOAST_EXE: &str = "ShellExperienceHost.exe";
const MAX_MOVES_PER_SHOW: u32 = 3;

// The WinEvent callback takes no user data, so state lives in thread-locals.
thread_local! {
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    static MOVE_TO: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    // hwnd -> (class, exe), so that events for already destroyed windows can still be named.
    static SEEN: RefCell<HashMap<usize, (String, String)>> = RefCell::new(HashMap::new());
    // hwnd -> moves attempted since its last UNCLOAKED.
    static MOVES: RefCell<HashMap<usize, u32>> = RefCell::new(HashMap::new());
}

struct Args {
    seconds: u32,
    move_to: Option<(i32, i32)>,
    tray: bool,
}

fn parse_args() -> Option<Args> {
    let mut args = Args {
        seconds: 30,
        move_to: None,
        tray: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--seconds" => args.seconds = it.next()?.parse().ok()?,
            "--move" => {
                let value = it.next()?;
                let (x, y) = value.split_once(',')?;
                args.move_to = Some((x.parse().ok()?, y.parse().ok()?));
            }
            "--tray" => args.tray = true,
            _ => return None,
        }
    }
    Some(args)
}

/// One line per call, flushed immediately because stdout is usually redirected to a file.
/// Write errors are ignored: `println!` would panic inside the callback.
fn emit(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful OpenProcess and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

struct Hook(HWINEVENTHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: the hook was installed by this thread and is removed only here.
        unsafe { UnhookWinEvent(self.0) };
    }
}

/// Tray icon on a hidden window, only to measure the resource baseline.
struct Tray(NOTIFYICONDATAW);

impl Tray {
    fn new() -> Option<Tray> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: "STATIC" is a predefined class, the string is NUL-terminated and every
        // other pointer argument is allowed to be null. The window dies with the process.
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
                null_mut(),
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        // SAFETY: NOTIFYICONDATAW is a plain C struct for which all-zero is valid.
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_TIP;
        // SAFETY: a null instance with IDI_APPLICATION loads a shared system icon.
        data.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
        for (dst, src) in data.szTip.iter_mut().zip("poc_probe".encode_utf16()) {
            *dst = src;
        }
        // SAFETY: `data` is initialized and cbSize matches its type.
        (unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0).then_some(Tray(data))
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: same initialized struct that was used for NIM_ADD.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.0) };
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer is valid for the length passed; a stale hwnd just returns 0.
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// File name of the executable that owns the window, "?" if it cannot be read.
fn exe_name(hwnd: HWND) -> String {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // SAFETY: plain call with a query-only access right.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return "?".into();
    }
    let process = ProcessHandle(raw);
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is open and `len` holds the capacity of `buf`.
    let ok = unsafe {
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
    };
    if ok == 0 {
        return "?".into();
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit('\\').next().unwrap_or("?").to_string()
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    // SAFETY: RECT is a plain C struct for which all-zero is valid.
    let mut rect: RECT = unsafe { zeroed() };
    // SAFETY: `rect` is a valid out pointer.
    (unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then_some(rect)
}

fn fmt_rect(r: &RECT) -> String {
    format!("({},{},{},{})", r.left, r.top, r.right, r.bottom)
}

/// Style, position, monitor and visibility of a live window, plus whether it may be moved:
/// known to be uncloaked and shorter than its monitor's work area. The second check rules out
/// the notification center, which shares the toast's class, exe and styles but fills the
/// work area height.
fn window_state(hwnd: HWND) -> (String, bool) {
    // SAFETY: reading window longs has no memory-safety preconditions.
    let (style, exstyle) = unsafe {
        (
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    let rect = window_rect(hwnd);

    // SAFETY: MONITORINFO is a plain C struct for which all-zero is valid.
    let mut info: MONITORINFO = unsafe { zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: the monitor handle is used immediately and cbSize is set.
    let has_monitor =
        unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }
            != 0;
    let monitor = if has_monitor {
        let primary = info.dwFlags & MONITORINFOF_PRIMARY != 0;
        format!("{} primary={primary}", fmt_rect(&info.rcMonitor))
    } else {
        "?".into()
    };

    // SAFETY: plain query.
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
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
    let cloaked = (hr >= 0).then_some(cloaked);

    let height = |r: &RECT| r.bottom - r.top;
    let movable = cloaked == Some(0)
        && has_monitor
        && rect.is_some_and(|r| height(&r) < height(&info.rcWork));

    let rect = rect.map_or("?".into(), |r| fmt_rect(&r));
    let cloaked = cloaked.map_or("?".into(), |c| c.to_string());
    let text = format!(
        "style={style:#010x} exstyle={exstyle:#010x} rect={rect} mon={monitor} visible={visible} cloaked={cloaked}"
    );
    (text, movable)
}

/// Moves a toast candidate to `(x, y)` unless it is already there or this show cycle has
/// used up its moves. The toast window is reused: the shell snaps it back about 110 ms after
/// each uncloak, so a single move per hwnd is not enough.
fn move_window(hwnd: HWND, x: i32, y: i32) {
    // The position check also stops the loop caused by our own LOCATIONCHANGE.
    if window_rect(hwnd).is_none_or(|r| r.left == x && r.top == y) {
        return;
    }
    // ponytail: fixed cap per uncloak cycle; if the OS keeps overriding, we give up instead
    // of ping-ponging. Phase 1 decides the real policy from these logs.
    let allowed = MOVES.with_borrow_mut(|moves| {
        let used = moves.entry(hwnd as usize).or_insert(0);
        *used += 1;
        *used <= MAX_MOVES_PER_SHOW
    });
    if !allowed {
        return;
    }
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: only repositions; an invalid or protected hwnd makes the call fail.
    let ok = unsafe { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, flags) } != 0;
    // SAFETY: reads the thread's last error right after the call.
    let error = if ok { 0 } else { unsafe { GetLastError() } };
    let after = window_rect(hwnd).map_or("?".into(), |r| fmt_rect(&r));
    emit(&format!(
        "{:>7} MOVE hwnd={:#x} to=({x},{y}) ok={ok} error={error} rect={after}",
        elapsed_ms(),
        hwnd as usize
    ));
}

fn elapsed_ms() -> u128 {
    START.get().map_or(0, |s| s.elapsed().as_millis())
}

/// Out-of-context hook, so no DLL is injected into other processes.
fn hook_events(min: u32, max: u32) -> Option<Hook> {
    // SAFETY: `on_event` is a static function and is delivered on the calling thread,
    // which runs the message loop. The returned wrapper unhooks on that same thread.
    let raw = unsafe {
        SetWinEventHook(
            min,
            max,
            null_mut(),
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    // `then` is lazy: no wrapper (and no unhook) is created for a null handle.
    (!raw.is_null()).then(|| Hook(raw))
}

fn event_name(event: u32) -> String {
    match event {
        EVENT_OBJECT_CREATE => "CREATE",
        EVENT_OBJECT_DESTROY => "DESTROY",
        EVENT_OBJECT_SHOW => "SHOW",
        EVENT_OBJECT_HIDE => "HIDE",
        EVENT_OBJECT_REORDER => "REORDER",
        EVENT_OBJECT_FOCUS => "FOCUS",
        EVENT_OBJECT_STATECHANGE => "STATECHANGE",
        EVENT_OBJECT_LOCATIONCHANGE => "LOCATIONCHANGE",
        EVENT_OBJECT_CLOAKED => "CLOAKED",
        EVENT_OBJECT_UNCLOAKED => "UNCLOAKED",
        other => return format!("{other:#06x}"),
    }
    .into()
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    time: u32,
) {
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != CHILDID_SELF as i32 {
        return;
    }
    let key = hwnd as usize;
    // SAFETY: GetAncestor accepts any hwnd value and returns null for a dead one.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    // State is read now, when the callback runs, not when the event was raised.
    let (class, exe, (state, movable)) = if root == hwnd {
        let (class, exe) = (class_name(hwnd), exe_name(hwnd));
        SEEN.with_borrow_mut(|seen| seen.insert(key, (class.clone(), exe.clone())));
        (class, exe, window_state(hwnd))
    } else if root.is_null() {
        match SEEN.with_borrow(|seen| seen.get(&key).cloned()) {
            Some((class, exe)) => (class, exe, ("gone".into(), false)),
            None => return,
        }
    } else {
        return; // child window
    };
    match event {
        EVENT_OBJECT_DESTROY => {
            SEEN.with_borrow_mut(|seen| seen.remove(&key));
            MOVES.with_borrow_mut(|moves| moves.remove(&key));
        }
        EVENT_OBJECT_UNCLOAKED => {
            MOVES.with_borrow_mut(|moves| moves.remove(&key));
        }
        _ => {}
    }

    let ms = elapsed_ms();
    // `time` is the tick count when the event was generated (resolution about 16 ms).
    // SAFETY: GetTickCount has no preconditions.
    let lag = unsafe { GetTickCount() }.wrapping_sub(time);
    emit(&format!(
        "{ms:>7} {:<14} t={time} lag={lag} hwnd={key:#x} class={class} exe={exe} {state}",
        event_name(event)
    ));

    // No RefCell borrow is held here: SetWindowPos may re-enter this callback, so the
    // re-entrant event line can be printed before this call's MOVE line.
    if let Some((x, y)) = MOVE_TO.get()
        && movable
        && class == TOAST_CLASS
        && exe.eq_ignore_ascii_case(TOAST_EXE)
    {
        move_window(hwnd, x, y);
    }
}

fn main() {
    let Some(args) = parse_args() else {
        eprintln!("usage: poc_probe [--seconds N] [--move x,y] [--tray]");
        std::process::exit(2);
    };
    // Examples do not get the app manifest, so opt in here to see physical pixels.
    // SAFETY: called before any window is created or measured.
    if unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } == 0 {
        eprintln!("warning: DPI awareness not set, coordinates may be scaled");
    }
    START.set(Some(Instant::now()));
    MOVE_TO.set(args.move_to);

    // Hooks first: process::exit skips Drop, so no tray icon may exist yet on this path.
    let (Some(_objects), Some(_cloaks)) = (
        hook_events(EVENT_OBJECT_CREATE, EVENT_OBJECT_LOCATIONCHANGE),
        hook_events(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ) else {
        eprintln!("SetWinEventHook failed");
        std::process::exit(1);
    };

    let _tray = if args.tray { Tray::new() } else { None };
    if args.tray && _tray.is_none() {
        eprintln!("warning: tray icon could not be added");
    }

    if args.seconds > 0 {
        let millis = args.seconds.saturating_mul(1000);
        // SAFETY: a thread timer without a callback; it posts WM_TIMER to this thread.
        if unsafe { SetTimer(null_mut(), 0, millis, None) } == 0 {
            eprintln!("SetTimer failed");
            return;
        }
    }
    emit("READY");

    // SAFETY: MSG is a plain C struct for which all-zero is valid.
    let mut msg: MSG = unsafe { zeroed() };
    // SAFETY: `msg` is a valid out pointer.
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        if msg.message == WM_TIMER && msg.hwnd.is_null() {
            break; // the one-shot exit timer
        }
        // SAFETY: `msg` was just filled by GetMessageW.
        unsafe { DispatchMessageW(&msg) };
    }
}
