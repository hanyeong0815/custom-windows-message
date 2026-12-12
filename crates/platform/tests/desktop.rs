//! Integration tests of the public `platform` API against the real OS.
//!
//! Tests that need an interactive desktop session are ignored by default:
//! `cargo test -p platform -- --ignored --test-threads=1`
//!
//! `autostart::enable`/`disable` are deliberately not tested: they would change the
//! user's real startup list.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use std::{fs, process};

use platform::{
    App, Flow, MenuItem, Point, WindowEvent, WindowId, autostart, cursor_monitor,
    foreground_monitor, monitors, move_window, os_build, query_window, run, single_instance,
    toast_locator_for,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{
    GR_USEROBJECTS, GetCurrentProcess, GetCurrentThreadId, GetGuiResources, GetProcessHandleCount,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SMTO_NORMAL,
    SPI_SETWORKAREA, SendMessageTimeoutW, WM_APP, WM_CANCELMODE, WM_CLOSE, WM_DISPLAYCHANGE,
    WM_KEYDOWN, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETTINGCHANGE,
};

// ---- harness ---------------------------------------------------------------

type OnStarted = Box<dyn FnMut() -> Vec<String>>;
type OnWindow = Box<dyn FnMut(WindowEvent, WindowId) -> bool>;
type OnChange = Box<dyn FnMut()>;

struct TestApp {
    started: OnStarted,
    window: OnWindow,
    changed: OnChange,
}

impl Default for TestApp {
    fn default() -> Self {
        TestApp {
            started: Box::new(Vec::new),
            window: Box::new(|_, _| false),
            changed: Box::new(|| {}),
        }
    }
}

impl App for TestApp {
    fn window_event(&mut self, event: WindowEvent, window: WindowId) -> bool {
        (self.window)(event, window)
    }
    fn menu(&mut self) -> Vec<MenuItem> {
        Vec::new()
    }
    fn command(&mut self, _id: u32) -> Flow {
        Flow::Continue
    }
    fn files_changed(&mut self) -> Option<String> {
        (self.changed)();
        None
    }
    fn watch_lost(&mut self) -> String {
        String::new()
    }
    fn started(&mut self, _watching: bool) -> Vec<String> {
        (self.started)()
    }
}

fn thread_id() -> u32 {
    // SAFETY: no preconditions.
    unsafe { GetCurrentThreadId() }
}

/// The hidden window of the `run` call on thread `tid`. Matching the thread avoids
/// touching a real running instance of the app.
fn hidden_window_of(tid: u32) -> Option<HWND> {
    let class: Vec<u16> = "custom-windows-message.hidden\0".encode_utf16().collect();
    let mut hwnd = null_mut();
    loop {
        // SAFETY: the class name is NUL-terminated; null parent means top level.
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, class.as_ptr(), null()) };
        if hwnd.is_null() {
            return None;
        }
        // SAFETY: a null pid pointer is allowed.
        if unsafe { GetWindowThreadProcessId(hwnd, null_mut()) } == tid {
            return Some(hwnd);
        }
    }
}

