use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::ptr::null;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::CreateMutexW;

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
}
