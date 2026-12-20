#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc_client;

use lomen_protocol::methods;
use serde_json::{json, Value};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};

#[tauri::command]
async fn rpc_call(method: String, params: Option<Value>) -> Result<Value, String> {
    ipc_client::send_rpc(&method, params.unwrap_or_else(|| json!({}))).await
}

#[tauri::command]
fn get_socket_path() -> String {
    ipc_client::resolve_socket_path().display().to_string()
}

#[tauri::command]
fn get_connection_status() -> Value {
    json!({
        "connected": ipc_client::is_connected(),
        "socket": ipc_client::resolve_socket_path().display().to_string()
    })
}

#[tauri::command]
fn start_mock_daemon() -> Result<String, String> {
    ipc_client::spawn_local_mock_daemon()
}

fn main() {
    // Workaround for WebKitGTK 4.1 blank/broken rendering on Wayland + NVIDIA hybrid GPUs.
    // Must be set before GTK/WebKit initializes.
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
    {
        // SAFETY: Called single-threaded at process startup before spawning threads or GTK init.
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            ipc_client::spawn_event_stream(handle.clone());

            // Build System Tray with quick-switch performance profiles
            let show_i = MenuItem::with_id(app, "show", "Show Lomen", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let eco_i = MenuItem::with_id(app, "profile_eco", "Profile: Eco", true, None::<&str>)?;
            let bal_i =
                MenuItem::with_id(app, "profile_balanced", "Profile: Balanced", true, None::<&str>)?;
            let perf_i = MenuItem::with_id(
                app,
                "profile_performance",
                "Profile: Performance",
                true,
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Lomen", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&show_i, &sep1, &eco_i, &bal_i, &perf_i, &sep2, &quit_i],
            )?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("Lomen — Hardware Control")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "profile_eco" => {
                        tauri::async_runtime::spawn(async {
                            let _ = ipc_client::send_rpc(
                                methods::CONTROL_SET_PROFILE,
                                json!({ "profile": "eco" }),
                            )
                            .await;
                        });
                    }
                    "profile_balanced" => {
                        tauri::async_runtime::spawn(async {
                            let _ = ipc_client::send_rpc(
                                methods::CONTROL_SET_PROFILE,
                                json!({ "profile": "balanced" }),
                            )
                            .await;
                        });
                    }
                    "profile_performance" => {
                        tauri::async_runtime::spawn(async {
                            let _ = ipc_client::send_rpc(
                                methods::CONTROL_SET_PROFILE,
                                json!({ "profile": "performance" }),
                            )
                            .await;
                        });
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Minimize to system tray instead of exiting on window close
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            rpc_call,
            get_socket_path,
            get_connection_status,
            start_mock_daemon
        ])
        .run(tauri::generate_context!())
        .expect("error while running OmenDeck Tauri application");
}