fn close_loop(tid: u32) {
    if let Some(hwnd) = hidden_window_of(tid) {
        // SAFETY: WM_CLOSE carries no pointers.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    }
}

/// Closes the loop of the current thread if the test takes longer than `limit`, and
/// kills the process if even that does not end it. Disarmed on drop.
struct Watchdog {
    _disarm: mpsc::Sender<()>,
    fired: Arc<AtomicBool>,
}

impl Watchdog {
    fn new(limit: Duration) -> Watchdog {
        let (disarm, rx) = mpsc::channel::<()>();
        let fired = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&fired);
        let tid = thread_id();
        thread::spawn(move || {
            if rx.recv_timeout(limit) != Err(RecvTimeoutError::Timeout) {
                return;
            }
            flag.store(true, Ordering::SeqCst);
            close_loop(tid);
            if rx.recv_timeout(Duration::from_secs(10)) == Err(RecvTimeoutError::Timeout) {
                eprintln!("watchdog: run() did not return after WM_CLOSE, aborting");
                process::exit(101);
            }
        });
        Watchdog {
            _disarm: disarm,
            fired,
        }
    }

    fn fired(&self) -> bool {
        self.fired.load(Ordering::SeqCst)
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("cwm-platform-{}-{tag}", process::id()));
        fs::create_dir_all(&path).expect("create temp dir");
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_until(what: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while !what() {
        if Instant::now() > end {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Runs the loop on this thread and `driver` on another one, which starts once the
/// app has started. The loop is closed when `driver` returns.
fn run_with_driver<T: Send + 'static>(
    watch_dir: &Path,
    driver: impl FnOnce(&AtomicUsize) -> T + Send + 'static,
) -> T {
    let changes = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let counter = Arc::clone(&changes);
    let tid = thread_id();
    let driver = thread::spawn(move || {
        started_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("App::started was not called");
        // Let `started` return and the loop begin.
        thread::sleep(Duration::from_millis(500));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver(&changes)));
        close_loop(tid);
        result
    });

    let watchdog = Watchdog::new(Duration::from_secs(30));
    let app = TestApp {
        started: Box::new(move || {
            let _ = started_tx.send(());
            Vec::new()
        }),
        changed: Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
        ..Default::default()
    };
    run(Box::new(app), "platform test", watch_dir).expect("run() failed");
    assert!(
        !watchdog.fired(),
        "the loop had to be closed by the watchdog"
    );
    match driver.join().expect("driver thread") {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

// ---- toast round trip (FR-01, FR-02 move, FR-07 test notification) ---------

#[derive(Default)]
struct Seen {
    /// `class / exe` of every uncloaked window, to explain a failure.
    uncloaked: Vec<String>,
    toast: Option<WindowId>,
    moved_events: u32,
    moves: u32,
    reached_target: bool,
    cloaked: bool,
}

#[test]
#[ignore = "needs a desktop session with notifications turned on; shows a real toast"]
fn balloon_toast_is_detected_moved_and_released() {
    // The product runs per-monitor aware; without this the coordinates are virtualized.
    // SAFETY: passes a predefined context value.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let build = os_build().expect("RtlGetVersion");
    let locator = toast_locator_for(build).expect("this test needs Windows 11");
    let work = monitors()
        .into_iter()
        .find(|m| m.primary)
        .expect("primary monitor")
        .work_area;
    let target = Point {
        x: work.left + 100,
        y: work.top + 100,
    };

    let seen = Rc::new(RefCell::new(Seen::default()));
    let state = Rc::clone(&seen);
    let tid = thread_id();
    let app = TestApp {
        started: Box::new(|| vec!["integration test toast".into()]),
        window: Box::new(move |event, window| {
            let mut seen = state.borrow_mut();
            match event {
                WindowEvent::Uncloaked => {
                    let Some(info) = query_window(window) else {
                        return false;
                    };
                    seen.uncloaked
                        .push(format!("{} / {}", info.class, info.exe));
                    if seen.toast.is_some() || !locator.is_toast(&info) {
                        return false;
                    }
                    seen.toast = Some(window);
                    seen.moves += u32::from(move_window(window, target));
                    true
                }
                WindowEvent::Moved => {
                    // `Moved` must only ever come for the window we asked for.
                    assert_eq!(Some(window), seen.toast);
                    seen.moved_events += 1;
                    let Some(info) = query_window(window) else {
                        return false;
                    };
                    if (info.rect.left, info.rect.top) == (target.x, target.y) {
                        seen.reached_target = true;
                    } else if !info.cloaked && seen.moves < 32 {
                        seen.moves += u32::from(move_window(window, target));
                    }
                    false
                }
                WindowEvent::Cloaked => {
                    if seen.toast == Some(window) {
                        seen.cloaked = true;
                        close_loop(tid);
                    }
                    false
                }
            }
        }),
        ..Default::default()
    };

    let dir = TempDir::new("toast");
    let watchdog = Watchdog::new(Duration::from_secs(60));
    run(Box::new(app), "platform test", &dir.0).expect("run() failed");

    let seen = seen.borrow();
    println!(
        "build {build}, moved events {}, move calls {}, uncloaked windows {:?}",
        seen.moved_events, seen.moves, seen.uncloaked
    );
    assert!(
        !seen.uncloaked.is_empty(),
        "no window was uncloaked: the toast never appeared (Do not disturb / focus assist, \
         notifications off, locked session) or the cloak hook delivers nothing"
    );
    assert!(
        seen.toast.is_some(),
        "windows were uncloaked but none passed is_toast: {:?}. Either the notification was \
         suppressed (Do not disturb) or the detection rule does not match this build",
        seen.uncloaked
    );
    assert!(seen.moves > 0, "move_window rejected every request");
    assert!(
        seen.moved_events > 0,
        "toast detected but no Moved event: location hook missing"
    );
    assert!(
        seen.reached_target,
        "toast never reported the requested position {target:?}"
    );
    assert!(seen.cloaked, "no Cloaked event for the toast within 60s");
    assert!(!watchdog.fired());
}

// ---- display / work area changes (FR-04) ------------------------------------

/// Sends the message to our own hidden window only (never `HWND_BROADCAST`: nothing
/// on the system changed) and returns how many `Moved` events it caused. Sent rather
/// than posted: it returns after the handler ran, and `WM_SETTINGCHANGE` carries a
/// pointer parameter.
fn moved_caused_by(tid: u32, moved: &AtomicUsize, message: u32, wparam: usize) -> usize {
    let hwnd = hidden_window_of(tid).expect("hidden window");
    let before = moved.load(Ordering::SeqCst);
    // SAFETY: `hwnd` is our own window; a null lparam is valid for both messages.
    let sent =
        unsafe { SendMessageTimeoutW(hwnd, message, wparam, 0, SMTO_NORMAL, 5000, null_mut()) };
    assert_ne!(sent, 0, "message {message:#x} was not delivered");
    moved.load(Ordering::SeqCst) - before
}

#[test]
#[ignore = "needs a desktop session with notifications turned on; shows a real toast"]
fn display_and_work_area_changes_report_moved_only_while_following() {
    let locator =
        toast_locator_for(os_build().expect("RtlGetVersion")).expect("this test needs Windows 11");
    let moved = Arc::new(AtomicUsize::new(0));
    let following = Arc::new(AtomicBool::new(false));
    let released = Arc::new(AtomicBool::new(false));

    let tid = thread_id();
    let (count, follow, release) = (moved.clone(), following.clone(), released.clone());
    let driver = thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            assert!(
                wait_until(|| follow.load(Ordering::SeqCst)),
                "no toast to follow (Do not disturb?)"
            );
            // Wait out the slide-in animation, so that its location events are not counted.
            let mut last = usize::MAX;
            while last != count.load(Ordering::SeqCst) {
                last = count.load(Ordering::SeqCst);
                thread::sleep(Duration::from_secs(1));
            }
            let all = || {
                [
                    (WM_SETTINGCHANGE, 0),
                    (WM_SETTINGCHANGE, SPI_SETWORKAREA as usize),
                    (WM_DISPLAYCHANGE, 32),
                ]
                .map(|(message, wparam)| moved_caused_by(tid, &count, message, wparam))
            };
            let during = all();
            assert!(!release.load(Ordering::SeqCst), "toast closed too early");
            assert_eq!(during, [0, 1, 1], "while following");
            // A toast stays for about 5 s by default, longer if the user chose so.
            assert!(
                (0..6).any(|_| wait_until(|| release.load(Ordering::SeqCst))),
                "the toast was not cloaked"
            );
            assert_eq!(all(), [0, 0, 0], "after the followed toast is gone");
        });
        close_loop(tid);
        result
    });

    let mut toast = None;
    let app = TestApp {
        started: Box::new(|| vec!["display change test toast".into()]),
        window: Box::new(move |event, window| match event {
            WindowEvent::Uncloaked => {
                let is_toast =
                    toast.is_none() && query_window(window).is_some_and(|i| locator.is_toast(&i));
                if is_toast {
                    toast = Some(window);
                    following.store(true, Ordering::SeqCst);
                }
                is_toast
            }
            WindowEvent::Moved => {
                moved.fetch_add(1, Ordering::SeqCst);
                false
            }
            WindowEvent::Cloaked => {
                if toast == Some(window) {
                    released.store(true, Ordering::SeqCst);
                }
                false
            }
        }),
        ..Default::default()
    };

    let dir = TempDir::new("display");
    let watchdog = Watchdog::new(Duration::from_secs(60));
    run(Box::new(app), "platform test", &dir.0).expect("run() failed");
    if let Err(panic) = driver.join().expect("driver thread") {
        std::panic::resume_unwind(panic);
    }
    assert!(!watchdog.fired());
}

