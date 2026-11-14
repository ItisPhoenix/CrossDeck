use std::{sync::Arc, time::Duration};

pub const SERVICE_UUID_TEXT: &str = "4a5eac10-6a93-4d4e-aac3-75b4569ab001";
const DEBOUNCE: Duration = Duration::from_secs(5);

#[cfg(windows)]
enum Request {
    IsRunning(std::sync::mpsc::SyncSender<bool>),
    Stop,
}

#[cfg(windows)]
pub struct BleNudge {
    requests: std::sync::mpsc::Sender<Request>,
    worker: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl BleNudge {
    pub fn start(callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        use std::sync::mpsc;
        let (requests, request_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("crossdeck-ble-nudge".into())
            .spawn(move || run_worker(callback, request_rx, ready_tx))
            .map_err(|error| format!("start BLE worker: {error}"))?;
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Self {
                requests,
                worker: Some(worker),
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(error) => {
                let _ = requests.send(Request::Stop);
                let _ = worker.join();
                Err(format!("BLE startup did not complete: {error}"))
            }
        }
    }

    pub fn is_running(&self) -> bool {
        let (reply, response) = std::sync::mpsc::sync_channel(1);
        self.requests.send(Request::IsRunning(reply)).is_ok()
            && response
                .recv_timeout(Duration::from_secs(1))
                .unwrap_or(false)
    }
}

#[cfg(windows)]
impl Drop for BleNudge {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(windows)]
struct Debounced {
    last: std::sync::Mutex<Option<std::time::Instant>>,
    callback: Arc<dyn Fn() + Send + Sync>,
}

#[cfg(windows)]
fn notify_if_due(state: &Debounced) {
    let due = {
        let Ok(mut last) = state.last.lock() else {
            return;
        };
        if last.is_some_and(|at| at.elapsed() < DEBOUNCE) {
            false
        } else {
            *last = Some(std::time::Instant::now());
            true
        }
    };
    if due {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (state.callback)()));
    }
}

#[cfg(windows)]
fn run_worker(
    callback: Arc<dyn Fn() + Send + Sync>,
    requests: std::sync::mpsc::Receiver<Request>,
    ready: std::sync::mpsc::SyncSender<Result<(), String>>,
) {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        let _ = ready.send(Err(format!("initialize BLE WinRT apartment: {error}")));
        return;
    }
    let setup = setup_ble(callback);
    let (watcher, publisher, received_token) = match setup {
        Ok(setup) => setup,
        Err(error) => {
            unsafe { RoUninitialize() };
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        stop_ble(&watcher, &publisher, received_token);
        unsafe { RoUninitialize() };
        return;
    }
    while let Ok(request) = requests.recv() {
        match request {
            Request::Stop => break,
            Request::IsRunning(reply) => {
                let running = watcher
                    .Status()
                    .is_ok_and(|status| status == windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcherStatus::Started)
                    && publisher
                        .Status()
                        .is_ok_and(|status| status == windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementPublisherStatus::Started);
                let _ = reply.send(running);
            }
        }
    }
    stop_ble(&watcher, &publisher, received_token);
    unsafe { RoUninitialize() };
}

#[cfg(windows)]
fn setup_ble(
    callback: Arc<dyn Fn() + Send + Sync>,
) -> Result<
    (
        windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcher,
        windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementPublisher,
        i64,
    ),
    String,
> {
    use windows::{
        Devices::Bluetooth::Advertisement::{
            BluetoothLEAdvertisement, BluetoothLEAdvertisementFilter,
            BluetoothLEAdvertisementPublisher, BluetoothLEAdvertisementPublisherStatus,
            BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementWatcherStatus,
        },
        Foundation::TypedEventHandler,
        core::GUID,
    };

    let service_uuid = GUID::from_u128(0x4a5e_ac10_6a93_4d4e_aac3_75b4_569a_b001);
    let filter_advertisement = BluetoothLEAdvertisement::new().map_err(ble_error)?;
    filter_advertisement
        .ServiceUuids()
        .map_err(ble_error)?
        .Append(service_uuid)
        .map_err(ble_error)?;
    let filter = BluetoothLEAdvertisementFilter::new().map_err(ble_error)?;
    filter
        .SetAdvertisement(&filter_advertisement)
        .map_err(ble_error)?;
    let watcher = BluetoothLEAdvertisementWatcher::new().map_err(ble_error)?;
    watcher.SetAdvertisementFilter(&filter).map_err(ble_error)?;
    watcher
        .SetScanningMode(
            windows::Devices::Bluetooth::Advertisement::BluetoothLEScanningMode::Passive,
        )
        .map_err(ble_error)?;

    let advertisement = BluetoothLEAdvertisement::new().map_err(ble_error)?;
    advertisement
        .ServiceUuids()
        .map_err(ble_error)?
        .Append(service_uuid)
        .map_err(ble_error)?;
    let publisher = BluetoothLEAdvertisementPublisher::Create(&advertisement).map_err(ble_error)?;
    let debounced = Arc::new(Debounced {
        last: std::sync::Mutex::new(None),
        callback,
    });
    let handler = TypedEventHandler::new(move |_, _| {
        notify_if_due(&debounced);
        Ok(())
    });
    let received_token = watcher.Received(&handler).map_err(ble_error)?;
    if let Err(error) = watcher.Start() {
        let _ = watcher.RemoveReceived(received_token);
        return Err(ble_error(error));
    }
    if !watcher
        .Status()
        .is_ok_and(|status| status == BluetoothLEAdvertisementWatcherStatus::Started)
    {
        watcher.Stop().ok();
        let _ = watcher.RemoveReceived(received_token);
        return Err("BLE watcher did not enter Started state".into());
    }
    if let Err(error) = publisher.Start() {
        stop_watcher(&watcher, received_token);
        return Err(ble_error(error));
    }
    if !publisher.Status().is_ok_and(|status| {
        matches!(
            status,
            BluetoothLEAdvertisementPublisherStatus::Started
                | BluetoothLEAdvertisementPublisherStatus::Waiting
        )
    }) {
        publisher.Stop().ok();
        stop_watcher(&watcher, received_token);
        return Err("BLE publisher did not start".into());
    }
    Ok((watcher, publisher, received_token))
}

#[cfg(windows)]
fn stop_watcher(
    watcher: &windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcher,
    token: i64,
) {
    let _ = watcher.Stop();
    let _ = watcher.RemoveReceived(token);
}

#[cfg(windows)]
fn stop_ble(
    watcher: &windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcher,
    publisher: &windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementPublisher,
    token: i64,
) {
    let _ = publisher.Stop();
    stop_watcher(watcher, token);
}

#[cfg(windows)]
fn ble_error(error: windows::core::Error) -> String {
    format!("BLE is unavailable: {error}")
}

#[cfg(not(windows))]
pub struct BleNudge;

#[cfg(not(windows))]
impl BleNudge {
    pub fn start(_callback: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        Err("Windows BLE is unavailable on this platform".into())
    }

    pub fn is_running(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertises_only_the_generic_service_uuid() {
        assert_eq!(SERVICE_UUID_TEXT, "4a5eac10-6a93-4d4e-aac3-75b4569ab001");
        assert_eq!(SERVICE_UUID_TEXT.len(), 36);
        assert_eq!(
            u128::from_str_radix(&SERVICE_UUID_TEXT.replace('-', ""), 16).unwrap(),
            0x4a5e_ac10_6a93_4d4e_aac3_75b4_569a_b001
        );
    }
}
