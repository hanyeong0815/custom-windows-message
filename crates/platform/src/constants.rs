//! Values that depend on how a Windows build implements toasts.
//! Source: docs/poc/phase0-results.md.

pub(crate) const TOAST_CLASS: &str = "Windows.UI.Core.CoreWindow";
pub(crate) const TOAST_EXE: &str = "ShellExperienceHost.exe";
/// First Windows 11 build.
pub(crate) const WINDOWS_11_BUILD: u32 = 22000;
