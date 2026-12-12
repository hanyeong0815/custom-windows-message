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

// KakaoTalk popup (FR-12), measured by scripts/capture-popup.ps1 on 2026-12-12.
pub(crate) const KAKAO_EXE: &str = "KakaoTalk.exe";
/// Also used by other Kakao windows: never match on the class alone.
pub(crate) const KAKAO_POPUP_CLASS: &str = "EVA_Window_Dblclk";
pub(crate) const KAKAO_SHADOW_CLASS: &str = "KakaoTalkShadowWndClass";
/// WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST; every bit must be set.
pub(crate) const KAKAO_POPUP_EXSTYLE: u32 = 0x0008_0088;
/// Final popup size is 310x130 (physical pixels, unverified at other DPI).
pub(crate) const KAKAO_POPUP_WIDTH: std::ops::RangeInclusive<i32> = 280..=340;
/// Height grows from 0 during the show animation.
pub(crate) const KAKAO_POPUP_MAX_HEIGHT: i32 = 200;
/// Kakao docks the popup 2px/5px from the work area corner; allow some slack.
pub(crate) const KAKAO_DOCK_TOLERANCE: i32 = 24;
/// The shadow window is the popup moved by this offset (and 8px larger each way).
pub(crate) const KAKAO_SHADOW_OFFSET: (i32, i32) = (-4, -3);
/// Stops a tug-of-war if Kakao keeps re-placing its popup against us.
pub(crate) const KAKAO_MAX_MOVES_PER_POPUP: u32 = 200;
