use platform_android_bridge::Client;
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub struct ServiceState {
    pub client: Result<Arc<Client>, String>,
    pub ble: Arc<Mutex<Option<platform_windows::BleNudge>>>,
    _network: Option<Arc<platform_windows::NetworkWatcher>>,
    _power: Option<platform_windows::PowerWatcher>,
    _clipboard: Option<Arc<platform_windows::ClipboardWatcher>>,
}

impl ServiceState {
    pub fn start(app: &tauri::App) -> Self {
        let ble = Arc::new(Mutex::new(None));
        match start(app) {
            Ok((client, network, clipboard)) => {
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
                let power_net_weak = Arc::downgrade(&network);
                let power = platform_windows::PowerWatcher::start(Arc::new(move || {
                    if let Some(net) = power_net_weak.upgrade() {
                        net.notify_resume();
                    }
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
                    _clipboard: Some(clipboard),
                }
            }
            Err(error) => Self {
                client: Err(error),
                ble,
                _network: None,
                _power: None,
                _clipboard: None,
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
        value["explorer_integration"] =
            serde_json::json!(platform_windows::is_explorer_context_menu_registered());
        if let Ok(client) = &self.client {
            value["download_dir"] = serde_json::json!(client.transfer_get_download_dir());
        }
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

    pub fn clipboard_history(
        &self,
        query: String,
        kind: Option<String>,
        pinned_only: bool,
        limit: u32,
    ) -> Result<String, String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .clipboard_history(query, kind, pinned_only, limit)
            .map_err(|e| e.to_string())
    }

    pub fn clipboard_copy(&self, id: String) -> Result<(), String> {
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let json = client.clipboard_get(id).map_err(|e| e.to_string())?;
        let item: clipboard::ClipboardItem =
            serde_json::from_str(&json).map_err(|e| e.to_string())?;

        let echo = client.echo_detector();
        platform_windows::write_clipboard(&item.payload, &echo)
    }

    pub fn clipboard_pin(&self, id: String, pinned: bool) -> Result<(), String> {
        let cmd = serde_json::json!({
            "action": "pin_clipboard",
            "id": id,
            "pinned": pinned,
        });
        self.command(cmd.to_string())
    }

    pub fn clipboard_delete(&self, id: String) -> Result<(), String> {
        let cmd = serde_json::json!({
            "action": "delete_clipboard",
            "id": id,
        });
        self.command(cmd.to_string())
    }

    pub fn clipboard_clear(&self, keep_pinned: bool) -> Result<(), String> {
        let cmd = serde_json::json!({
            "action": "clear_clipboard",
            "keep_pinned": keep_pinned,
        });
        self.command(cmd.to_string())
    }

    pub fn clipboard_send_text(&self, text: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .clipboard_send_text(text)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_send_files(
        &self,
        peer_id: String,
        paths: Vec<String>,
        priority: Option<String>,
    ) -> Result<String, String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_send_files(peer_id, paths, priority)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_pause(&self, transfer_id: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_pause(transfer_id)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_resume(&self, transfer_id: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_resume(transfer_id)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_cancel(&self, transfer_id: String, reason: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_cancel(transfer_id, reason)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_get_progress(
        &self,
        transfer_id: String,
    ) -> Option<platform_android_bridge::BridgeTransferProgress> {
        self.client
            .as_ref()
            .ok()?
            .transfer_get_progress(transfer_id)
    }

    pub fn transfer_list(&self, limit: u32) -> Result<String, String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_list(limit)
            .map_err(|e| e.to_string())
    }

    pub fn transfer_get_download_dir(&self) -> Result<String, String> {
        Ok(self
            .client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_get_download_dir())
    }

    pub fn transfer_set_download_dir(&self, dir: String) -> Result<(), String> {
        self.client
            .as_ref()
            .map_err(Clone::clone)?
            .transfer_set_download_dir(dir);
        Ok(())
    }

    pub fn open_file(&self, path: String) -> Result<(), String> {
        platform_windows::open_path(std::path::Path::new(&path))
    }

    pub fn show_in_folder(&self, path: String) -> Result<(), String> {
        platform_windows::show_in_folder(std::path::Path::new(&path))
    }
}

type Started = (
    Arc<Client>,
    Arc<platform_windows::NetworkWatcher>,
    Arc<platform_windows::ClipboardWatcher>,
);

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

    let weak_changed = Arc::downgrade(&client);
    let weak_available = Arc::downgrade(&client);
    let weak_targets = Arc::downgrade(&client);
    let network = Arc::new(platform_windows::NetworkWatcher::start(
        Arc::new(move || {
            if let Some(client) = weak_changed.upgrade() {
                client.network_changed();
            }
        }),
        Arc::new(move || {
            if let Some(client) = weak_available.upgrade() {
                client.network_available();
            }
        }),
        Arc::new(move || {
            if let Some(client) = weak_targets.upgrade() {
                client.known_peer_addresses()
            } else {
                Vec::new()
            }
        }),
    )?);

    // Incoming remote clipboard -> write to Windows clipboard
    let echo_detector = client.echo_detector();
    let echo_detector_remote = echo_detector.clone();
    client.on_clipboard(Arc::new(move |item| {
        let _ = platform_windows::write_clipboard(&item.payload, &echo_detector_remote);
    }));

    // Local Windows clipboard changes -> broadcast to connected devices
    let weak_clipboard = Arc::downgrade(&client);
    let clipboard = Arc::new(platform_windows::ClipboardWatcher::start(
        move |payload| {
            if let Some(client) = weak_clipboard.upgrade() {
                let _ = client.broadcast_clipboard(payload);
            }
        },
        echo_detector,
    )?);

    let marker = directory.join("startup-configured");
    if !marker.exists() {
        platform_windows::set_autostart(
            true,
            &std::env::current_exe().map_err(|e| e.to_string())?,
        )?;
        if let Ok(exe) = std::env::current_exe() {
            let _ = platform_windows::register_explorer_context_menu(&exe);
        }
        std::fs::write(marker, b"1").map_err(|e| e.to_string())?;
    }
    Ok((client, network, clipboard))
}
