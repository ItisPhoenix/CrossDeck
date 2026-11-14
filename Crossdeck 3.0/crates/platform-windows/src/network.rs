use std::sync::Arc;

#[cfg(windows)]
pub struct NetworkWatcher {
    handle: usize,
    callback: Option<Box<Arc<dyn Fn() + Send + Sync>>>,
}

#[cfg(windows)]
unsafe extern "system" fn interface_changed(
    context: *const core::ffi::c_void,
    _row: *const windows::Win32::NetworkManagement::IpHelper::MIB_IPINTERFACE_ROW,
    _kind: windows::Win32::NetworkManagement::IpHelper::MIB_NOTIFICATION_TYPE,
) {
    if context.is_null() {
        return;
    }
    let callback = unsafe { &*(context as *const Arc<dyn Fn() + Send + Sync>) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback()));
}

#[cfg(windows)]
impl NetworkWatcher {
    pub fn start(callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        use windows::Win32::{
            Foundation::{HANDLE, NO_ERROR},
            NetworkManagement::IpHelper::NotifyIpInterfaceChange,
            Networking::WinSock::AF_UNSPEC,
        };
        let callback = Box::new(callback);
        let context = (&*callback as *const Arc<dyn Fn() + Send + Sync>).cast();
        let mut handle = HANDLE::default();
        let status = unsafe {
            NotifyIpInterfaceChange(
                AF_UNSPEC,
                Some(interface_changed),
                Some(context),
                false,
                &mut handle,
            )
        };
        if status != NO_ERROR {
            return Err(format!(
                "register network change callback failed: {}",
                status.0
            ));
        }
        Ok(Self {
            handle: handle.0 as usize,
            callback: Some(callback),
        })
    }
}

#[cfg(windows)]
impl Drop for NetworkWatcher {
    fn drop(&mut self) {
        use windows::Win32::{
            Foundation::{HANDLE, NO_ERROR},
            NetworkManagement::IpHelper::CancelMibChangeNotify2,
        };
        let status = unsafe { CancelMibChangeNotify2(HANDLE(self.handle as *mut _)) };
        if status != NO_ERROR {
            // Keep the callback alive if deregistration fails because Windows may still call it.
            if let Some(callback) = self.callback.take() {
                let _ = Box::leak(callback);
            }
        }
    }
}

#[cfg(not(windows))]
pub struct NetworkWatcher;

#[cfg(not(windows))]
impl NetworkWatcher {
    pub fn start(_callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        Err("Windows network notifications are unavailable on this platform".into())
    }
}
