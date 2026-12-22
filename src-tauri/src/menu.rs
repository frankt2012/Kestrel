use crate::commands;
use crate::{AppState, MAIN_WEBVIEW};
use tauri::menu::{
    CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager};

/// Rebuilds the native menu. The Services menu mirrors the current sidebar
/// order and binds CmdOrCtrl+1…9. macOS gets the standard app menu; Windows
/// uses a conventional File/Edit/View/Services/Window/Help layout with Exit
/// under File instead of a macOS-style app menu.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let (services, global_dnd) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config
                .services
                .iter()
                .filter(|service| {
                    config
                        .active_workspace_id
                        .as_ref()
                        .is_none_or(|workspace| &service.workspace_id == workspace)
                })
                .cloned()
                .collect::<Vec<_>>(),
            config.settings.global_dnd,
        )
    };

    let check_updates = MenuItemBuilder::new("Check for Updates…")
        .id("check-updates")
        .build(app)?;
    #[cfg(target_os = "macos")]
    let app_menu = SubmenuBuilder::new(app, "Kestrel")
        .item(&check_updates)
        .separator()
        .about(None)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    let add_service = MenuItemBuilder::new("Add Service…")
        .id("add-service")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;
    let close_window = PredefinedMenuItem::close_window(app, None)?;
    #[cfg(target_os = "macos")]
    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&add_service)
        .separator()
        .item(&close_window)
        .build()?;
    #[cfg(not(target_os = "macos"))]
    let file_menu = {
        let quit = MenuItemBuilder::new("Exit")
            .id("quit")
            .accelerator("CmdOrCtrl+Q")
            .build(app)?;
        SubmenuBuilder::new(app, "File")
            .item(&add_service)
            .separator()
            .item(&close_window)
            .separator()
            .item(&quit)
            .build()?
    };

    let undo = PredefinedMenuItem::undo(app, None)?;
    let redo = PredefinedMenuItem::redo(app, None)?;
    let cut = PredefinedMenuItem::cut(app, None)?;
    let copy = PredefinedMenuItem::copy(app, None)?;
    let paste = PredefinedMenuItem::paste(app, None)?;
    let select_all = PredefinedMenuItem::select_all(app, None)?;
    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&undo)
        .item(&redo)
        .separator()
        .item(&cut)
        .item(&copy)
        .item(&paste)
        .separator()
        .item(&select_all)
        .build()?;

    let back = MenuItemBuilder::new("Back")
        .id("nav-back")
        .accelerator("CmdOrCtrl+[")
        .build(app)?;
    let forward = MenuItemBuilder::new("Forward")
        .id("nav-forward")
        .accelerator("CmdOrCtrl+]")
        .build(app)?;
    let reload = MenuItemBuilder::new("Reload Service")
        .id("reload")
        .accelerator("CmdOrCtrl+R")
        .build(app)?;
    let home = MenuItemBuilder::new("Service Home")
        .id("nav-home")
        .accelerator("CmdOrCtrl+Shift+H")
        .build(app)?;
    let quick_switch = MenuItemBuilder::new("Quick Switch…")
        .id("quick-switch")
        .accelerator("CmdOrCtrl+K")
        .build(app)?;
    let toggle_sidebar = MenuItemBuilder::new("Toggle Sidebar")
        .id("toggle-sidebar")
        .accelerator("CmdOrCtrl+B")
        .build(app)?;
    let dnd = CheckMenuItemBuilder::with_id("toggle-dnd", "Do Not Disturb")
        .accelerator("CmdOrCtrl+Shift+D")
        .checked(global_dnd)
        .build(app)?;
    #[cfg(target_os = "macos")]
    let fullscreen = PredefinedMenuItem::fullscreen(app, None)?;
    #[cfg(not(target_os = "macos"))]
    let fullscreen = MenuItemBuilder::new("Fullscreen")
        .id("toggle-fullscreen")
        .build(app)?;
    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&back)
        .item(&forward)
        .separator()
        .item(&reload)
        .item(&home)
        .separator()
        .item(&quick_switch)
        .item(&toggle_sidebar)
        .item(&dnd)
        .separator()
        .item(&fullscreen)
        .build()?;

    let mut services_builder = SubmenuBuilder::new(app, "Services");
    if services.is_empty() {
        let empty = MenuItemBuilder::new("No services yet")
            .enabled(false)
            .build(app)?;
        services_builder = services_builder.item(&empty);
    } else {
        for (index, service) in services.iter().take(9).enumerate() {
            let item = MenuItemBuilder::new(format!("{}. {}", index + 1, service.name))
                .id(format!("service-{index}"))
                .accelerator(format!("CmdOrCtrl+{}", index + 1))
                .build(app)?;
            services_builder = services_builder.item(&item);
        }

        if services.len() > 9 {
            let more = MenuItemBuilder::new(format!("…and {} more", services.len() - 9))
                .enabled(false)
                .build(app)?;
            services_builder = services_builder.separator().item(&more);
        }
    }
    let services_menu = services_builder.build()?;

    let minimize = PredefinedMenuItem::minimize(app, None)?;
    let maximize = PredefinedMenuItem::maximize(app, None)?;
    let window_menu = SubmenuBuilder::new(app, "Window")
        .item(&minimize)
        .item(&maximize)
        .build()?;

    #[cfg(target_os = "macos")]
    let menu = MenuBuilder::new(app)
        .items(&[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &services_menu,
            &window_menu,
        ])
        .build()?;
    #[cfg(not(target_os = "macos"))]
    let menu = {
        let help_menu = SubmenuBuilder::new(app, "Help")
            .item(&check_updates)
            .build()?;
        MenuBuilder::new(app)
            .items(&[
                &file_menu,
                &edit_menu,
                &view_menu,
                &services_menu,
                &window_menu,
                &help_menu,
            ])
            .build()?
    };

    app.set_menu(menu)?;
    Ok(())
}

