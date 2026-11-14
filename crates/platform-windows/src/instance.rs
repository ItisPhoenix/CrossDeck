use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, SetLastError,
        },
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow},
    },
    core::PCWSTR,
};

pub struct SingleInstance {
    handle: windows::Win32::Foundation::HANDLE,
}

impl SingleInstance {
    pub fn acquire(app_id: &str, window_title: &str) -> Result<Option<Self>, String> {
        if app_id.is_empty()
            || !app_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
            || window_title.is_empty()
            || window_title.contains('\0')
        {
            return Err("invalid application id or window title".into());
        }

        let name: Vec<u16> = format!("Local\\{app_id}")
            .encode_utf16()
            .chain([0])
            .collect();
        let handle = unsafe {
            SetLastError(ERROR_SUCCESS);
            let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr()))
                .map_err(|error| format!("create single-instance mutex: {error}"))?;
            let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
            (handle, already_exists)
        };
        let guard = Self { handle: handle.0 };
        if handle.1 {
            drop(guard);
            activate_existing(window_title);
            Ok(None)
        } else {
            Ok(Some(guard))
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

fn activate_existing(window_title: &str) {
    let title: Vec<u16> = window_title.encode_utf16().chain([0]).collect();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(window) = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) } {
            unsafe {
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
            }
            return;
        }
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn second_instance_is_rejected_and_guard_release_allows_restart() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = format!("io.github.crossdeck.test.{}.{}", std::process::id(), suffix);
        let title = format!("CrossDeck test window {suffix}");

        let first = SingleInstance::acquire(&id, &title).unwrap();
        assert!(first.is_some());
        assert!(SingleInstance::acquire(&id, &title).unwrap().is_none());
        drop(first);
        assert!(SingleInstance::acquire(&id, &title).unwrap().is_some());
    }
}
