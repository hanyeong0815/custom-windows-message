//! FR-12 PoC: moves KakaoTalk's own popup. See docs/design/popup-fr12.md.
//!
//! Event based only: a global SHOW/CREATE hook spots the popup, then LOCATIONCHANGE,
//! DESTROY and HIDE hooks limited to the popup's thread keep it in place until it is
//! hidden or destroyed. Window titles and contents are never read.
//!
//! Diagnostics go to stderr only, and only about KakaoTalk's windows.

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Write};
use std::ptr::null_mut;

use placement::{Anchor, place};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, GWL_EXSTYLE, GWL_STYLE, GetMessageW,
    GetWindowLongW, MSG, OBJID_WINDOW, TranslateMessage, WS_POPUP,
};

use crate::constants::*;
use crate::win_event::Hook;
use crate::window::{WindowId, class_name, process_and_thread, window_rect, work_area};
use crate::{Point, Rect, WindowInfo, move_window, query_window};

/// Names of the popup conditions `w` fails; empty means it is the Kakao popup at the
/// moment it is first shown (docked to a work area corner). After we move it, this no
/// longer holds: track it by handle instead.
fn popup_failures(w: &WindowInfo, style: u32, exstyle: u32) -> Vec<&'static str> {
    failed([
        ("exe", w.exe.eq_ignore_ascii_case(KAKAO_EXE)),
        ("class", w.class == KAKAO_POPUP_CLASS),
        ("WS_POPUP", style & WS_POPUP != 0),
        (
            "exstyle",
            exstyle & KAKAO_POPUP_EXSTYLE == KAKAO_POPUP_EXSTYLE,
        ),
        ("width", KAKAO_POPUP_WIDTH.contains(&w.rect.width())),
        ("height", w.rect.height() <= KAKAO_POPUP_MAX_HEIGHT),
        ("corner", docked_to_corner(w.rect, w.work_area)),
    ])
}

/// Names of the shadow conditions `s` fails; empty only for the shadow of this popup,
/// not of a Kakao chat or main window: same thread, popup size + 8, and either still at
/// Kakao's corner or already beside the popup.
fn shadow_failures(s: &WindowInfo, popup: &WindowInfo) -> Vec<&'static str> {
    let beside_popup = (s.rect.left, s.rect.top)
        == (
            popup.rect.left + KAKAO_SHADOW_OFFSET.0,
            popup.rect.top + KAKAO_SHADOW_OFFSET.1,
        );
    let height_off = (s.rect.height() - popup.rect.height() - KAKAO_SHADOW_GROW).abs();
    failed([
        ("exe", s.exe.eq_ignore_ascii_case(KAKAO_EXE)),
        ("class", s.class == KAKAO_SHADOW_CLASS),
        ("pid/tid", (s.pid, s.tid) == (popup.pid, popup.tid)),
        (
            "width",
            s.rect.width() == popup.rect.width() + KAKAO_SHADOW_GROW,
        ),
        ("height", height_off <= KAKAO_SHADOW_HEIGHT_SLACK),
        (
            "position",
            beside_popup || docked_to_corner(s.rect, s.work_area),
        ),
    ])
}