pub fn on_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();

    match id {
        "add-service" => {
            let _ = app.emit_to(MAIN_WEBVIEW, "add-service", ());
        }
        "quick-switch" => {
            let _ = app.emit_to(MAIN_WEBVIEW, "quick-switch", ());
        }
        "toggle-sidebar" => {
            let _ = app.emit_to(MAIN_WEBVIEW, "toggle-sidebar", ());
        }
        "toggle-dnd" => {
            commands::toggle_global_dnd(app);
        }
        "check-updates" => {
            let _ = app.emit_to(MAIN_WEBVIEW, "check-updates", ());
        }
        "nav-back" => {
            with_active(app, |manager, service| manager.back(&service.id));
        }
        "nav-forward" => {
            with_active(app, |manager, service| manager.forward(&service.id));
        }
        "reload" => {
            commands::reload_active(app);
        }
        "nav-home" => {
            with_active(app, |manager, service| {
                manager.home(&service.id, &service.url)
            });
        }
        "toggle-fullscreen" => {
            if let Some(window) = app.get_window(crate::MAIN_WINDOW) {
                let fullscreen = window.is_fullscreen().unwrap_or(false);
                let _ = window.set_fullscreen(!fullscreen);
            }
        }
        "quit" => {
            app.exit(0);
        }
        _ if id.starts_with("service-") => {
            if let Ok(index) = id["service-".len()..].parse::<usize>() {
                switch_to_index(app, index);
            }
        }
        _ => {}
    }
}

fn with_active<F>(app: &AppHandle, action: F)
where
    F: FnOnce(&crate::webviews::WebviewManager, &crate::config::Service) -> Result<(), String>,
{
    let state = app.state::<AppState>();
    if let Some(service) = commands::active_service(&state) {
        let _ = action(&state.webviews, &service);
    }
}

pub fn switch_to_index(app: &AppHandle, index: usize) {
    let state = app.state::<AppState>();
    let id = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        config
            .services
            .iter()
            .filter(|service| {
                config
                    .active_workspace_id
                    .as_ref()
                    .is_none_or(|workspace| &service.workspace_id == workspace)
            })
            .nth(index)
            .map(|service| service.id.clone())
    };

    if let Some(id) = id {
        commands::switch_from_menu(app, &id);
    }
}