// ---- folder watch (FR-08) --------------------------------------------------

#[test]
#[ignore = "needs a desktop session (message loop and tray)"]
fn every_save_in_the_watched_folder_is_reported() {
    let dir = TempDir::new("watch");
    let path = dir.0.clone();
    run_with_driver(&dir.0, move |changes| {
        let config = path.join("config.ini");
        let temp = path.join("config.ini.tmp");
        // Each step must be reported on its own: this fails if the watch is not re-armed.
        let step = |name: &str, action: &dyn Fn() -> std::io::Result<()>| {
            thread::sleep(Duration::from_millis(300)); // let duplicates of the last step arrive
            let before = changes.load(Ordering::SeqCst);
            action().expect(name);
            assert!(
                wait_until(|| changes.load(Ordering::SeqCst) > before),
                "files_changed not called after: {name}"
            );
        };
        step("create", &|| fs::write(&config, "a = 1"));
        step("overwrite", &|| fs::write(&config, "a = 22"));
        // The way many editors save: write a temp file, then rename over the target.
        fs::write(&temp, "a = 333").expect("write temp");
        step("rename over", &|| fs::rename(&temp, &config));
        step("delete", &|| fs::remove_file(&config));
    });
}

#[test]
#[ignore = "needs a desktop session (message loop and tray)"]
fn deleting_the_watched_folder_neither_spins_nor_hangs_the_loop() {
    let dir = TempDir::new("gone");
    let path = dir.0.clone();
    let calls = run_with_driver(&dir.0, move |changes| {
        fs::remove_dir(&path).expect("remove watched dir");
        thread::sleep(Duration::from_secs(1));
        changes.load(Ordering::SeqCst)
    });
    assert!(calls < 10, "files_changed called {calls} times: busy loop");
}

