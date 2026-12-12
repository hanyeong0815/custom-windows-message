//! FR-12 PoC: moves KakaoTalk's own popup. See docs/design/popup-fr12.md.
//!
//! Event based only: a global SHOW/CREATE hook spots the popup, then LOCATIONCHANGE and
//! DESTROY hooks limited to the popup's thread keep it in place until it is destroyed.
//! Window titles and contents are never read.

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
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, GWL_EXSTYLE, GWL_STYLE, GetMessageW,
    GetWindowLongW, MSG, OBJID_WINDOW, TranslateMessage, WS_POPUP,
};

use crate::constants::*;
use crate::win_event::Hook;
use crate::window::{WindowId, process_and_thread};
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

fn is_kakao_shadow(w: &WindowInfo) -> bool {
    w.exe.eq_ignore_ascii_case(KAKAO_EXE) && w.class == KAKAO_SHADOW_CLASS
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

struct State {
    anchor: Anchor,
    offset: Point,
    /// Hooks are dropped (unhooked) with the popup.
    popup: Option<(WindowId, [Hook; 2])>,
    shadow: Option<WindowId>,
    moves: u32,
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
        moves: 0,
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
                let ours = state.popup.as_ref().is_some_and(|p| p.0 == window)
                    || state.shadow == Some(window);
                if ours {
                    reconcile(state);
                }
            }
            EVENT_OBJECT_DESTROY if state.popup.as_ref().is_some_and(|p| p.0 == window) => {
                state.popup = None;
            }
            _ => {}
        }
    });
}

fn on_shown(state: &mut State, window: WindowId) {
    let Some(info) = query_window(window) else {
        return;
    };
    if is_kakao_shadow(&info) {
        state.shadow = Some(window);
        reconcile(state);
        return;
    }
    let (style, exstyle) = window_styles(window);
    if !is_kakao_popup(&info, style, exstyle) {
        return;
    }
    let Some(hooks) = popup_hooks(window) else {
        return;
    };
    state.popup = Some((window, hooks));
    state.moves = 0;
    reconcile(state);
}

/// Location and destroy events only from the thread that owns the popup.
fn popup_hooks(window: WindowId) -> Option<[Hook; 2]> {
    // Both are non-zero; 0 would turn this into a global hook.
    let (pid, tid) = process_and_thread(window)?;
    let hook = |event| Hook::new(event, event, pid, tid, Some(on_win_event));
    Some([
        hook(EVENT_OBJECT_LOCATIONCHANGE)?,
        hook(EVENT_OBJECT_DESTROY)?,
    ])
}

/// Moves the popup and its shadow to where the settings want them. Re-applied on every
/// location change, so Kakao's own animation steps are corrected. Moving to the place
/// it already is does nothing, which ends the feedback from our own moves.
fn reconcile(state: &mut State) {
    let Some((popup, _)) = &state.popup else {
        return;
    };
    let Some(info) = query_window(*popup) else {
        return;
    };
    let target = popup_target(&info, state.anchor, state.offset);
    let mut moves = state.moves;
    let mut apply = |window: WindowId, at: Point, now: Rect| {
        if (now.left, now.top) != (at.x, at.y) && moves < KAKAO_MAX_MOVES_PER_POPUP {
            move_window(window, at);
            moves += 1;
        }
    };
    apply(*popup, target, info.rect);
    if let Some(shadow) = state.shadow
        && let Some(shadow_info) = query_window(shadow)
    {
        apply(shadow, shadow_target(target), shadow_info.rect);
    }
    state.moves = moves;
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
        // Measured final state, and the first animation frame (height 0, bottom fixed).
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
        assert!(is_kakao_shadow(&info(
            "KakaoTalkShadowWndClass",
            "KakaoTalk.exe",
            0,
            0,
            318,
            138
        )));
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
