use platform_android_bridge::Client;
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub struct ServiceState {
    pub client: Result<Arc<Client>, String>,
    pub ble: Arc<Mutex<Option<platform_windows::BleNudge>>>,
    _network: Option<platform_windows::NetworkWatcher>,
    _power: Option<platform_windows::PowerWatcher>,
}
impl ServiceState {
    pub fn start(app: &tauri::App) -> Self {
        let ble = Arc::new(Mutex::new(None));
        match start(app) {
            Ok((client, network)) => {
                let slot = ble.clone();
                let weak = Arc::downgrade(&client);
                std::thread::spawn(move || {
                    let nudge = platform_windows::BleNudge::start(Arc::new(move || {
                        if let Some(client) = weak.upgrade() {
                            client.network_changed();
                        }
                    }))
                    .ok();
                    if let Ok(mut slot) = slot.lock() {
                        *slot = nudge;
                    }
                });
                let power_weak = Arc::downgrade(&client);
                let power = platform_windows::PowerWatcher::start(Arc::new(move || {
                    if let Some(client) = power_weak.upgrade() {
                        client.resumed();
                    }
                }))
                .ok();
                Self {
                    client: Ok(client),
                    ble,
                    _network: Some(network),
                    _power: power,
                }
            }
            Err(error) => Self {
                client: Err(error),
                ble,
                _network: None,
                _power: None,
            },
        }
    }
    pub fn command(&self, json: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .command(json)
            .map_err(|e| e.to_string())
    }
    pub fn snapshot(&self) -> Result<serde_json::Value, String> {
        let mut value = match &self.client {
            Ok(client) => serde_json::from_str(&client.snapshot()).map_err(|e| e.to_string())?,
            Err(error) => {
                serde_json::json!({"version":1,"device_id":"","name":"This PC","state":"Degraded","devices":[],"pairing":null,"local_addresses":[],"error":error,"discovery":{"mdns":false,"ble":false}})
            }
        };
        value["autostart"] = serde_json::json!(platform_windows::autostart_enabled()?);
        value["discovery"]["ble"] = serde_json::json!(
            self.ble
                .lock()
                .ok()
                .is_some_and(|ble| ble.as_ref().is_some_and(|ble| ble.is_running()))
        );
        Ok(value)
    }
    pub fn activate_onboarding(&self) {
        if let Ok(client) = &self.client
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&client.snapshot())
            && value["state"] == "Unpaired"
        {
            let _ = client.command("{\"action\":\"discover\"}".into());
        }
    }
}
type Started = (Arc<Client>, platform_windows::NetworkWatcher);
fn start(app: &tauri::App) -> Result<Started, String> {
    let directory = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let key_path = directory.join("storage.key");
    if !key_path.exists() && directory.join("devices.sqlite").exists() {
        return Err("The storage key is missing. Existing device data was preserved. Restore the original key before continuing.".into());
    }
    let key = platform_windows::load_or_create_key(&key_path)?;
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "My PC".into());
    let client = Client::new(
        directory.to_string_lossy().into_owned(),
        name,
        "windows".into(),
        key.to_vec(),
    )
    .map_err(|e| e.to_string())?;
    let weak = Arc::downgrade(&client);
    let network = platform_windows::NetworkWatcher::start(Arc::new(move || {
        if let Some(client) = weak.upgrade() {
            client.network_changed();
        }
    }))?;
    let marker = directory.join("startup-configured");
    if !marker.exists() {
        platform_windows::set_autostart(
            true,
            &std::env::current_exe().map_err(|e| e.to_string())?,
        )?;
        std::fs::write(marker, b"1").map_err(|e| e.to_string())?;
    }
    Ok((client, network))
}
