//! Hard-coded names. Toast values: docs/poc/phase0-results.md.

pub(crate) const TOAST_CLASS: &str = "Windows.UI.Core.CoreWindow";
pub(crate) const TOAST_EXE: &str = "ShellExperienceHost.exe";
/// First Windows 11 build.
pub(crate) const WINDOWS_11_BUILD: u32 = 22000;
/// Opened from the system directory only, never via the search path.
pub(crate) const NOTEPAD_EXE: &str = "notepad.exe";
/// A text toast at 96 DPI (docs/poc/phase0-results.md); used for the preview.
pub const TOAST_SIZE_96DPI: crate::Size = crate::Size {
    width: 396,
    height: 152,
};

// KakaoTalk popup (FR-12): docs/poc/phase2-kakao-popup-capture.md (2560x1440, 100%).
pub(crate) const KAKAO_EXE: &str = "KakaoTalk.exe";
/// Also used by other Kakao windows: never match on the class alone.
pub(crate) const KAKAO_POPUP_CLASS: &str = "EVA_Window_Dblclk";
/// Probably shared by every Kakao window's shadow: see `is_popup_shadow`.
pub(crate) const KAKAO_SHADOW_CLASS: &str = "KakaoTalkShadowWndClass";
/// WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST; every bit must be set.
pub(crate) const KAKAO_POPUP_EXSTYLE: u32 = 0x0008_0088;
/// Final popup size is 310x130 (physical pixels, unverified at other DPI).
pub(crate) const KAKAO_POPUP_WIDTH: std::ops::RangeInclusive<i32> = 280..=340;
/// Measured: height grows 0 -> 130 in 8px steps, then shrinks before DESTROY.
pub(crate) const KAKAO_POPUP_MAX_HEIGHT: i32 = 200;
/// Kakao docks the popup 2px/5px from the work area corner; allow some slack.
pub(crate) const KAKAO_DOCK_TOLERANCE: i32 = 24;
/// Measured: the shadow is the popup moved by this offset and 8px larger each way.
pub(crate) const KAKAO_SHADOW_OFFSET: (i32, i32) = (-4, -3);
pub(crate) const KAKAO_SHADOW_GROW: i32 = 8;
/// The shadow may trail the popup by an animation step or two (8px each).
pub(crate) const KAKAO_SHADOW_HEIGHT_SLACK: i32 = 16;
/// Per window (popup and shadow each): stops a tug-of-war if Kakao keeps
/// re-placing its window against us.
pub(crate) const KAKAO_MAX_MOVES: u32 = 200;
/// Events to wait for an asynchronous move to land while the window still shows the
/// rect it was sent from, before sending it again. Counts reconcile calls, not distinct
/// events: popup and shadow events each advance it (the 3rd same-rect call resends).
pub(crate) const KAKAO_PENDING_PATIENCE: u32 = 2;
