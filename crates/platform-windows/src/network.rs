use std::net::SocketAddr;
use std::sync::Arc;

#[cfg(windows)]
enum WorkerEvent {
    InterfaceChanged,
    Resumed,
    Stop,
}

#[cfg(windows)]
struct CallbackState {
    sender: std::sync::mpsc::SyncSender<WorkerEvent>,
}

#[cfg(windows)]
pub struct NetworkWatcher {
    handle: usize,
    sender: std::sync::mpsc::SyncSender<WorkerEvent>,
    worker: Option<std::thread::JoinHandle<()>>,
    callback: Option<Box<CallbackState>>,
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
    let state = unsafe { &*(context as *const CallbackState) };
    let _ = state.sender.try_send(WorkerEvent::InterfaceChanged);
}

#[cfg(windows)]
impl NetworkWatcher {
    pub fn start(
        on_changed: Arc<dyn Fn() + Send + Sync>,
        on_available: Arc<dyn Fn() + Send + Sync>,
        peer_addresses: Arc<dyn Fn() -> Vec<SocketAddr> + Send + Sync>,
    ) -> Result<Self, String> {
        use std::sync::mpsc::sync_channel;
        use std::time::{Duration, Instant};
        use windows::Win32::{
            Foundation::{HANDLE, NO_ERROR},
            NetworkManagement::IpHelper::NotifyIpInterfaceChange,
            Networking::WinSock::AF_UNSPEC,
        };

        let (sender, receiver) = sync_channel::<WorkerEvent>(32);
        let worker_sender = sender.clone();

        let worker = std::thread::Builder::new()
            .name("crossdeck-net-worker".into())
            .spawn(move || {
                let mut was_available = false;

                while let Ok(event) = receiver.recv() {
                    let check_route = true;
                    match event {
                        WorkerEvent::Stop => break,
                        WorkerEvent::Resumed => {
                            was_available = false;
                        }
                        WorkerEvent::InterfaceChanged => {
                            while let Ok(queued) = receiver.try_recv() {
                                if matches!(queued, WorkerEvent::Stop) {
                                    return;
                                }
                                if matches!(queued, WorkerEvent::Resumed) {
                                    was_available = false;
                                }
                            }
                        }
                    }

                    on_changed();

                    if check_route {
                        let deadline = Instant::now() + Duration::from_secs(5);
                        loop {
                            let targets = peer_addresses();
                            if targets.is_empty() {
                                was_available = false;
                                break;
                            }
                            let ready = crate::has_ready_peer_route(&targets);
                            if ready {
                                if !was_available {
                                    was_available = true;
                                    on_available();
                                }
                                break;
                            } else {
                                was_available = false;
                            }

                            if Instant::now() >= deadline {
                                break;
                            }

                            match receiver.recv_timeout(Duration::from_millis(100)) {
                                Ok(WorkerEvent::Stop) => return,
                                Ok(WorkerEvent::Resumed) => {
                                    was_available = false;
                                    on_changed();
                                }
                                Ok(WorkerEvent::InterfaceChanged) => {
                                    while let Ok(queued) = receiver.try_recv() {
                                        if matches!(queued, WorkerEvent::Stop) {
                                            return;
                                        }
                                        if matches!(queued, WorkerEvent::Resumed) {
                                            was_available = false;
                                        }
                                    }
                                    on_changed();
                                }
                                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("spawn network worker thread failed: {e}"))?;

        let callback = Box::new(CallbackState {
            sender: worker_sender,
        });
        let context = (&*callback as *const CallbackState).cast();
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
            let _ = sender.send(WorkerEvent::Stop);
            let _ = worker.join();
            return Err(format!(
                "register network change callback failed: {}",
                status.0
            ));
        }

        Ok(Self {
            handle: handle.0 as usize,
            sender,
            worker: Some(worker),
            callback: Some(callback),
        })
    }

    pub fn notify_resume(&self) {
        let _ = self.sender.try_send(WorkerEvent::Resumed);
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
        let _ = self.sender.send(WorkerEvent::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(not(windows))]
pub struct NetworkWatcher;

#[cfg(not(windows))]
impl NetworkWatcher {
    pub fn start(
        _on_changed: Arc<dyn Fn() + Send + Sync>,
        _on_available: Arc<dyn Fn() + Send + Sync>,
        _peer_addresses: Arc<dyn Fn() -> Vec<SocketAddr> + Send + Sync>,
    ) -> Result<Self, String> {
        Err("Windows network notifications are unavailable on this platform".into())
    }

    pub fn notify_resume(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn network_watcher_starts_and_stops_cleanly() {
        let changed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let changed_clone = changed.clone();
        let watcher = NetworkWatcher::start(
            Arc::new(move || {
                changed_clone.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }),
            Arc::new(|| {}),
            Arc::new(Vec::new),
        );
        assert!(watcher.is_ok());
        let watcher = watcher.unwrap();
        watcher.notify_resume();
        drop(watcher);
    }
}
