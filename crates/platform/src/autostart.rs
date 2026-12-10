//! "Start with Windows" through the per-user Run key. No admin rights needed.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};

use crate::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// True only if the value starts this very `exe`: a moved exe counts as disabled.
pub fn is_enabled(value_name: &str, exe: &Path) -> bool {
    let (key, name) = (wide(RUN_KEY), wide(value_name));
    // Exactly as long as the expected command: a longer value fails the call.
    let mut data = vec![0u16; wide(quoted(exe)).len()];
    let mut bytes = size_of_val(data.as_slice()) as u32;
    // SAFETY: both strings are NUL-terminated and `bytes` is the capacity of `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    status == ERROR_SUCCESS && starts(&data, exe)
}

/// Compares a stored, NUL-terminated command with the one `enable` writes.
fn starts(stored: &[u16], exe: &Path) -> bool {
    let end = stored.iter().position(|&c| c == 0).unwrap_or(stored.len());
    let stored = OsString::from_wide(stored.get(..end).unwrap_or_default());
    // ponytail: ASCII-only case folding; the worst case is an unchecked menu item.
    stored.eq_ignore_ascii_case(quoted(exe))
}

pub fn enable(value_name: &str, exe: &Path) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(value_name));
    let command = wide(quoted(exe));
    // SAFETY: the strings are NUL-terminated and the size is the byte length of
    // `command` including its NUL, as REG_SZ requires.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            command.as_ptr().cast(),
            size_of_val(command.as_slice()) as u32,
        )
    };
    check(status)
}

/// Succeeds if the value does not exist.
pub fn disable(value_name: &str) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(value_name));
    // SAFETY: both strings are NUL-terminated.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(status)
}

/// Without quotes a path with spaces could start a different program.
fn quoted(exe: &Path) -> OsString {
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\"");
    command
}

fn check(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Registry writes are not tested here: they would change the user's startup list.
    #[test]
    fn quotes_the_exe_path() {
        let got = quoted(Path::new(r"C:\Program Files\app\app.exe"));
        assert_eq!(got, r#""C:\Program Files\app\app.exe""#);
    }

    #[test]
    fn only_the_same_exe_counts_as_enabled() {
        let exe = Path::new(r"C:\app\app.exe");
        assert!(starts(&wide(r#""c:\APP\app.exe""#), exe));
        assert!(!starts(&wide(r#""C:\old\app.exe""#), exe));
        assert!(!starts(&wide(r"C:\app\app.exe"), exe));
    }
}