#[test]
#[ignore = "needs a desktop session (message loop and tray)"]
fn a_folder_that_cannot_be_watched_does_not_stop_the_app() {
    let missing = std::env::temp_dir().join(format!("cwm-platform-{}-missing", process::id()));
    let calls = run_with_driver(&missing, |changes| changes.load(Ordering::SeqCst));
    assert_eq!(calls, 0);
}

// ---- handle release ---------------------------------------------------------

/// `(kernel handles, USER objects)` of this process.
fn handle_counts() -> (u32, u32) {
    let mut kernel = 0;
    // SAFETY: pseudo handle of this process and a valid out pointer.
    let ok = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut kernel) };
    assert_ne!(ok, 0);
    // SAFETY: pseudo handle of this process.
    let user = unsafe { GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS) };
    (kernel, user)
}

/// Covers the Drop wrappers reachable through `run`: hidden window, WinEvent hook,
/// folder watch and tray. A leak of one object per call exceeds the tolerance.
#[test]
#[ignore = "needs a desktop session; adds and removes the tray icon repeatedly"]
fn repeated_run_does_not_leak_handles() {
    const ROUNDS: u32 = 40;
    let dir = TempDir::new("leak");
    let tid = thread_id();
    let _watchdog = Watchdog::new(Duration::from_secs(60));
    let once = || {
        let app = TestApp {
            started: Box::new(move || {
                close_loop(tid);
                Vec::new()
            }),
            ..Default::default()
        };
        run(Box::new(app), "platform test", &dir.0).expect("run() failed");
    };
    for _ in 0..3 {
        once(); // warm up: the first calls load DLLs and caches
    }
    let before = handle_counts();
    for _ in 0..ROUNDS {
        once();
    }
    let after = handle_counts();
    println!("(kernel, user) before {before:?}, after {ROUNDS} runs {after:?}");
    assert!(
        after.0 < before.0 + ROUNDS / 2,
        "kernel handles grew: {before:?} -> {after:?}"
    );
    assert!(
        after.1 < before.1 + ROUNDS / 2,
        "USER objects grew: {before:?} -> {after:?}"
    );
}