fn failed<const N: usize>(checks: [(&'static str, bool); N]) -> Vec<&'static str> {
    checks
        .into_iter()
        .filter_map(|(name, ok)| (!ok).then_some(name))
        .collect()
}

#[cfg(test)]
fn is_kakao_popup(w: &WindowInfo, style: u32, exstyle: u32) -> bool {
    popup_failures(w, style, exstyle).is_empty()
}

#[cfg(test)]
fn is_popup_shadow(s: &WindowInfo, popup: &WindowInfo) -> bool {
    shadow_failures(s, popup).is_empty()
}

/// One stderr line. Not `eprintln!`: it panics when stderr is a closed pipe, and a panic
/// inside the WinEvent callback aborts the process.
fn diag(line: fmt::Arguments) {
    let _ = writeln!(io::stderr(), "[kakao] {line}");
}

/// A Kakao popup/shadow window was seen: its properties and what we did with it.
fn diag_seen(event: u32, info: &WindowInfo, style: u32, exstyle: u32, verdict: fmt::Arguments) {
    let (r, a) = (info.rect, info.work_area);
    diag(format_args!(
        "{} class={} exe={} style=0x{style:08X} exstyle=0x{exstyle:08X} \
         rect=({},{} {}x{}) work=({},{} {}x{}) -> {verdict}",
        event_name(event),
        info.class,
        info.exe,
        r.left,
        r.top,
        r.width(),
        r.height(),
        a.left,
        a.top,
        a.width(),
        a.height(),
    ));
}

fn event_name(event: u32) -> &'static str {
    match event {
        EVENT_OBJECT_CREATE => "CREATE",
        EVENT_OBJECT_SHOW => "SHOW",
        EVENT_OBJECT_HIDE => "HIDE",
        EVENT_OBJECT_DESTROY => "DESTROY",
        EVENT_OBJECT_LOCATIONCHANGE => "LOCATIONCHANGE",
        _ => "?",
    }
}

fn docked_to_corner(r: Rect, area: Rect) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= KAKAO_DOCK_TOLERANCE;
    (near(r.left, area.left) || near(r.right, area.right))
        && (near(r.top, area.top) || near(r.bottom, area.bottom))
}

/// Target for the popup at its current size; the size changes during Kakao's animation.
fn popup_target(rect: Rect, area: Rect, anchor: Anchor, offset: Point) -> Point {
    place(area, rect.size(), anchor, offset)
}

fn shadow_target(popup: Point) -> Point {
    Point {
        x: popup.x + KAKAO_SHADOW_OFFSET.0,
        y: popup.y + KAKAO_SHADOW_OFFSET.1,
    }
}

/// A Kakao window we move. pid/tid are stored from identification; the caller passes the
/// expected class to `still_ours`. A mismatch guards against a recycled handle and stops
/// tracking instead of moving someone else's window.
struct Tracked {
    /// "popup" or "shadow", for diagnostics.
    name: &'static str,
    id: WindowId,
    pid: u32,
    tid: u32,
    moves: u32,
    pending: Option<Pending>,
}

/// Our last (asynchronous) move, not yet seen to land.
struct Pending {
    at: Point,
    /// The rect we read when we sent it.
    from: Rect,
    /// `next_move` calls since then that still showed `from`. Every `reconcile` calls it
    /// for the popup and again for the shadow, so popup and shadow events both count.
    waited: u32,
}

impl Tracked {
    fn new(id: WindowId, info: &WindowInfo) -> Self {
        let name = if info.class == KAKAO_SHADOW_CLASS {
            "shadow"
        } else {
            "popup"
        };
        Self {
            name,
            id,
            pid: info.pid,
            tid: info.tid,
            moves: 0,
            pending: None,
        }
    }

    /// False once the window is gone or its handle belongs to another window. The same
    /// pid as at identification stands for the same exe, so no process is opened here.
    fn still_ours(&self, class: &str) -> bool {
        process_and_thread(self.id) == Some((self.pid, self.tid))
            && class_name(self.id).as_deref() == Some(class)
    }

    /// Where to move the window now, if anywhere. SWP_ASYNCWINDOWPOS means the rect we
    /// read right after a move is still the old one, so a move is not resent while the
    /// window still shows exactly the rect it was sent from (up to
    /// `KAKAO_PENDING_PATIENCE` events). Any other rect means Kakao moved it since:
    /// resend. Events are handled late and we read the current rect, so a landing can be
    /// missed; this does not rely on seeing it. `KAKAO_MAX_MOVES` caps the total.
    fn next_move(&mut self, now: Rect, at: Point) -> Option<Point> {
        if (now.left, now.top) == (at.x, at.y) {
            self.pending = None;
            return None;
        }
        if let Some(p) = self.pending.as_mut()
            && p.at == at
            && p.from == now
            && p.waited < KAKAO_PENDING_PATIENCE
        {
            p.waited += 1;
            return None;
        }
        if self.moves >= KAKAO_MAX_MOVES {
            return None;
        }
        self.moves += 1;
        self.pending = Some(Pending {
            at,
            from: now,
            waited: 0,
        });
        Some(at)
    }

    fn steer(&mut self, now: Rect, at: Point) {
        let Some(at) = self.next_move(now, at) else {
            return;
        };
        let ok = move_window(self.id, at);
        // Read the error before writing anything: output would overwrite it.
        let error = (!ok).then(io::Error::last_os_error);
        diag(format_args!(
            "move {} from=({},{} {}x{}) to=({},{}) count={}",
            self.name,
            now.left,
            now.top,
            now.width(),
            now.height(),
            at.x,
            at.y,
            self.moves,
        ));
        if let Some(e) = error {
            diag(format_args!("move_window failed ({}): {e}", self.name));
            self.pending = None;
        }
        // `moves` passes through the cap only once, so this is printed once per window.
        if self.moves == KAKAO_MAX_MOVES {
            diag(format_args!(
                "move cap {KAKAO_MAX_MOVES} reached ({}): no more moves",
                self.name
            ));
        }
    }
}

struct Popup {
    window: Tracked,
    /// Dropped (unhooked) with the popup.
    _hooks: [Hook; 3],
}

struct State {
    anchor: Anchor,
    offset: Point,
    popup: Option<Popup>,
    /// Only ever set while `popup` is, and cleared with it.
    shadow: Option<Tracked>,
}

impl State {
    fn is_popup(&self, window: WindowId) -> bool {
        self.popup.as_ref().is_some_and(|p| p.window.id == window)
    }

    fn is_shadow(&self, window: WindowId) -> bool {
        self.shadow.as_ref().is_some_and(|s| s.id == window)
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Runs until the process is killed (Ctrl+C); the OS removes the hooks.
pub fn run_kakao_popup_probe(anchor: Anchor, offset: Point) -> io::Result<()> {
    // SAFETY: no preconditions; must run before any window is created.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    diag(format_args!(
        "start anchor={anchor:?} offset=({},{})",
        offset.x, offset.y
    ));
    STATE.set(Some(State {
        anchor,
        offset,
        popup: None,
        shadow: None,
    }));
    // Whether Kakao's popup reports CREATE or SHOW first is unverified: hook both.
    let hooks = [EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW]
        .map(|event| Hook::new(event, event, 0, 0, Some(on_win_event)));
    if hooks.iter().any(Option::is_none) {
        return Err(io::Error::other("SetWinEventHook failed"));
    }
    diag(format_args!(
        "hooks installed, waiting for KakaoTalk popups"
    ));
    let mut msg = MSG::default();
    // Blocks until a message or event arrives: no timer, no polling.
    // SAFETY: `msg` is a valid out pointer.
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        // SAFETY: `msg` was just filled by GetMessageW.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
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
    STATE.with(|cell| {
        // A re-entrant event is dropped rather than panicking.
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = guard.as_mut() else {
            return;
        };
        match event {
            EVENT_OBJECT_CREATE | EVENT_OBJECT_SHOW => on_shown(state, event, window),
            EVENT_OBJECT_LOCATIONCHANGE => {
                if state.is_popup(window) || state.is_shadow(window) {
                    reconcile(state);
                } else if state.shadow.is_none()
                    && class_name(window).as_deref() == Some(KAKAO_SHADOW_CLASS)
                {
                    // The shadow's SHOW may have come before the popup's.
                    adopt_shadow(state, event, window);
                }
            }
            // A hidden popup is let go. SHOW re-identifies it only if Kakao shows it again at the
            // work area corner (a popup we moved elsewhere is not recognised until it resets).
            // Dropping the hooks here unhooks the one that is calling us: allowed on the
            // owning thread, but not yet confirmed on a real desktop.
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if state.is_popup(window) => {
                diag(format_args!("untrack popup: {}", event_name(event)));
                state.popup = None;
                state.shadow = None;
            }
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if state.is_shadow(window) => {
                diag(format_args!("untrack shadow: {}", event_name(event)));
                state.shadow = None;
            }
            _ => {}
        }
    });
}

fn on_shown(state: &mut State, event: u32, window: WindowId) {
    // Every window on the desktop comes through here: reject on the class name before
    // query_window opens the owning process.
    let Some(class) = class_name(window) else {
        return;
    };
    if class == KAKAO_SHADOW_CLASS {
        adopt_shadow(state, event, window);
        return;
    }
    if class != KAKAO_POPUP_CLASS {
        return;
    }
    let Some(info) = query_window(window) else {
        diag(format_args!(
            "{} class={class}: query_window failed",
            event_name(event)
        ));
        return;
    };
    // Other programs may use the same class: say nothing about them.
    if !info.exe.eq_ignore_ascii_case(KAKAO_EXE) {
        return;
    }
    let (style, exstyle) = window_styles(window);
    let seen = |verdict: fmt::Arguments| diag_seen(event, &info, style, exstyle, verdict);
    // CREATE then SHOW for the same popup: keep its hooks and move count.
    if state.is_popup(window) {
        seen(format_args!("already tracked"));
        reconcile(state);
        return;
    }
    let failures = popup_failures(&info, style, exstyle);
    if !failures.is_empty() {
        seen(format_args!("rejected popup, failed: {failures:?}"));
        return;
    }
    let Some(hooks) = popup_hooks(info.pid, info.tid) else {
        seen(format_args!("rejected popup: its hooks were not installed"));
        return;
    };
    seen(format_args!("adopted popup"));
    if state.popup.is_some() {
        diag(format_args!("untrack popup: replaced by a new one"));
    }
    state.popup = Some(Popup {
        window: Tracked::new(window, &info),
        _hooks: hooks,
    });
    state.shadow = None;
    reconcile(state);
}

fn adopt_shadow(state: &mut State, event: u32, window: WindowId) {
    if state.is_shadow(window) {
        reconcile(state);
        return;
    }
    let Some(info) = query_window(window) else {
        diag(format_args!(
            "{} class={KAKAO_SHADOW_CLASS}: query_window failed",
            event_name(event)
        ));
        return;
    };
    if !info.exe.eq_ignore_ascii_case(KAKAO_EXE) {
        return;
    }
    let (style, exstyle) = window_styles(window);
    let seen = |verdict: fmt::Arguments| diag_seen(event, &info, style, exstyle, verdict);
    let Some(popup) = &state.popup else {
        seen(format_args!("rejected shadow: no popup tracked"));
        return;
    };
    let Some(popup_info) = query_window(popup.window.id) else {
        seen(format_args!("rejected shadow: popup query failed"));
        return;
    };
    let failures = shadow_failures(&info, &popup_info);
    if !failures.is_empty() {
        seen(format_args!("rejected shadow, failed: {failures:?}"));
        return;
    }
    seen(format_args!("adopted shadow"));
    state.shadow = Some(Tracked::new(window, &info));
    reconcile(state);
}

/// Events only from the thread that owns the popup. The shadow is assumed to be on the
/// same thread (unverified); if it is not, it is never adopted and just stays behind.
fn popup_hooks(pid: u32, tid: u32) -> Option<[Hook; 3]> {
    // 0 would turn this into a global hook.
    if pid == 0 || tid == 0 {
        return None;
    }
    let hook = |event| Hook::new(event, event, pid, tid, Some(on_win_event));
    Some([
        hook(EVENT_OBJECT_LOCATIONCHANGE)?,
        hook(EVENT_OBJECT_DESTROY)?,
        hook(EVENT_OBJECT_HIDE)?,
    ])
}

/// Moves the popup and its shadow to where the settings want them. Re-applied on every
/// location change, so Kakao's own animation steps are corrected. Moving to the place
/// it already is does nothing, which ends the feedback from our own moves.
fn reconcile(state: &mut State) {
    let Some(popup) = state.popup.as_mut() else {
        return;
    };
    if !popup.window.still_ours(KAKAO_POPUP_CLASS) {
        // Gone, or the handle now belongs to another window: stop, never move it.
        diag(format_args!("untrack popup: handle gone or reused"));
        state.popup = None;
        state.shadow = None;
        return;
    }
    // A failed read is skipped; the next location event tries again.
    let (Some(rect), Some(area)) = (window_rect(popup.window.id), work_area(popup.window.id))
    else {
        diag(format_args!("popup rect or work area read failed"));
        return;
    };
    let target = popup_target(rect, area, state.anchor, state.offset);
    popup.window.steer(rect, target);
    if let Some(shadow) = state.shadow.as_mut() {
        if !shadow.still_ours(KAKAO_SHADOW_CLASS) {
            diag(format_args!("untrack shadow: handle gone or reused"));
            state.shadow = None;
        } else if let Some(rect) = window_rect(shadow.id) {
            shadow.steer(rect, shadow_target(target));
        }
    }
}

fn window_styles(window: WindowId) -> (u32, u32) {
    // SAFETY: plain queries; a stale hwnd returns 0.
    unsafe {
        (
            GetWindowLongW(window.hwnd(), GWL_STYLE) as u32,
            GetWindowLongW(window.hwnd(), GWL_EXSTYLE) as u32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1392,
    };

    fn info(class: &str, exe: &str, x: i32, y: i32, w: i32, h: i32) -> WindowInfo {
        WindowInfo {
            class: class.into(),
            exe: exe.into(),
            rect: Rect {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            work_area: AREA,
            cloaked: false,
            pid: 1,
            tid: 1,
        }
    }

    #[test]
    fn matches_only_the_docked_layered_popup() {
        let (style, ex) = (0x8400_0000, 0x0008_0088);
        let popup = |h, x, y| info("EVA_Window_Dblclk", "KakaoTalk.exe", x, y, 310, h);
        // Captured final state, and the first animation frame (height 0, bottom fixed):
        // docs/poc/phase2-kakao-popup-capture.md.
        assert!(is_kakao_popup(&popup(130, 2248, 1257), style, ex));
        assert!(is_kakao_popup(&popup(0, 2248, 1387), style, ex));
        // Not docked to a corner (e.g. a normal Kakao window), wrong exstyle, wrong exe.
        assert!(!is_kakao_popup(&popup(130, 1000, 600), style, ex));
        assert!(!is_kakao_popup(&popup(130, 2248, 1257), style, 0x0000_0080));
        let other = info("EVA_Window_Dblclk", "Other.exe", 2248, 1257, 310, 130);
        assert!(!is_kakao_popup(&other, style, ex));
        // Too wide, or a full-height window.
        let wide = info("EVA_Window_Dblclk", "KakaoTalk.exe", 2248, 1257, 600, 130);
        assert!(!is_kakao_popup(&wide, style, ex));
        let tall = info("EVA_Window_Dblclk", "kakaotalk.EXE", 2248, 0, 310, 1392);
        assert!(!is_kakao_popup(&tall, style, ex));
    }

    #[test]
    fn shadow_must_belong_to_the_popup() {
        let shadow = |x, y, w, h| info("KakaoTalkShadowWndClass", "KakaoTalk.exe", x, y, w, h);
        let popup = info("EVA_Window_Dblclk", "KakaoTalk.exe", 2248, 1257, 310, 130);
        // Captured: popup + 8 each way at (-4,-3), still at Kakao's corner.
        assert!(is_popup_shadow(&shadow(2244, 1254, 318, 138), &popup));
        // Trailing one animation step.
        assert!(is_popup_shadow(&shadow(2244, 1262, 318, 130), &popup));
        // Already beside a popup we moved away from the corner.
        let moved = info("EVA_Window_Dblclk", "KakaoTalk.exe", 1000, 600, 310, 130);
        assert!(is_popup_shadow(&shadow(996, 597, 318, 138), &moved));
        // A chat window's shadow: wrong size, or right size but elsewhere.
        assert!(!is_popup_shadow(&shadow(496, 297, 408, 708), &popup));
        assert!(!is_popup_shadow(&shadow(500, 500, 318, 138), &popup));
        // Another thread or process.
        let mut foreign = shadow(2244, 1254, 318, 138);
        foreign.tid = 2;
        assert!(!is_popup_shadow(&foreign, &popup));
    }

    #[test]
    fn async_move_is_sent_once_and_resent_after_kakao_moves_it_back() {
        let id = WindowId::from_hwnd(null_mut());
        let mut t = Tracked::new(id, &info("c", "e", 0, 0, 310, 130));
        let kakao = Rect {
            left: 2248,
            top: 1257,
            right: 2558,
            bottom: 1387,
        };
        let at = Point { x: 0, y: 0 };
        let there = Rect {
            left: 0,
            top: 0,
            right: 310,
            bottom: 130,
        };
        assert_eq!(t.next_move(kakao, at), Some(at));
        // Our async move has not landed yet: do not send it again.
        assert_eq!(t.next_move(kakao, at), None);
        // Landed, then Kakao put it back: move again.
        assert_eq!(t.next_move(there, at), None);
        assert_eq!(t.next_move(kakao, at), Some(at));
        // Kakao's next animation step lands after ours and we never see ours: the
        // corner rect differs from the one we sent from, so resend.
        let next_step = Rect { top: 1249, ..kakao };
        assert_eq!(t.next_move(next_step, at), Some(at));
        // The same rect for longer than the patience: give up waiting and resend.
        for _ in 0..KAKAO_PENDING_PATIENCE {
            assert_eq!(t.next_move(next_step, at), None);
        }
        assert_eq!(t.next_move(next_step, at), Some(at));
        // Cap.
        t.moves = KAKAO_MAX_MOVES;
        t.pending = None;
        assert_eq!(t.next_move(kakao, at), None);
    }

    #[test]
    fn target_follows_current_height_and_shadow_offset() {
        let offset = Point { x: -10, y: -10 };
        // Bottom-right with a growing window: left stays, top follows the height.
        let size = |h| info("c", "e", 0, 0, 310, h).rect;
        let at = |h| popup_target(size(h), AREA, Anchor::BottomRight, offset);
        assert_eq!(at(130), Point { x: 2240, y: 1252 });
        assert_eq!(at(65), Point { x: 2240, y: 1317 });
        let top = popup_target(size(130), AREA, Anchor::TopLeft, offset);
        assert_eq!(top, Point { x: 0, y: 0 });
        assert_eq!(shadow_target(top), Point { x: -4, y: -3 });
    }

    const STYLE: u32 = 0x8400_0000;
    const EX: u32 = 0x0008_0088;

    fn popup_at(x: i32, y: i32, w: i32, h: i32) -> WindowInfo {
        info("EVA_Window_Dblclk", "KakaoTalk.exe", x, y, w, h)
    }

    #[test]
    fn popup_width_bounds_are_inclusive() {
        // Anchor the right edge at 2558 so every width stays docked.
        let at = |w| popup_at(2558 - w, 1257, w, 130);
        assert!(!is_kakao_popup(&at(279), STYLE, EX));
        assert!(is_kakao_popup(&at(280), STYLE, EX));
        assert!(is_kakao_popup(&at(340), STYLE, EX));
        assert!(!is_kakao_popup(&at(341), STYLE, EX));
    }

    #[test]
    fn popup_height_bound_is_inclusive() {
        // Bottom edge fixed at 1387 (docked).
        let at = |h| popup_at(2248, 1387 - h, 310, h);
        assert!(is_kakao_popup(&at(KAKAO_POPUP_MAX_HEIGHT), STYLE, EX));
        assert!(!is_kakao_popup(&at(KAKAO_POPUP_MAX_HEIGHT + 1), STYLE, EX));
    }

    #[test]
    fn corner_tolerance_is_inclusive() {
        let t = KAKAO_DOCK_TOLERANCE;
        // Horizontal: right edge t / t+1 away from the area's right edge; top docked.
        let h = |gap| popup_at(2560 - gap - 310, 1257, 310, 130);
        assert!(is_kakao_popup(&h(t), STYLE, EX));
        assert!(!is_kakao_popup(&h(t + 1), STYLE, EX));
        // Vertical: bottom edge t / t+1 away from the area's bottom edge.
        let v = |gap| popup_at(2248, 1392 - gap - 130, 310, 130);
        assert!(is_kakao_popup(&v(t), STYLE, EX));
        assert!(!is_kakao_popup(&v(t + 1), STYLE, EX));
        // Left/top edges count too.
        assert!(is_kakao_popup(&popup_at(t, t, 310, 130), STYLE, EX));
        assert!(!is_kakao_popup(
            &popup_at(t + 1, t + 1, 310, 130),
            STYLE,
            EX
        ));
    }

    #[test]
    fn every_required_style_bit_is_needed() {
        let p = popup_at(2248, 1257, 310, 130);
        assert!(!is_kakao_popup(&p, STYLE & !WS_POPUP, EX));
        for bit in [0x0008_0000, 0x0000_0080, 0x0000_0008] {
            assert!(!is_kakao_popup(&p, STYLE, EX & !bit), "bit {bit:#x}");
        }
        // Extra bits are fine.
        assert!(is_kakao_popup(&p, STYLE, EX | 0x0000_0100));
    }

    #[test]
    fn wrong_class_or_exe_is_not_the_popup() {
        let ok = popup_at(2248, 1257, 310, 130);
        let mut c = ok.clone();
        c.class = "EVA_Window".into();
        assert!(!is_kakao_popup(&c, STYLE, EX));
        c.class = "eva_window_dblclk".into(); // class match is exact
        assert!(!is_kakao_popup(&c, STYLE, EX));
        let mut e = ok;
        e.exe = "KakaoTalk.exe.bak".into();
        assert!(!is_kakao_popup(&e, STYLE, EX));
    }

    #[test]
    fn shadow_size_must_match_exactly_in_width_and_within_slack_in_height() {
        let popup = popup_at(2248, 1257, 310, 130);
        let s = |w, h| info("KakaoTalkShadowWndClass", "KakaoTalk.exe", 2244, 1254, w, h);
        let w = 310 + KAKAO_SHADOW_GROW;
        for bad in [w - 1, w + 1] {
            assert!(!is_popup_shadow(&s(bad, 138), &popup), "width {bad}");
        }
        assert!(is_popup_shadow(&s(w, 138), &popup));
        let base = 130 + KAKAO_SHADOW_GROW;
        let k = KAKAO_SHADOW_HEIGHT_SLACK;
        assert!(is_popup_shadow(&s(w, base + k), &popup));
        assert!(is_popup_shadow(&s(w, base - k), &popup));
        assert!(!is_popup_shadow(&s(w, base + k + 1), &popup));
        assert!(!is_popup_shadow(&s(w, base - k - 1), &popup));
    }

    #[test]
    fn shadow_wrong_class_or_exe_is_rejected() {
        let popup = popup_at(2248, 1257, 310, 130);
        let ok = info(
            "KakaoTalkShadowWndClass",
            "KakaoTalk.exe",
            2244,
            1254,
            318,
            138,
        );
        assert!(is_popup_shadow(&ok, &popup));
        let mut c = ok.clone();
        c.class = "Other".into();
        assert!(!is_popup_shadow(&c, &popup));
        let mut e = ok.clone();
        e.exe = "Other.exe".into();
        assert!(!is_popup_shadow(&e, &popup));
        let mut p = ok;
        p.pid = 2;
        assert!(!is_popup_shadow(&p, &popup));
    }

    #[test]
    fn rejection_names_exactly_the_failed_conditions() {
        let popup = popup_at(2248, 1257, 310, 130);
        assert!(popup_failures(&popup, STYLE, EX).is_empty());
        assert_eq!(
            popup_failures(&popup_at(1000, 600, 600, 130), 0, 0),
            ["WS_POPUP", "exstyle", "width", "corner"]
        );
        let mut s = info("Other", "Other.exe", 500, 500, 100, 300);
        s.tid = 2;
        assert_eq!(
            shadow_failures(&s, &popup),
            ["exe", "class", "pid/tid", "width", "height", "position"]
        );
    }

    fn tracked() -> Tracked {
        Tracked::new(WindowId::from_hwnd(null_mut()), &info("c", "e", 0, 0, 1, 1))
    }

    const FROM: Rect = Rect {
        left: 2248,
        top: 1257,
        right: 2558,
        bottom: 1387,
    };
    const AT: Point = Point { x: 0, y: 0 };

    #[test]
    fn resend_happens_on_the_event_after_patience_is_used_up() {
        let mut t = tracked();
        assert_eq!(t.next_move(FROM, AT), Some(AT));
        // PATIENCE events are swallowed, the next same-rect event resends.
        for _ in 0..KAKAO_PENDING_PATIENCE {
            assert_eq!(t.next_move(FROM, AT), None);
        }
        assert_eq!(t.next_move(FROM, AT), Some(AT));
        // The new send starts a fresh wait.
        assert_eq!(t.next_move(FROM, AT), None);
    }

    #[test]
    fn a_different_target_is_sent_even_while_pending() {
        let mut t = tracked();
        assert_eq!(t.next_move(FROM, AT), Some(AT));
        let other = Point { x: 5, y: 5 };
        assert_eq!(t.next_move(FROM, other), Some(other));
    }

    #[test]
    fn move_cap_applies_to_popup_and_shadow_independently() {
        let (mut popup, mut shadow) = (tracked(), tracked());
        let mut sent = 0;
        // A different rect every time defeats the pending check, so only the cap stops it.
        for i in 0..KAKAO_MAX_MOVES + 5 {
            let now = Rect {
                top: i as i32,
                ..FROM
            };
            if popup.next_move(now, AT).is_some() {
                sent += 1;
            }
        }
        assert_eq!(sent, KAKAO_MAX_MOVES);
        assert_eq!(popup.moves, KAKAO_MAX_MOVES);
        // The shadow still has its whole budget.
        assert_eq!(shadow.next_move(FROM, AT), Some(AT));
        assert_eq!(shadow.moves, 1);
        // And the popup stays capped.
        let again = Rect { top: -1, ..FROM };
        assert_eq!(popup.next_move(again, AT), None);
    }

    #[test]
    fn failed_move_clears_pending() {
        // A null hwnd makes SetWindowPos fail without touching any real window.
        let mut t = tracked();
        t.steer(FROM, AT);
        assert!(t.pending.is_none());
        assert_eq!(t.moves, 1);
    }

    #[test]
    fn arriving_clears_pending_so_a_later_identical_move_is_sent() {
        let mut t = tracked();
        assert_eq!(t.next_move(FROM, AT), Some(AT));
        let there = Rect {
            left: 0,
            top: 0,
            right: 310,
            bottom: 130,
        };
        assert_eq!(t.next_move(there, AT), None);
        assert!(t.pending.is_none());
        // Kakao puts it back to the very same rect: not mistaken for the old pending.
        assert_eq!(t.next_move(FROM, AT), Some(AT));
    }
}
