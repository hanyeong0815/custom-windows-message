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