// ---- tray menu (FR-07) ------------------------------------------------------

struct MenuApp {
    commands: Rc<RefCell<Vec<u32>>>,
    started: mpsc::Sender<()>,
}

impl App for MenuApp {
    fn window_event(&mut self, _event: WindowEvent, _window: WindowId) -> bool {
        false
    }
    fn menu(&mut self) -> Vec<MenuItem> {
        [
            (11, "first", false),
            (22, "second", true),
            (33, "third", false),
        ]
        .map(|(id, label, checked)| MenuItem { id, label, checked })
        .into()
    }
    fn command(&mut self, id: u32) -> Flow {
        self.commands.borrow_mut().push(id);
        Flow::Quit
    }
    fn files_changed(&mut self) -> Option<String> {
        None
    }
    fn watch_lost(&mut self) -> String {
        String::new()
    }
    fn started(&mut self, _watching: bool) -> Vec<String> {
        let _ = self.started.send(());
        Vec::new()
    }
}

/// Whether thread `tid` has a popup menu on screen (`#32768` is the system menu class).
fn menu_open(tid: u32) -> bool {
    let class: Vec<u16> = "#32768\0".encode_utf16().collect();
    let mut hwnd = null_mut();
    loop {
        // SAFETY: the class name is NUL-terminated; null parent means top level.
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, class.as_ptr(), null()) };
        if hwnd.is_null() {
            return false;
        }
        // SAFETY: plain queries; a null pid pointer is allowed.
        let ours = unsafe { GetWindowThreadProcessId(hwnd, null_mut()) } == tid
            && unsafe { IsWindowVisible(hwnd) } != 0;
        if ours {
            return true;
        }
    }
}

/// Posts to our own hidden window only; no input is injected into the system.
fn post(tid: u32, message: u32, wparam: usize, lparam: u32) {
    let hwnd = hidden_window_of(tid).expect("hidden window");
    // SAFETY: none of the messages used here carries a pointer.
    assert_ne!(
        unsafe { PostMessageW(hwnd, message, wparam, lparam as isize) },
        0
    );
}

