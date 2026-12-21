use crate::{commands, unread, AppState, MAIN_WINDOW};
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

const TRAY_ID: &str = "kestrel-tray";

/// Installs the menu-bar item. The icon is a template image so macOS tints it
/// for light and dark menu bars, and its title carries the unread count.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    // macOS uses the white template cutout for the menu bar; Windows uses
    // the colored app tile so the notification-area icon stays legible.
    #[cfg(target_os = "macos")]
    let icon_bytes: &[u8] = include_bytes!("../icons/tray.png");
    #[cfg(not(target_os = "macos"))]
    let icon_bytes: &[u8] = include_bytes!("../icons/32x32.png");
    let icon = match tauri::image::Image::from_bytes(icon_bytes) {
        Ok(image) => Some(image),
        Err(error) => {
            eprintln!("kestrel: tray icon failed to load: {error}");
            app.default_window_icon().cloned()
        }
    };
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Kestrel")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| on_menu_event(app, event.id().as_ref()));

    if let Some(icon) = icon {
        #[cfg(target_os = "macos")]
        {
            builder = builder.icon_templated(icon);
        }
        #[cfg(not(target_os = "macos"))]
        {
            builder = builder.icon(icon);
        }
    }

    let tray = builder.menu(&build_menu(app)?).build(app)?;
    let _ = tray.set_visible(true);
    refresh(app);
    Ok(())
}

fn build_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let (total, dot) = unread::unread_summary(app);
    let (workspaces, active_workspace, window_visible, global_dnd) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.workspaces.clone(),
            config.active_workspace_id.clone(),
            app.get_window(MAIN_WINDOW)
                .and_then(|window| window.is_visible().ok())
                .unwrap_or(false),
            config.settings.global_dnd,
        )
    };

    let summary = if total > 0 {
        format!("{total} unread")
    } else if dot {
        "New activity".to_string()
    } else {
        "Kestrel".to_string()
    };
    let summary_item = MenuItemBuilder::new(summary)
        .id("tray-summary")
        .enabled(false)
        .build(app)?;

    let toggle_label = if window_visible {
        "Hide Kestrel"
    } else {
        "Show Kestrel"
    };
    let toggle = MenuItemBuilder::new(toggle_label)
        .id("tray-toggle")
        .build(app)?;

    let quick_switch = MenuItemBuilder::new("Quick Switch…")
        .id("tray-quick-switch")
        .build(app)?;

    let dnd = CheckMenuItemBuilder::with_id("tray-dnd", "Do Not Disturb")
        .checked(global_dnd)
        .build(app)?;

    let mut workspaces_builder = SubmenuBuilder::new(app, "Workspace");
    for workspace in &workspaces {
        let item = CheckMenuItemBuilder::with_id(
            format!("tray-workspace-{}", workspace.id),
            &workspace.name,
        )
        .checked(active_workspace.as_deref() == Some(workspace.id.as_str()))
        .build(app)?;
        workspaces_builder = workspaces_builder.item(&item);
    }
    let workspaces_menu = workspaces_builder.build()?;

    let sleep_inactive = MenuItemBuilder::new("Sleep Other Services")
        .id("tray-sleep-inactive")
        .build(app)?;

    let check_updates = MenuItemBuilder::new("Check for Updates…")
        .id("tray-check-updates")
        .build(app)?;

    let quit = MenuItemBuilder::new("Quit Kestrel")
        .id("tray-quit")
        .build(app)?;

    MenuBuilder::new(app)
        .item(&summary_item)
        .separator()
        .item(&toggle)
        .item(&quick_switch)
        .item(&dnd)
        .item(&workspaces_menu)
        .separator()
        .item(&sleep_inactive)
        .separator()
        .item(&check_updates)
        .separator()
        .item(&quit)
        .build()
}

/// Rebuilds the menu and updates the menu-bar title after unread, workspace,
/// or window-visibility changes.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }

    let (total, dot) = unread::unread_summary(app);
    let (show_badges, global_dnd) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let settings = &store.config().settings;
        (settings.show_dock_badge, settings.global_dnd)
    };

    let title = if !show_badges {
        None
    } else if total > 0 {
        Some(total.min(999).to_string())
    } else if dot {
        Some("•".to_string())
    } else {
        None
    };

    let _ = tray.set_title(title);
    let mut tooltip = if total > 0 {
        format!("Kestrel — {total} unread")
    } else if dot {
        "Kestrel — new activity".to_string()
    } else {
        "Kestrel".to_string()
    };
    if global_dnd {
        tooltip.push_str(" · Do Not Disturb");
    }
    let _ = tray.set_tooltip(Some(tooltip));
}

fn on_menu_event(app: &AppHandle, id: &str) {
    match id {
        "tray-toggle" => {
            if let Some(window) = app.get_window(MAIN_WINDOW) {
                let visible = window.is_visible().unwrap_or(false);
                if visible {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            refresh(app);
        }
        "tray-quick-switch" => {
            if let Some(window) = app.get_window(MAIN_WINDOW) {
                let _ = window.show();
                let _ = window.set_focus();
            }
            let _ = app.emit_to(crate::MAIN_WEBVIEW, "quick-switch", ());
            refresh(app);
        }
        "tray-dnd" => {
            commands::toggle_global_dnd(app);
        }
        "tray-sleep-inactive" => {
            commands::hibernate_inactive_from_tray(app);
        }
        "tray-check-updates" => {
            if let Some(window) = app.get_window(MAIN_WINDOW) {
                let _ = window.show();
                let _ = window.set_focus();
            }
            let _ = app.emit_to(crate::MAIN_WEBVIEW, "check-updates", ());
        }
        "tray-quit" => {
            app.exit(0);
        }
        _ if id.starts_with("tray-workspace-") => {
            let workspace_id = &id["tray-workspace-".len()..];
            commands::switch_workspace_from_tray(app, workspace_id);
        }
        _ => {}
    }
}
