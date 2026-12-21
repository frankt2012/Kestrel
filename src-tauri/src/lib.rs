mod commands;
mod config;
mod downloads;
#[cfg(target_os = "macos")]
mod drag_strip;
mod governor;
mod icons;
mod menu;
#[cfg(target_os = "macos")]
mod migrate;
mod notifications;
mod power;
#[cfg(target_os = "windows")]
mod shortcuts;
mod tray;
mod unread;
mod updater;
mod webviews;

use config::ConfigStore;
use governor::Governor;
use icons::IconManager;
use std::sync::atomic::AtomicU64;
use std::sync::Mutex;
use tauri::Manager;
use webviews::WebviewManager;

pub const MAIN_WINDOW: &str = "main";
pub const MAIN_WEBVIEW: &str = "main";

pub struct AppState {
    pub store: Mutex<ConfigStore>,
    pub webviews: WebviewManager,
    pub icons: IconManager,
    pub governor: Governor,
    pub downloads: downloads::DownloadManager,
    pub focus_epoch: AtomicU64,
}

pub fn run() {
    #[cfg(target_os = "macos")]
    migrate::legacy_identifier();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init());

    #[cfg(target_os = "windows")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if let Some(window) = app.get_window(MAIN_WINDOW) {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        tray::refresh(app);
    }));

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let builder = builder.on_web_content_process_terminate(|webview| {
        if let Some(service_id) = webviews::service_id_from_label(webview.label()) {
            commands::handle_service_crash(webview.app_handle(), service_id);
        } else {
            // The shell (or a sign-in window) should recover quietly.
            let _ = webview.reload();
        }
    });

    builder
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let store = ConfigStore::load(config_dir)?;
            let launch_at_login = store.config().settings.launch_at_login;
            let icons = IconManager::new(app.handle()).map_err(std::io::Error::other)?;

            app.manage(AppState {
                store: Mutex::new(store),
                webviews: WebviewManager::default(),
                icons,
                governor: Governor::default(),
                downloads: downloads::DownloadManager::default(),
                focus_epoch: AtomicU64::new(0),
            });

            menu::install(app.handle())?;
            notifications::install(app.handle().clone());
            commands::sync_autostart(app.handle(), launch_at_login);

            #[cfg(target_os = "macos")]
            drag_strip::install(app.handle());

            #[cfg(target_os = "macos")]
            downloads::install_context_menu_downloads(app.handle());

            #[cfg(target_os = "windows")]
            if let Some(webview) = app.get_webview(MAIN_WEBVIEW) {
                shortcuts::attach(&webview);
                webviews::install_process_failed_hook(app.handle(), &webview, None);
            }

            icons::spawn_startup_fetch(app.handle().clone());
            governor::spawn(app.handle().clone());
            power::install(app.handle().clone());
            unread::spawn_poller(app.handle().clone());
            unread::update_dock_badge(app.handle());

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Focused(focused) => {
                commands::handle_window_focus(window.app_handle(), *focused);
            }
            tauri::WindowEvent::Resized(_) => {
                #[cfg(target_os = "macos")]
                drag_strip::refresh(window.app_handle());
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // Closing the window is a background action: keep Live and
                // Periodic services, badges, and notifications running. Quit
                // with ⌘Q (or the app menu) really exits.
                api.prevent_close();
                let _ = window.hide();
                tray::refresh(window.app_handle());
            }
            _ => {}
        })
        .on_menu_event(menu::on_menu_event)
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::restore_session,
            commands::activate_service,
            commands::save_service,
            commands::delete_service,
            commands::reorder_services,
            commands::switch_workspace,
            commands::save_workspace,
            commands::reorder_workspaces,
            commands::move_service_to_workspace,
            commands::delete_workspace,
            commands::hibernate_service,
            commands::wake_service,
            commands::hibernate_inactive,
            commands::set_service_muted,
            commands::save_settings,
            commands::set_global_dnd,
            commands::export_config,
            commands::import_config,
            commands::copy_diagnostics,
            commands::open_config_folder,
            updater::app_version,
            updater::check_for_update,
            updater::install_update,
            governor::get_governor_status,
            commands::set_icon_auto,
            commands::set_icon_url,
            commands::set_icon_from_bytes,
            commands::refresh_service_icon,
            commands::set_sidebar,
            commands::clear_service_data,
            commands::set_bounds,
            commands::set_overlay_hidden,
            commands::get_downloads,
            commands::reveal_download,
            commands::open_downloads_folder,
            commands::set_drag_strip,
            commands::begin_window_drag,
            commands::go_back,
            commands::go_forward,
            commands::reload_service,
            commands::go_home,
            commands::copy_active_url,
            commands::open_active_external,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Kestrel")
        .run(|app, event| {
            if let tauri::RunEvent::Ready = event {
                // AppKit is not ready for a status item during setup; attach it
                // just after the event loop starts.
                let handle = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(3000));
                    let main_handle = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = tray::install(&main_handle);
                    });
                });
            }
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                if let Some(window) = app.get_window(MAIN_WINDOW) {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                tray::refresh(app);
            }
        });
}