/// `WM_APP + 1` is the private tray callback message of `app_loop.rs`.
#[test]
#[ignore = "needs a desktop session; opens the tray menu at the mouse cursor and takes focus; do not use the keyboard or mouse while it runs"]
fn tray_menu_reports_the_chosen_id_and_nothing_on_escape() {
    let tid = thread_id();
    let (started, started_rx) = mpsc::channel();
    let driver = thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            started_rx
                .recv_timeout(Duration::from_secs(10))
                .expect("App::started was not called");
            let open = |click| {
                post(tid, WM_APP + 1, 0, click);
                assert!(wait_until(|| menu_open(tid)), "the menu did not open");
            };
            let key = |vk: u16| post(tid, WM_KEYDOWN, usize::from(vk), 0);

            open(WM_RBUTTONUP);
            key(VK_ESCAPE);
            assert!(wait_until(|| !menu_open(tid)), "Esc did not close the menu");

            open(WM_LBUTTONUP);
            key(VK_DOWN);
            key(VK_DOWN);
            key(VK_RETURN);
            // `Flow::Quit` ends the loop, which destroys the hidden window.
            assert!(
                wait_until(|| hidden_window_of(tid).is_none()),
                "the loop did not end after choosing an item"
            );
        });
        // Never leave a menu on the user's screen.
        if let Some(hwnd) = hidden_window_of(tid) {
            // SAFETY: WM_CANCELMODE carries no pointers.
            unsafe { PostMessageW(hwnd, WM_CANCELMODE, 0, 0) };
            close_loop(tid);
        }
        result
    });

    let commands = Rc::new(RefCell::new(Vec::new()));
    let app = MenuApp {
        commands: Rc::clone(&commands),
        started,
    };
    let dir = TempDir::new("menu");
    let watchdog = Watchdog::new(Duration::from_secs(30));
    run(Box::new(app), "platform test", &dir.0).expect("run() failed");
    if let Err(panic) = driver.join().expect("driver thread") {
        std::panic::resume_unwind(panic);
    }
    assert!(!watchdog.fired());
    // Exactly one command: the escaped menu reported nothing.
    assert_eq!(*commands.borrow(), [22]);
}

// ---- monitors (FR-03) -------------------------------------------------------

#[test]
#[ignore = "needs a desktop session with a cursor and a foreground window"]
fn monitor_list_is_consistent_with_cursor_and_foreground() {
    let all = monitors();
    println!("{all:#?}");
    assert!(!all.is_empty());
    assert_eq!(all.iter().filter(|m| m.primary).count(), 1);
    for monitor in &all {
        assert!(monitor.work_area.width() > 0 && monitor.work_area.height() > 0);
        assert!(monitor.number > 0, "unparsed device name: {monitor:?}");
        // `monitor = N` in the config must select exactly one monitor.
        assert_eq!(all.iter().filter(|m| m.number == monitor.number).count(), 1);
    }
    let cursor = cursor_monitor().expect("cursor monitor (locked session?)");
    assert!(all.contains(&cursor), "{cursor:?}");
    let foreground = foreground_monitor().expect("foreground monitor (no foreground window?)");
    assert!(all.contains(&foreground), "{foreground:?}");
}

// ---- no desktop needed ------------------------------------------------------

const CHILD_MUTEX: &str = "CWM_PLATFORM_TEST_MUTEX";
const CHILD_REFUSED: i32 = 42;

/// The in-process case is a unit test in `shell.rs`; the product needs it across processes.
#[test]
fn another_process_is_refused_while_the_guard_lives() {
    if let Ok(name) = std::env::var(CHILD_MUTEX) {
        let refused = single_instance(&name).is_none();
        process::exit(if refused { CHILD_REFUSED } else { 0 });
    }
    let name = format!("platform-test-xproc-{}", process::id());
    let child = || {
        process::Command::new(std::env::current_exe().expect("test exe"))
            .args([
                "--exact",
                "another_process_is_refused_while_the_guard_lives",
            ])
            .env(CHILD_MUTEX, &name)
            .output()
            .expect("spawn child")
            .status
            .code()
    };
    let guard = single_instance(&name);
    assert!(guard.is_some());
    assert_eq!(child(), Some(CHILD_REFUSED));
    drop(guard);
    assert_eq!(child(), Some(0));
}

#[test]
fn autostart_reports_a_missing_value_as_disabled() {
    let name = format!("cwm-platform-test-missing-{}", process::id());
    assert!(!autostart::is_enabled(&name, Path::new(r"C:\app.exe")));
}
