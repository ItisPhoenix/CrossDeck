#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

mod service;
use service::ServiceState;
#[tauri::command]
fn client_snapshot(service: tauri::State<'_, ServiceState>) -> Result<String, String> {
    Ok(service.snapshot()?.to_string())
}
#[tauri::command]
fn set_autostart(enabled: bool) -> Result<(), String> {
    platform_windows::set_autostart(
        enabled,
        &std::env::current_exe().map_err(|e| e.to_string())?,
    )
}
#[tauri::command]
fn client_command(service: tauri::State<'_, ServiceState>, json: String) -> Result<(), String> {
    service.command(json)
}
#[tauri::command]
fn clipboard_history(
    service: tauri::State<'_, ServiceState>,
    query: String,
    kind: Option<String>,
    pinned_only: bool,
    limit: u32,
) -> Result<String, String> {
    service.clipboard_history(query, kind, pinned_only, limit)
}
#[tauri::command]
fn clipboard_copy(service: tauri::State<'_, ServiceState>, id: String) -> Result<(), String> {
    service.clipboard_copy(id)
}
#[tauri::command]
fn clipboard_pin(
    service: tauri::State<'_, ServiceState>,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    service.clipboard_pin(id, pinned)
}
#[tauri::command]
fn clipboard_delete(service: tauri::State<'_, ServiceState>, id: String) -> Result<(), String> {
    service.clipboard_delete(id)
}
#[tauri::command]
fn clipboard_clear(
    service: tauri::State<'_, ServiceState>,
    keep_pinned: bool,
) -> Result<(), String> {
    service.clipboard_clear(keep_pinned)
}
#[tauri::command]
fn clipboard_send_text(
    service: tauri::State<'_, ServiceState>,
    text: String,
) -> Result<(), String> {
    service.clipboard_send_text(text)
}
#[tauri::command]
fn transfer_send_files(
    service: tauri::State<'_, ServiceState>,
    peer_id: String,
    paths: Vec<String>,
    priority: Option<String>,
) -> Result<String, String> {
    service.transfer_send_files(peer_id, paths, priority)
}
#[tauri::command]
fn transfer_pause(
    service: tauri::State<'_, ServiceState>,
    transfer_id: String,
) -> Result<(), String> {
    service.transfer_pause(transfer_id)
}
#[tauri::command]
fn transfer_resume(
    service: tauri::State<'_, ServiceState>,
    transfer_id: String,
) -> Result<(), String> {
    service.transfer_resume(transfer_id)
}
#[tauri::command]
fn transfer_cancel(
    service: tauri::State<'_, ServiceState>,
    transfer_id: String,
    reason: String,
) -> Result<(), String> {
    service.transfer_cancel(transfer_id, reason)
}
#[tauri::command]
fn transfer_get_progress(
    service: tauri::State<'_, ServiceState>,
    transfer_id: String,
) -> Result<Option<platform_android_bridge::BridgeTransferProgress>, String> {
    Ok(service.transfer_get_progress(transfer_id))
}
#[tauri::command]
fn transfer_list(
    service: tauri::State<'_, ServiceState>,
    limit: u32,
) -> Result<String, String> {
    service.transfer_list(limit)
}
#[tauri::command]
fn transfer_get_download_dir(
    service: tauri::State<'_, ServiceState>,
) -> Result<String, String> {
    service.transfer_get_download_dir()
}
#[tauri::command]
fn transfer_set_download_dir(
    service: tauri::State<'_, ServiceState>,
    dir: String,
) -> Result<(), String> {
    service.transfer_set_download_dir(dir)
}
#[tauri::command]
fn open_file(service: tauri::State<'_, ServiceState>, path: String) -> Result<(), String> {
    service.open_file(path)
}
#[tauri::command]
fn show_in_folder(service: tauri::State<'_, ServiceState>, path: String) -> Result<(), String> {
    service.show_in_folder(path)
}
#[tauri::command]
fn set_explorer_integration(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        platform_windows::register_explorer_context_menu(&exe)
    } else {
        platform_windows::unregister_explorer_context_menu()
    }
}
fn main() {
    let context = tauri::generate_context!();
    let title = context
        .config()
        .product_name
        .as_deref()
        .unwrap_or("CrossDeck");
    let _instance =
        match platform_windows::SingleInstance::acquire(&context.config().identifier, title) {
            Ok(Some(guard)) => guard,
            Ok(None) => return,
            Err(error) => {
                eprintln!("Cannot start CrossDeck: {error}");
                return;
            }
        };
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            client_snapshot,
            client_command,
            set_autostart,
            clipboard_history,
            clipboard_copy,
            clipboard_pin,
            clipboard_delete,
            clipboard_clear,
            clipboard_send_text,
            transfer_send_files,
            transfer_pause,
            transfer_resume,
            transfer_cancel,
            transfer_get_progress,
            transfer_list,
            transfer_get_download_dir,
            transfer_set_download_dir,
            open_file,
            show_in_folder,
            set_explorer_integration
        ])
        .setup(|app| {
            app.manage(ServiceState::start(app));
            let window = app.get_webview_window("main").ok_or("main window missing")?;
            let show=tauri::menu::MenuItem::with_id(app,"show","Open CrossDeck",true,None::<&str>)?;
            let quit=tauri::menu::MenuItem::with_id(app,"quit","Quit CrossDeck",true,None::<&str>)?;
            let menu=tauri::menu::Menu::with_items(app,&[&show,&quit])?;
            let mut tray=tauri::tray::TrayIconBuilder::new().menu(&menu).tooltip("CrossDeck — trusted device connection").on_menu_event(|app,event|{
                match event.id.as_ref(){
                    "show"=>{if let Some(window)=app.get_webview_window("main"){let _=window.show();let _=window.set_focus();app.state::<ServiceState>().activate_onboarding();}},
                    "quit"=>{if let Ok(client)=&app.state::<ServiceState>().client{client.shutdown();}app.exit(0);},_=>{}
                }
            });
            if let Some(icon)=app.default_window_icon(){tray=tray.icon(icon.clone());}
            tray.build(app)?;
            let close_window=window.clone();
            let events_app=app.handle().clone();
            window.on_window_event(move|event|{match event{
                tauri::WindowEvent::CloseRequested{api,..}=>{api.prevent_close();let _=close_window.hide();},
                tauri::WindowEvent::Focused(true)=>events_app.state::<ServiceState>().activate_onboarding(),_=>{}
            }});
            #[cfg(target_os = "windows")]
            if let Err(mica_error) = window_vibrancy::apply_mica(&window, None)
                && let Err(acrylic_error) = window_vibrancy::apply_acrylic(&window, Some((24, 30, 44, 240))) {
                    eprintln!("Native glass unavailable; solid web surface fallback: {mica_error}; {acrylic_error}");
                    window.set_background_color(Some(tauri::webview::Color(239, 242, 250, 255)))?;
            }
            if !std::env::args().any(|arg|arg=="--background"){window.show()?;window.set_focus()?;app.state::<ServiceState>().activate_onboarding();}
            Ok(())
        })
        .run(context)
        .expect("failed to run CrossDeck");
}
