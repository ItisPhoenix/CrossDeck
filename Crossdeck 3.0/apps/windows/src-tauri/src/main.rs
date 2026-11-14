#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let window = app.get_webview_window("main").ok_or("main window missing")?;
            #[cfg(target_os = "windows")]
            if let Err(mica_error) = window_vibrancy::apply_mica(&window, None)
                && let Err(acrylic_error) = window_vibrancy::apply_acrylic(&window, Some((24, 30, 44, 240))) {
                    eprintln!("Native glass unavailable; solid web surface fallback: {mica_error}; {acrylic_error}");
                    window.set_background_color(Some(tauri::webview::Color(239, 242, 250, 255)))?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run M0 glass spike");
}
