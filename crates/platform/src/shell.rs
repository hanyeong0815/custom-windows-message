use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, MAX_PATH};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::CreateMutexW;

use crate::constants::NOTEPAD_EXE;

/// Keeps the named mutex alive; dropping it lets another instance start.
pub struct InstanceGuard {
    _mutex: OwnedHandle,
}

/// `None` if another instance holds `name`, or if the mutex cannot be created.
pub fn single_instance(name: &str) -> Option<InstanceGuard> {
    let name = crate::wide(name);
    // SAFETY: `name` is NUL-terminated; null security attributes are allowed.
    let raw = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    // SAFETY: reads the thread's last error right after the call.
    let error = unsafe { GetLastError() };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is a freshly created handle that nothing else owns.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    (error != ERROR_ALREADY_EXISTS).then(|| InstanceGuard { _mutex: handle })
}

/// Opens `file` in the system Notepad. The full path comes from the OS, not from an
/// environment variable or the search path, so a planted `notepad.exe` is never run.
pub fn open_in_notepad(file: &Path) -> io::Result<()> {
    Command::new(system_dir()?.join(NOTEPAD_EXE))
        .arg(file)
        .spawn()?;
    Ok(())
}

fn system_dir() -> io::Result<PathBuf> {
    let mut buffer = [0u16; MAX_PATH as usize];
    // SAFETY: the buffer is valid for the length passed.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    // 0 is an error; a value >= the buffer length is the size it would need.
    if len == 0 || len >= MAX_PATH {
        return Err(io::Error::other("cannot get the system directory"));
    }
    let dir = buffer.get(..len as usize).unwrap_or_default();
    Ok(PathBuf::from(OsString::from_wide(dir)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_is_refused_until_the_first_is_dropped() {
        let name = format!("platform-test-{}", std::process::id());
        let first = single_instance(&name);
        assert!(first.is_some());
        assert!(single_instance(&name).is_none());
        drop(first);
        assert!(single_instance(&name).is_some());
    }

    #[test]
    fn system_dir_contains_notepad() -> io::Result<()> {
        assert!(system_dir()?.join(NOTEPAD_EXE).is_file());
        Ok(())
    }
}
