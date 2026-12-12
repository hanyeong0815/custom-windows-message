//! FR-12 PoC: moves KakaoTalk's own popup. See docs/design/popup-fr12.md.
//!
//! Event based only: a global SHOW/CREATE hook spots the popup, then LOCATIONCHANGE,
//! DESTROY and HIDE hooks limited to the popup's thread keep it in place until it is
//! hidden or destroyed. Window titles and contents are never read.

use std::cell::RefCell;
use std::io;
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
use crate::window::{WindowId, class_name};
use crate::{Point, Rect, WindowInfo, move_window, query_window};

/// True for the Kakao popup at the moment it is first shown (docked to a work area
/// corner). After we move it, this no longer holds: track it by handle instead.
fn is_kakao_popup(w: &WindowInfo, style: u32, exstyle: u32) -> bool {
    w.exe.eq_ignore_ascii_case(KAKAO_EXE)
        && w.class == KAKAO_POPUP_CLASS
        && style & WS_POPUP != 0
        && exstyle & KAKAO_POPUP_EXSTYLE == KAKAO_POPUP_EXSTYLE
        && KAKAO_POPUP_WIDTH.contains(&w.rect.width())
        && w.rect.height() <= KAKAO_POPUP_MAX_HEIGHT
        && docked_to_corner(w.rect, w.work_area)
}

/// True only for the shadow of this popup, not of a Kakao chat or main window: same
/// thread, popup size + 8, and either still at Kakao's corner or already beside the popup.
fn is_popup_shadow(s: &WindowInfo, popup: &WindowInfo) -> bool {
    let beside_popup = (s.rect.left, s.rect.top)
        == (
            popup.rect.left + KAKAO_SHADOW_OFFSET.0,
            popup.rect.top + KAKAO_SHADOW_OFFSET.1,
        );
    s.exe.eq_ignore_ascii_case(KAKAO_EXE)
        && s.class == KAKAO_SHADOW_CLASS
        && (s.pid, s.tid) == (popup.pid, popup.tid)
        && s.rect.width() == popup.rect.width() + KAKAO_SHADOW_GROW
        && (s.rect.height() - popup.rect.height() - KAKAO_SHADOW_GROW).abs()
            <= KAKAO_SHADOW_HEIGHT_SLACK
        && (beside_popup || docked_to_corner(s.rect, s.work_area))
}

fn docked_to_corner(r: Rect, area: Rect) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= KAKAO_DOCK_TOLERANCE;
    (near(r.left, area.left) || near(r.right, area.right))
        && (near(r.top, area.top) || near(r.bottom, area.bottom))
}

/// Target for the popup at its current size; the size changes during Kakao's animation.
fn popup_target(info: &WindowInfo, anchor: Anchor, offset: Point) -> Point {
    place(info.work_area, info.rect.size(), anchor, offset)
}

fn shadow_target(popup: Point) -> Point {
    Point {
        x: popup.x + KAKAO_SHADOW_OFFSET.0,
        y: popup.y + KAKAO_SHADOW_OFFSET.1,
    }
}

/// A Kakao window we move. pid/tid/class from identification guard against a
/// recycled handle: a mismatch stops tracking instead of moving someone else's window.
struct Tracked {
    id: WindowId,
    pid: u32,
    tid: u32,
    moves: u32,
    /// Target of our last (asynchronous) move that no location event has shown yet.
    pending: Option<Point>,
}

impl Tracked {
    fn new(id: WindowId, info: &WindowInfo) -> Self {
        Self {
            id,
            pid: info.pid,
            tid: info.tid,
            moves: 0,
            pending: None,
        }
    }

    fn is(&self, info: &WindowInfo, class: &str) -> bool {
        (info.pid, info.tid) == (self.pid, self.tid)
            && info.class == class
            && info.exe.eq_ignore_ascii_case(KAKAO_EXE)
    }

    /// Where to move the window now, if anywhere. Being at `at` clears `pending`;
    /// otherwise a move already on its way there (SWP_ASYNCWINDOWPOS: the rect we read
    /// is still the old one) is not sent again, and `KAKAO_MAX_MOVES` caps the total.
    fn next_move(&mut self, now: Rect, at: Point) -> Option<Point> {
        if (now.left, now.top) == (at.x, at.y) {
            self.pending = None;
            return None;
        }
        if self.pending == Some(at) || self.moves >= KAKAO_MAX_MOVES {
            return None;
        }
        self.moves += 1;
        self.pending = Some(at);
        Some(at)
    }

