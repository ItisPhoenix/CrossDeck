use std::sync::Arc;

const RESUME_AUTOMATIC: u32 = 18;
const RESUME_USER: u32 = 7;
const RESUME_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(1);

fn should_notify_resume(
    event: u32,
    last_resume: &mut Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    if !matches!(event, RESUME_AUTOMATIC | RESUME_USER) {
        return false;
    }
    if last_resume.is_some_and(|last| now.duration_since(last) < RESUME_DEBOUNCE) {
        return false;
    }
    *last_resume = Some(now);
    true
}

#[cfg(windows)]
struct CallbackContext {
    callback: Arc<dyn Fn() + Send + Sync>,
    last_resume: std::sync::Mutex<Option<std::time::Instant>>,
}

#[cfg(windows)]
pub struct PowerWatcher {
    handle: windows::Win32::System::Power::HPOWERNOTIFY,
    callback: Option<Box<CallbackContext>>,
}

#[cfg(windows)]
unsafe extern "system" fn power_changed(
    context: *const core::ffi::c_void,
    event: u32,
    _setting: *const core::ffi::c_void,
) -> u32 {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    if context.is_null() {
        return ERROR_SUCCESS.0;
    }
    let context = unsafe { &*(context.cast::<CallbackContext>()) };
    let now = std::time::Instant::now();
    let should_notify = {
        let mut last = context
            .last_resume
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        should_notify_resume(event, &mut last, now)
    };
    if should_notify {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (context.callback)()));
    }
    ERROR_SUCCESS.0
}

#[cfg(windows)]
impl PowerWatcher {
    pub fn start(callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        use windows::Win32::{
            Foundation::{ERROR_SUCCESS, HANDLE},
            System::Power::{
                DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY,
                PowerRegisterSuspendResumeNotification,
            },
            UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK,
        };

        let mut callback = Box::new(CallbackContext {
            callback,
            last_resume: std::sync::Mutex::new(None),
        });
        let parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(power_changed),
            Context: (&mut *callback as *mut CallbackContext).cast(),
        };
        let mut handle = core::ptr::null_mut();
        let status = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(
                    (&parameters as *const DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS)
                        .cast_mut()
                        .cast(),
                ),
                &mut handle,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("register power notification failed: {}", status.0));
        }
        Ok(Self {
            handle: HPOWERNOTIFY(handle as isize),
            callback: Some(callback),
        })
    }
}

#[cfg(windows)]
impl Drop for PowerWatcher {
    fn drop(&mut self) {
        use windows::Win32::{
            Foundation::ERROR_SUCCESS, System::Power::PowerUnregisterSuspendResumeNotification,
        };
        let status = unsafe { PowerUnregisterSuspendResumeNotification(self.handle) };
        if status != ERROR_SUCCESS {
            // Preserve callback context if Windows may still invoke it.
            if let Some(callback) = self.callback.take() {
                let _ = Box::leak(callback);
            }
        }
    }
}

#[cfg(not(windows))]
pub struct PowerWatcher;

#[cfg(not(windows))]
impl PowerWatcher {
    pub fn start(_callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        Err("Windows power notifications are unavailable on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn filters_and_debounces_resume_events() {
        let start = Instant::now();
        let mut last = None;
        assert!(!should_notify_resume(4, &mut last, start)); // suspend
        assert!(!should_notify_resume(99, &mut last, start));
        assert!(should_notify_resume(RESUME_AUTOMATIC, &mut last, start));
        assert!(!should_notify_resume(
            RESUME_USER,
            &mut last,
            start + std::time::Duration::from_millis(100)
        ));
        assert!(should_notify_resume(
            RESUME_USER,
            &mut last,
            start + RESUME_DEBOUNCE
        ));
    }
}
