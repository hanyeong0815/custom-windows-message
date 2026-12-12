use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Windows build number. Unlike `GetVersionEx`, `RtlGetVersion` is not affected by the
/// manifest or compatibility mode.
pub fn os_build() -> Option<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid out pointer and its size field is set.
    let status = unsafe { RtlGetVersion(&mut info) };
    (status >= 0).then_some(info.dwBuildNumber)
}

/// LANGID of the language Windows shows its UI in for the current user.
pub fn ui_language() -> u16 {
    // SAFETY: no preconditions.
    unsafe { GetUserDefaultUILanguage() }
}