    fn steer(&mut self, now: Rect, at: Point) {
        if let Some(at) = self.next_move(now, at)
            && !move_window(self.id, at)
        {
            self.pending = None;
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
            EVENT_OBJECT_CREATE | EVENT_OBJECT_SHOW => on_shown(state, window),
            EVENT_OBJECT_LOCATIONCHANGE => {
                if state.is_popup(window) || state.is_shadow(window) {
                    reconcile(state);
                } else if state.shadow.is_none()
                    && class_name(window).as_deref() == Some(KAKAO_SHADOW_CLASS)
                {
                    // The shadow's SHOW may have come before the popup's.
                    adopt_shadow(state, window);
                }
            }
            // A hidden popup is let go; if Kakao shows it again, SHOW re-identifies it.
            // Dropping the hooks here unhooks the one that is calling us: allowed on the
            // owning thread, but not yet confirmed on a real desktop.
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if state.is_popup(window) => {
                state.popup = None;
                state.shadow = None;
            }
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if state.is_shadow(window) => {
                state.shadow = None;
            }
            _ => {}
        }
    });
}

fn on_shown(state: &mut State, window: WindowId) {
    // Every window on the desktop comes through here: reject on the class name before
    // query_window opens the owning process.
    let Some(class) = class_name(window) else {
        return;
    };
    if class == KAKAO_SHADOW_CLASS {
        adopt_shadow(state, window);
        return;
    }
    if class != KAKAO_POPUP_CLASS {
        return;
    }
    // CREATE then SHOW for the same popup: keep its hooks and move count.
    if state.is_popup(window) {
        reconcile(state);
        return;
    }
    let Some(info) = query_window(window) else {
        return;
    };
    let (style, exstyle) = window_styles(window);
    if !is_kakao_popup(&info, style, exstyle) {
        return;
    }
    let Some(hooks) = popup_hooks(info.pid, info.tid) else {
        return;
    };
    state.popup = Some(Popup {
        window: Tracked::new(window, &info),
        _hooks: hooks,
    });
    state.shadow = None;
    reconcile(state);
}

fn adopt_shadow(state: &mut State, window: WindowId) {
    if state.is_shadow(window) {
        reconcile(state);
        return;
    }
    let Some(popup) = &state.popup else {
        return;
    };
    let (Some(popup_info), Some(info)) = (query_window(popup.window.id), query_window(window))
    else {
        return;
    };
    if is_popup_shadow(&info, &popup_info) {
        state.shadow = Some(Tracked::new(window, &info));
        reconcile(state);
    }
}

/// Events only from the thread that owns the popup (its shadow is on the same thread).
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
    let Some(info) =
        query_window(popup.window.id).filter(|i| popup.window.is(i, KAKAO_POPUP_CLASS))
    else {
        // Gone, or the handle now belongs to another window: stop, never move it.
        state.popup = None;
        state.shadow = None;
        return;
    };
    let target = popup_target(&info, state.anchor, state.offset);
    popup.window.steer(info.rect, target);
    if let Some(shadow) = state.shadow.as_mut() {
        match query_window(shadow.id).filter(|i| shadow.is(i, KAKAO_SHADOW_CLASS)) {
            Some(s) => shadow.steer(s.rect, shadow_target(target)),
            None => state.shadow = None,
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
        // Cap.
        t.moves = KAKAO_MAX_MOVES;
        t.pending = None;
        assert_eq!(t.next_move(kakao, at), None);
    }

    #[test]
    fn target_follows_current_height_and_shadow_offset() {
        let offset = Point { x: -10, y: -10 };
        // Bottom-right with a growing window: left stays, top follows the height.
        let at = |h| popup_target(&info("c", "e", 0, 0, 310, h), Anchor::BottomRight, offset);
        assert_eq!(at(130), Point { x: 2240, y: 1252 });
        assert_eq!(at(65), Point { x: 2240, y: 1317 });
        let top = popup_target(&info("c", "e", 0, 0, 310, 130), Anchor::TopLeft, offset);
        assert_eq!(top, Point { x: 0, y: 0 });
        assert_eq!(shadow_target(top), Point { x: -4, y: -3 });
    }
}
