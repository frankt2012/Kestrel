use crate::config::{
    sanitize_accent_preset, validate_service, IconMode, Service, ServiceInput, Settings, UiState,
    Workspace,
};
use crate::downloads::DownloadEntry;
use crate::webviews::{Bounds, HibernateReason, Unread, WebviewManager};
use crate::{icons, menu, unread};
use crate::{AppState, MAIN_WEBVIEW, MAIN_WINDOW};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Local;
use serde::Serialize;
use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_dialog::DialogExt;
use url::Url;

fn governance(state: &AppState) -> (Settings, Vec<Service>) {
    let store = state.store.lock().unwrap();
    let config = store.config();
    (config.settings.clone(), config.services.clone())
}

fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| format!("Could not update launch at login: {error}"))
}

/// Keep the macOS login-item state aligned with the saved setting at startup.
pub fn sync_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let current = manager.is_enabled().unwrap_or(false);
    if current == enabled {
        return;
    }
    if let Err(error) = apply_autostart(app, enabled) {
        eprintln!("kestrel: {error}");
    }
}

fn set_global_dnd_impl(app: &AppHandle, state: &AppState, enabled: bool) -> Result<(), String> {
    {
        let mut store = state.store.lock().unwrap();
        store.config_mut().settings.global_dnd = enabled;
        store.save().map_err(save_error)?;
    }
    menu::install(app).map_err(|error| error.to_string())?;
    crate::tray::refresh(app);
    unread::update_dock_badge(app);
    Ok(())
}

/// Tray/menu shortcut for global Do Not Disturb.
pub fn toggle_global_dnd(app: &AppHandle) {
    let state = app.state::<AppState>();
    let enabled = {
        let store = state.store.lock().unwrap();
        !store.config().settings.global_dnd
    };
    if let Err(error) = set_global_dnd_impl(app, &state, enabled) {
        eprintln!("kestrel: could not toggle Do Not Disturb: {error}");
    }
    let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot(&state, None));
}

fn evict_for_incoming(state: &AppState, incoming: &str, previous_active: Option<&str>) {
    let (settings, services) = governance(state);
    state.webviews.evict_for_capacity(
        incoming,
        previous_active,
        &services,
        settings.max_loaded_inactive,
    );
}

fn record_recent(config: &mut crate::config::Config, id: &str) {
    let recents = &mut config.ui.recent_service_ids;
    recents.retain(|recent| recent != id);
    recents.insert(0, id.to_string());
    recents.truncate(12);
}

fn preferred_workspace_service(
    config: &crate::config::Config,
    workspace_id: &str,
) -> Option<String> {
    config
        .active_service_id
        .clone()
        .filter(|id| {
            config
                .services
                .iter()
                .any(|service| &service.id == id && service.workspace_id == workspace_id)
        })
        .or_else(|| {
            config
                .services
                .iter()
                .find(|service| service.workspace_id == workspace_id)
                .map(|service| service.id.clone())
        })
}

/// Applies a workspace switch and unloads the other workspace's views.
fn switch_workspace_impl(
    app: &AppHandle,
    state: &AppState,
    workspace_id: &str,
) -> Result<(), String> {
    let (previous_active, target_active, services) = {
        let mut store = state.store.lock().unwrap();
        let config = store.config();
        if !config
            .workspaces
            .iter()
            .any(|workspace| workspace.id == workspace_id)
        {
            return Err("That workspace no longer exists.".into());
        }

        let previous_active = config.active_service_id.clone();
        let target_active = preferred_workspace_service(config, workspace_id);
        {
            let config = store.config_mut();
            config.active_workspace_id = Some(workspace_id.to_string());
            config.active_service_id = target_active.clone();
            if let Some(active) = target_active.as_ref() {
                record_recent(config, active);
            }
        }
        store.save().map_err(save_error)?;
        let config = store.config();
        (previous_active, target_active, config.services.clone())
    };

    state.webviews.hibernate_other_workspaces(
        workspace_id,
        &services,
        target_active.as_deref(),
        HibernateReason::Workspace,
    );

    let mut error = None;
    if let Some(active) = target_active.as_deref() {
        if let Some(service) = services.iter().find(|service| service.id == active) {
            evict_for_incoming(state, service.id.as_str(), previous_active.as_deref());
            error = state
                .webviews
                .activate(
                    app,
                    service,
                    previous_active.as_deref(),
                    state.webviews.overlay_hidden(),
                )
                .err();
        }
        for service in &services {
            if service.workspace_id == workspace_id
                && service.id != active
                && (service.notification_policy.is_live() || service.keep_loaded)
            {
                if let Err(load_error) = state.webviews.preload(app, service) {
                    eprintln!(
                        "webdeck: could not preload workspace service {}: {load_error}",
                        service.name
                    );
                }
            }
        }
    }

    unread::update_dock_badge(app);
    rebuild_menu(app);
    if let Some(error) = error {
        Err(error)
    } else {
        Ok(())
    }
}

#[tauri::command]
pub async fn switch_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    switch_workspace_impl(&app, &state, &id)?;
    Ok(snapshot(&state, None))
}

/// Tray-driven workspace switch. Mirrors the command but pushes a fresh
/// snapshot to the shell because no invoke caller is waiting on it.
pub fn switch_workspace_from_tray(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Err(error) = switch_workspace_impl(&app, &state, &id) {
            eprintln!("kestrel: tray workspace switch failed: {error}");
        }
        let snapshot = snapshot(&state, None);
        let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
    });
}

/// Tray-driven "sleep other services". Keeps the active service and any
/// pinned or media-playing service loaded.
pub fn hibernate_inactive_from_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (active, services) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (config.active_service_id.clone(), config.services.clone())
    };
    let media = state.webviews.media_map();
    for id in state.webviews.loaded_ids() {
        if Some(id.as_str()) == active.as_deref() {
            continue;
        }
        let Some(service) = services.iter().find(|service| service.id == id) else {
            continue;
        };
        if service.keep_loaded || media.get(&id).copied().unwrap_or(false) {
            continue;
        }
        state.webviews.hibernate(&id, HibernateReason::Manual);
    }
    let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot(&state, None));
}

#[tauri::command]
pub fn save_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
) -> Result<Snapshot, String> {
    let name = name.trim().chars().take(64).collect::<String>();
    if name.is_empty() {
        return Err("Give the workspace a name.".into());
    }
    {
        let mut store = state.store.lock().unwrap();
        if let Some(id) = id {
            let workspace = store
                .config_mut()
                .workspaces
                .iter_mut()
                .find(|workspace| workspace.id == id)
                .ok_or_else(|| "That workspace no longer exists.".to_string())?;
            workspace.name = name;
        } else {
            store.config_mut().workspaces.push(Workspace::new(name));
        }
        store.save().map_err(save_error)?;
    }
    rebuild_menu(&app);
    crate::tray::refresh(&app);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn reorder_workspaces(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Snapshot, String> {
    {
        let mut store = state.store.lock().unwrap();
        let config = store.config();
        if ids.len() != config.workspaces.len() {
            return Err("The workspace order did not include every workspace.".into());
        }
        let mut by_id: HashMap<String, Workspace> = config
            .workspaces
            .iter()
            .cloned()
            .map(|workspace| (workspace.id.clone(), workspace))
            .collect();
        let mut ordered = Vec::with_capacity(ids.len());
        for id in &ids {
            let workspace = by_id
                .remove(id)
                .ok_or_else(|| "The workspace order named an unknown workspace.".to_string())?;
            ordered.push(workspace);
        }
        if !by_id.is_empty() {
            return Err("The workspace order was missing a workspace.".into());
        }
        store.config_mut().workspaces = ordered;
        store.save().map_err(save_error)?;
    }

    rebuild_menu(&app);
    crate::tray::refresh(&app);
    Ok(snapshot(&state, None))
}

/// Moves one service to another workspace without changing the active
/// workspace. If the moved service was active, the next service in the current
/// workspace becomes active (or the workspace shows its empty state).
#[tauri::command]
pub async fn move_service_to_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    workspace_id: String,
) -> Result<Snapshot, String> {
    let was_active = {
        let mut store = state.store.lock().unwrap();
        let config = store.config();
        if !config
            .workspaces
            .iter()
            .any(|workspace| workspace.id == workspace_id)
        {
            return Err("That workspace no longer exists.".into());
        }
        let index = config
            .services
            .iter()
            .position(|service| service.id == id)
            .ok_or_else(|| "That service no longer exists.".to_string())?;
        if config.services[index].workspace_id == workspace_id {
            return Ok(snapshot(&state, None));
        }

        let was_active = config.active_service_id.as_deref() == Some(id.as_str());
        let active_workspace = config.active_workspace_id.clone();
        let mut moved = config.services[index].clone();
        moved.workspace_id = workspace_id.clone();

        {
            let config = store.config_mut();
            config.services.remove(index);
            // Add to the end of the target workspace while preserving the
            // relative order of every other service.
            let insert_at = config
                .services
                .iter()
                .rposition(|service| service.workspace_id == workspace_id)
                .map(|last| last + 1)
                .unwrap_or(config.services.len());
            config.services.insert(insert_at, moved);
            if was_active {
                let next = active_workspace.as_ref().and_then(|workspace| {
                    config
                        .services
                        .iter()
                        .find(|service| &service.workspace_id == workspace)
                        .map(|service| service.id.clone())
                });
                config.active_service_id = next;
            }
        }
        store.save().map_err(save_error)?;
        was_active
    };

    let (services, active_workspace, active_service_id) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.services.clone(),
            config.active_workspace_id.clone(),
            config.active_service_id.clone(),
        )
    };

    if let Some(workspace) = active_workspace.as_deref() {
        state.webviews.hibernate_other_workspaces(
            workspace,
            &services,
            active_service_id.as_deref(),
            HibernateReason::Workspace,
        );
    }

    let mut error = None;
    if was_active {
        if let Some(service) = active_service_id
            .as_deref()
            .and_then(|active| services.iter().find(|service| service.id == active))
        {
            evict_for_incoming(&state, &service.id, None);
            error = state
                .webviews
                .activate(&app, service, None, state.webviews.overlay_hidden())
                .err();
        }
    }

    unread::update_dock_badge(&app);
    rebuild_menu(&app);
    crate::tray::refresh(&app);
    Ok(snapshot(&state, error))
}

#[tauri::command]
pub async fn delete_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let (active_workspace, was_active, fallback) = {
        let mut store = state.store.lock().unwrap();
        let config = store.config();
        if config.workspaces.len() <= 1 {
            return Err("Keep at least one workspace.".into());
        }
        let index = config
            .workspaces
            .iter()
            .position(|workspace| workspace.id == id)
            .ok_or_else(|| "That workspace no longer exists.".to_string())?;
        let was_active = config.active_workspace_id.as_deref() == Some(id.as_str());
        let active_workspace = config.active_workspace_id.clone();
        let fallback = config.workspaces[index.saturating_sub(1)].id.clone();
        let fallback = if fallback == id {
            config
                .workspaces
                .iter()
                .find(|workspace| workspace.id != id)
                .map(|workspace| workspace.id.clone())
                .unwrap_or_default()
        } else {
            fallback
        };

        {
            let config = store.config_mut();
            config.workspaces.remove(index);
            let fallback_id = fallback.clone();
            for service in &mut config.services {
                if service.workspace_id == id {
                    service.workspace_id = fallback_id.clone();
                }
            }
            if was_active {
                config.active_workspace_id = Some(fallback_id);
                config.active_service_id = None;
            }
        }
        store.save().map_err(save_error)?;
        (active_workspace, was_active, fallback)
    };

    if was_active {
        switch_workspace_impl(&app, &state, &fallback)?;
    } else if let Some(active) = active_workspace {
        let (services, active_service) = {
            let store = state.store.lock().unwrap();
            let config = store.config();
            (config.services.clone(), config.active_service_id.clone())
        };
        state.webviews.hibernate_other_workspaces(
            &active,
            &services,
            active_service.as_deref(),
            HibernateReason::Workspace,
        );
        let (settings, services) = governance(&state);
        state.webviews.enforce_capacity(
            active_service.as_deref(),
            &services,
            settings.max_loaded_inactive,
        );
    }
    rebuild_menu(&app);
    crate::tray::refresh(&app);
    Ok(snapshot(&state, None))
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub services: Vec<Service>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: Option<String>,
    pub ui: UiState,
    pub settings: Settings,
    pub active_service_id: Option<String>,
    pub active_url: Option<String>,
    pub sleeping_service_ids: Vec<String>,
    pub loaded_service_ids: Vec<String>,
    pub crashed_service_ids: Vec<String>,
    pub unread: HashMap<String, Unread>,
    pub icons: HashMap<String, String>,
    pub error: Option<String>,
    pub platform: &'static str,
}

pub fn snapshot(state: &AppState, error: Option<String>) -> Snapshot {
    let (services, workspaces, active_workspace_id, ui, settings, active_service_id) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.services.clone(),
            config.workspaces.clone(),
            config.active_workspace_id.clone(),
            config.ui.clone(),
            config.settings.clone(),
            config.active_service_id.clone(),
        )
    };

    let active_url = active_service_id.as_ref().and_then(|id| {
        state.webviews.url(id).or_else(|| {
            services
                .iter()
                .find(|service| &service.id == id)
                .map(|service| service.url.clone())
        })
    });

    Snapshot {
        icons: state.icons.snapshot(&services),
        services,
        workspaces,
        active_workspace_id,
        ui,
        settings,
        active_service_id,
        active_url,
        sleeping_service_ids: state.webviews.sleeping_ids(),
        loaded_service_ids: state.webviews.loaded_ids(),
        crashed_service_ids: state.webviews.crashed_ids(),
        unread: state.webviews.unread_map(),
        error,
        platform: std::env::consts::OS,
    }
}

pub fn active_service(state: &AppState) -> Option<Service> {
    let store = state.store.lock().unwrap();
    let config = store.config();
    let id = config.active_service_id.as_deref()?;
    config
        .services
        .iter()
        .find(|service| service.id == id)
        .cloned()
}

/// Validates the service id, marks it active, and persists the choice.
/// Returns the previously active service id so its view can be hidden.
pub fn select_service(state: &AppState, id: &str) -> Result<Option<String>, String> {
    let mut store = state.store.lock().unwrap();
    let config = store.config();

    if !config.services.iter().any(|service| service.id == id) {
        return Err("That service no longer exists.".into());
    }

    let previous = config
        .active_service_id
        .clone()
        .filter(|previous| previous != id);

    store.config_mut().active_service_id = Some(id.to_string());
    {
        let recents = &mut store.config_mut().ui.recent_service_ids;
        recents.retain(|recent| recent != id);
        recents.insert(0, id.to_string());
        recents.truncate(12);
    }
    store
        .save()
        .map_err(|error| format!("Could not save the active service: {error}"))?;

    Ok(previous)
}

fn no_active() -> String {
    "No service is selected. Add one to get started.".into()
}

fn save_error(error: std::io::Error) -> String {
    format!("Could not save the config file: {error}")
}

fn rebuild_menu(app: &AppHandle) {
    if let Err(error) = menu::install(app) {
        eprintln!("kestrel: could not rebuild the app menu: {error}");
    }
}

/// Called by the app-level WebKit termination hook when a service view's
/// content process exits. The shell shows a recovery state until the user
/// reloads the service or activates it again.
pub fn handle_service_crash(app: &AppHandle, service_id: &str) {
    let state = app.state::<AppState>();
    let known = state
        .store
        .lock()
        .unwrap()
        .config()
        .services
        .iter()
        .any(|service| service.id == service_id);
    if !known || !state.webviews.mark_crashed(service_id) {
        return;
    }
    let snapshot = snapshot(&state, None);
    let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    snapshot(&state, None)
}

/// Called by the shell after it knows its content rectangle. Picks the saved
/// active service (or the first one) and creates its webview.
#[tauri::command]
pub async fn restore_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bounds: Bounds,
) -> Result<Snapshot, String> {
    state.webviews.set_bounds(bounds);

    let target = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        config.active_service_id.clone().filter(|id| {
            config.services.iter().any(|service| {
                &service.id == id
                    && Some(&service.workspace_id) == config.active_workspace_id.as_ref()
            })
        })
    };

    let mut error = None;
    if let Some(id) = target {
        let previous = select_service(&state, &id)?;
        if let Some(service) = active_service(&state) {
            error = state
                .webviews
                .activate(
                    &app,
                    &service,
                    previous.as_deref(),
                    state.webviews.overlay_hidden(),
                )
                .err();
        }
    }

    let (settings, services, active_id, active_workspace) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.settings.clone(),
            config.services.clone(),
            config.active_service_id.clone(),
            config.active_workspace_id.clone(),
        )
    };

    for service in &services {
        if Some(&service.id) == active_id.as_ref() {
            continue;
        }

        let in_active_workspace = Some(&service.workspace_id) == active_workspace.as_ref();
        if in_active_workspace && (service.notification_policy.is_live() || service.keep_loaded) {
            if let Err(error) = state.webviews.preload(&app, service) {
                eprintln!("kestrel: could not preload {}: {error}", service.name);
            }
        } else if settings.hibernate_on_startup && service.hibernate_enabled {
            state
                .webviews
                .mark_sleeping(&service.id, HibernateReason::Startup);
        }
    }

    Ok(snapshot(&state, error))
}

#[tauri::command]
pub async fn activate_service(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let workspace = find_service(&state, &id)
        .map(|service| service.workspace_id)
        .unwrap_or_default();
    let active_workspace = {
        let store = state.store.lock().unwrap();
        store
            .config()
            .active_workspace_id
            .clone()
            .unwrap_or_default()
    };
    if !workspace.is_empty() && workspace != active_workspace {
        switch_workspace_impl(&app, &state, &workspace)?;
    }

    let previous = select_service(&state, &id)?;
    let service = active_service(&state).ok_or_else(no_active)?;
    evict_for_incoming(&state, &service.id, previous.as_deref());

    let error = state
        .webviews
        .activate(
            &app,
            &service,
            previous.as_deref(),
            state.webviews.overlay_hidden(),
        )
        .err();

    unread::update_dock_badge(&app);
    Ok(snapshot(&state, error))
}

#[tauri::command]
pub async fn save_service(
    app: AppHandle,
    state: State<'_, AppState>,
    input: ServiceInput,
) -> Result<Snapshot, String> {
    let (service, previous_active, was_active, requires_reload, url_changed, created) = {
        let mut store = state.store.lock().unwrap();
        let config = store.config();

        let existing_index = input
            .id
            .as_ref()
            .and_then(|id| config.services.iter().position(|service| &service.id == id));
        let existing = existing_index.map(|index| config.services[index].clone());
        let mut service = validate_service(&input, existing.as_ref())?;
        if !config
            .workspaces
            .iter()
            .any(|workspace| workspace.id == service.workspace_id)
        {
            service.workspace_id = config
                .active_workspace_id
                .clone()
                .or_else(|| {
                    config
                        .workspaces
                        .first()
                        .map(|workspace| workspace.id.clone())
                })
                .unwrap_or_default();
        }

        let requires_reload = existing.as_ref().is_some_and(|old| {
            old.url != service.url
                || old.resolved_user_agent() != service.resolved_user_agent()
                || old.notification_policy != service.notification_policy
                || old.open_links_externally != service.open_links_externally
                || old.badge_selector != service.badge_selector
                || old.badge_script != service.badge_script
                || old.custom_css != service.custom_css
                || old.custom_css_enabled != service.custom_css_enabled
                || old.custom_js != service.custom_js
                || old.custom_js_enabled != service.custom_js_enabled
                || (old.zoom_level - service.zoom_level).abs() > f64::EPSILON
                || old.spellcheck_enabled != service.spellcheck_enabled
                || old.proxy_url != service.proxy_url
        });
        let url_changed = existing.as_ref().is_some_and(|old| old.url != service.url);
        let created = existing.is_none();
        let was_active = config.active_service_id.as_deref() == Some(service.id.as_str());
        let previous_active = config.active_service_id.clone();

        {
            let config = store.config_mut();
            match existing_index {
                Some(index) => config.services[index] = service.clone(),
                None => config.services.push(service.clone()),
            }
            if created {
                config.active_workspace_id = Some(service.workspace_id.clone());
                config.active_service_id = Some(service.id.clone());
                record_recent(config, &service.id);
            } else if was_active {
                config.active_workspace_id = Some(service.workspace_id.clone());
            }
        }

        store.save().map_err(save_error)?;

        (
            service,
            previous_active,
            was_active,
            requires_reload,
            url_changed,
            created,
        )
    };

    if requires_reload {
        state.webviews.close(&service.id);
    }

    let mut error = None;
    if created || was_active {
        let previous = if created {
            previous_active.as_deref()
        } else {
            None
        };
        evict_for_incoming(&state, &service.id, previous);
        error = state
            .webviews
            .activate(&app, &service, previous, state.webviews.overlay_hidden())
            .err();
    } else if service.notification_policy.is_live() || service.keep_loaded {
        if let Err(load_error) = state.webviews.preload(&app, &service) {
            eprintln!(
                "webdeck: could not preload edited service {}: {load_error}",
                service.name
            );
        }
    }

    let (services, active_workspace, active_service) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.services.clone(),
            config.active_workspace_id.clone(),
            config.active_service_id.clone(),
        )
    };
    if let Some(active_workspace) = active_workspace {
        state.webviews.hibernate_other_workspaces(
            &active_workspace,
            &services,
            active_service.as_deref(),
            HibernateReason::Workspace,
        );
    }

    icons::refresh_after_save(&app, &service, url_changed);
    unread::update_dock_badge(&app);
    rebuild_menu(&app);
    Ok(snapshot(&state, error))
}

#[tauri::command]
pub async fn delete_service(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let (next_active, was_active, now_empty) = {
        let mut store = state.store.lock().unwrap();
        let config = store.config();

        let index = config
            .services
            .iter()
            .position(|service| service.id == id)
            .ok_or_else(|| "That service no longer exists.".to_string())?;
        let was_active = config.active_service_id.as_deref() == Some(id.as_str());
        let active_workspace = config.active_workspace_id.clone();

        let mut next_active = None;
        {
            let config = store.config_mut();
            config.services.remove(index);
            config.ui.recent_service_ids.retain(|recent| recent != &id);

            if was_active {
                let next = active_workspace.as_ref().and_then(|workspace_id| {
                    config
                        .services
                        .iter()
                        .find(|service| &service.workspace_id == workspace_id)
                        .map(|service| service.id.clone())
                });
                config.active_service_id = next.clone();
                next_active = next;
            }
        }

        store.save().map_err(save_error)?;
        (next_active, was_active, store.config().services.is_empty())
    };

    state.webviews.forget(&id);
    state.icons.remove_cache(&id);
    if now_empty {
        state.webviews.close_all();
    }

    let mut error = None;
    if was_active && next_active.is_some() {
        if let Some(service) = active_service(&state) {
            error = state
                .webviews
                .activate(&app, &service, None, state.webviews.overlay_hidden())
                .err();
        }
    }

    unread::update_dock_badge(&app);
    rebuild_menu(&app);
    Ok(snapshot(&state, error))
}

fn find_service(state: &AppState, id: &str) -> Option<Service> {
    let store = state.store.lock().unwrap();
    store
        .config()
        .services
        .iter()
        .find(|service| service.id == id)
        .cloned()
}

fn update_icon_config(
    state: &AppState,
    id: &str,
    mode: IconMode,
    value: String,
) -> Result<Service, String> {
    let mut store = state.store.lock().unwrap();
    let config = store.config_mut();
    let service = config
        .services
        .iter_mut()
        .find(|service| service.id == id)
        .ok_or_else(|| "That service no longer exists.".to_string())?;

    service.icon_mode = mode;
    service.icon_value = value.trim().to_string();
    let updated = service.clone();
    store.save().map_err(save_error)?;
    Ok(updated)
}

#[tauri::command]
pub fn hibernate_service(state: State<'_, AppState>, id: String) -> Result<Snapshot, String> {
    if find_service(&state, &id).is_none() {
        return Err("That service no longer exists.".into());
    }
    state.webviews.hibernate(&id, HibernateReason::Manual);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub async fn wake_service(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let previous = select_service(&state, &id)?;
    let service = active_service(&state).ok_or_else(no_active)?;
    evict_for_incoming(&state, &service.id, previous.as_deref());
    let error = state
        .webviews
        .activate(
            &app,
            &service,
            previous.as_deref(),
            state.webviews.overlay_hidden(),
        )
        .err();
    Ok(snapshot(&state, error))
}

#[tauri::command]
pub fn hibernate_inactive(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let (active, services) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (config.active_service_id.clone(), config.services.clone())
    };
    let media = state.webviews.media_map();
    for id in state.webviews.loaded_ids() {
        if Some(id.as_str()) == active.as_deref() {
            continue;
        }
        let Some(service) = services.iter().find(|service| service.id == id) else {
            continue;
        };
        if service.keep_loaded || media.get(&id).copied().unwrap_or(false) {
            continue;
        }
        state.webviews.hibernate(&id, HibernateReason::Manual);
    }
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn set_global_dnd(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Snapshot, String> {
    set_global_dnd_impl(&app, &state, enabled)?;
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub async fn export_config(app: AppHandle) -> Result<Option<String>, String> {
    let json = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        serde_json::to_string_pretty(store.config())
            .map_err(|error| format!("Could not serialize the configuration: {error}"))?
    };

    let Some(file) = app
        .dialog()
        .file()
        .add_filter("Kestrel configuration", &["json"])
        .set_file_name(format!(
            "kestrel-config-{}.json",
            Local::now().format("%Y-%m-%d")
        ))
        .blocking_save_file()
    else {
        return Ok(None);
    };

    let path = file
        .into_path()
        .map_err(|error| format!("Could not use that file: {error}"))?;
    std::fs::write(&path, json)
        .map_err(|error| format!("Could not write the configuration: {error}"))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn import_config(app: AppHandle) -> Result<Option<String>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .add_filter("Kestrel configuration", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };

    let path = file
        .into_path()
        .map_err(|error| format!("Could not use that file: {error}"))?;
    let metadata =
        std::fs::metadata(&path).map_err(|error| format!("Could not read that file: {error}"))?;
    if metadata.len() > 8 * 1024 * 1024 {
        return Err("That configuration file is larger than 8 MB.".into());
    }

    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("Could not read that file: {error}"))?;
    let config = crate::config::parse_config_json(&raw)?;

    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("Could not locate the app config folder: {error}"))?;
    let backup = config_dir.join(format!(
        "config.pre-import-{}.json",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    let _ = std::fs::copy(config_dir.join("config.json"), backup);

    {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().unwrap();
        *store.config_mut() = config;
        store
            .save()
            .map_err(|error| format!("Could not save the imported configuration: {error}"))?;
    }

    app.restart()
}

#[tauri::command]
pub async fn copy_diagnostics(app: AppHandle) -> Result<String, String> {
    let text = diagnostics_text(&app);
    write_clipboard(&text)?;
    Ok(text)
}

#[tauri::command]
pub fn open_config_folder(app: AppHandle) -> Result<(), String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("Could not locate the app config folder: {error}"))?;
    open_path_in_file_manager(&dir)
        .map_err(|error| format!("Could not open {}: {error}", dir.display()))
}

fn open_path_in_file_manager(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn().map(|_| ())
    }
    #[cfg(windows)]
    {
        Command::new("explorer.exe").arg(path).spawn().map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Opening folders is not supported on this platform yet.",
        ))
    }
}

fn diagnostics_text(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let (settings, services, workspaces) = {
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.settings.clone(),
            config.services.clone(),
            config.workspaces.clone(),
        )
    };
    let governor = crate::governor::status(&state);
    let config_dir = app
        .path()
        .app_config_dir()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "unavailable".into());
    let data_dir = app
        .path()
        .app_data_dir()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "unavailable".into());

    let mut manual = 0;
    let mut periodic = 0;
    let mut live = 0;
    for service in &services {
        match service.notification_policy {
            crate::config::NotificationPolicy::Live => live += 1,
            crate::config::NotificationPolicy::Periodic => periodic += 1,
            crate::config::NotificationPolicy::Manual => manual += 1,
        }
    }

    format!(
        "Kestrel diagnostics\n\
Version: {version}\n\
OS: {os}\n\
Architecture: {arch}\n\
Config: {config_dir}\n\
Data: {data_dir}\n\
Services: {service_count} across {workspace_count} workspace(s)\n\
Policies: manual {manual}, periodic {periodic}, live {live}\n\
Loaded: {loaded}; sleeping: {sleeping}\n\
Memory: {memory:.1}% available ({available_mb} MB of {total_mb} MB), guard {level}\n\
Settings: fullBleed={full_bleed}, launchAtLogin={launch}, globalDnd={global_dnd}, autoHibernate={auto_hibernate}, idleSeconds={idle}, maxLoadedInactive={max_loaded}, memoryGuard={memory_guard}, periodic={periodic_interval}/{periodic_window}, scheduledDnd={scheduled_dnd}, accent={accent}\n\
Generated: {generated}",
        version = app.package_info().version,
        os = platform_os_line(),
        arch = std::env::consts::ARCH,
        config_dir = config_dir,
        data_dir = data_dir,
        service_count = services.len(),
        workspace_count = workspaces.len(),
        manual = manual,
        periodic = periodic,
        live = live,
        loaded = governor.loaded_service_ids.len(),
        sleeping = governor.sleeping_service_ids.len(),
        memory = governor.memory.available_percent,
        available_mb = governor.memory.available_mb,
        total_mb = governor.memory.total_mb,
        level = governor.memory.level,
        full_bleed = settings.full_bleed,
        launch = settings.launch_at_login,
        global_dnd = settings.global_dnd,
        auto_hibernate = settings.auto_hibernate,
        idle = settings.idle_seconds,
        max_loaded = settings.max_loaded_inactive,
        memory_guard = settings.memory_guard_enabled,
        periodic_interval = settings.periodic_interval_seconds,
        periodic_window = settings.periodic_window_seconds,
        scheduled_dnd = settings.dnd_enabled,
        accent = settings.accent_preset,
        generated = Local::now().format("%Y-%m-%d %H:%M:%S"),
    )
}

fn platform_os_line() -> String {
    #[cfg(target_os = "macos")]
    {
        let version = macos_version("-productVersion");
        let build = macos_version("-buildVersion");
        format!("macOS {version} ({build})")
    }
    #[cfg(windows)]
    {
        let output = Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .unwrap_or_default();
        let version = output
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("Windows")
            .to_string();
        format!("Windows ({version})")
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        format!("{}", std::env::consts::OS)
    }
}

#[cfg(target_os = "macos")]
fn macos_version(argument: &str) -> String {
    Command::new("sw_vers")
        .arg(argument)
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

#[tauri::command]
pub fn set_service_muted(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    muted: bool,
) -> Result<Snapshot, String> {
    {
        let mut store = state.store.lock().unwrap();
        let config = store.config_mut();
        let service = config
            .services
            .iter_mut()
            .find(|service| service.id == id)
            .ok_or_else(|| "That service no longer exists.".to_string())?;
        service.muted = muted;
        store.save().map_err(save_error)?;
    }

    unread::update_dock_badge(&app);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub async fn clear_service_data(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let service =
        find_service(&state, &id).ok_or_else(|| "That service no longer exists.".to_string())?;
    state.webviews.clear_data(&app, &service)?;
    unread::update_dock_badge(&app);
    rebuild_menu(&app);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Snapshot, String> {
    settings.idle_minutes_legacy = None;
    settings.accent_preset = sanitize_accent_preset(&settings.accent_preset);
    settings.idle_seconds = settings.idle_seconds.clamp(10, 3600);
    settings.max_loaded_inactive = settings.max_loaded_inactive.min(8);
    settings.periodic_interval_seconds = settings.periodic_interval_seconds.clamp(60, 3600);
    settings.periodic_window_seconds = settings.periodic_window_seconds.clamp(10, 120);
    settings.periodic_jitter_seconds = settings.periodic_jitter_seconds.min(600);
    settings.dnd_start_minutes = settings.dnd_start_minutes.min(1439);
    settings.dnd_end_minutes = settings.dnd_end_minutes.min(1439);

    let current_launch = {
        let store = state.store.lock().unwrap();
        store.config().settings.launch_at_login
    };
    if settings.launch_at_login != current_launch {
        apply_autostart(&app, settings.launch_at_login)?;
    }

    {
        let mut store = state.store.lock().unwrap();
        store.config_mut().settings = settings.clone();
        store.save().map_err(save_error)?;
    }

    let (_, services) = governance(&state);
    let active = {
        let store = state.store.lock().unwrap();
        store.config().active_service_id.clone()
    };
    state
        .webviews
        .enforce_capacity(active.as_deref(), &services, settings.max_loaded_inactive);

    rebuild_menu(&app);
    unread::update_dock_badge(&app);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn set_icon_auto(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let service = update_icon_config(&state, &id, IconMode::Auto, String::new())?;
    state.icons.remove_cache(&id);
    state.icons.schedule(&app, service, false);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn set_icon_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    url: String,
) -> Result<Snapshot, String> {
    let trimmed = url.trim();
    let parsed = Url::parse(trimmed).map_err(|_| "Enter a valid image URL.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Icon URLs must start with http:// or https://.".into());
    }

    let service = update_icon_config(&state, &id, IconMode::Url, trimmed.to_string())?;
    state.icons.remove_cache(&id);
    state.icons.schedule(&app, service, true);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn set_icon_from_bytes(
    state: State<'_, AppState>,
    id: String,
    data: String,
    filename: String,
) -> Result<Snapshot, String> {
    if find_service(&state, &id).is_none() {
        return Err("That service no longer exists.".into());
    }
    let bytes = STANDARD
        .decode(data.as_bytes())
        .map_err(|_| "Could not read the selected image.".to_string())?;

    state.icons.apply_local_bytes(&id, &bytes, &filename)?;
    update_icon_config(&state, &id, IconMode::File, filename)?;
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn refresh_service_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    let service =
        find_service(&state, &id).ok_or_else(|| "That service no longer exists.".to_string())?;
    if service.icon_mode == IconMode::File {
        return Err("Choose the local file again to refresh this icon.".into());
    }

    state.icons.remove_cache(&id);
    state.icons.schedule(&app, service, true);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn reorder_services(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Snapshot, String> {
    {
        let mut store = state.store.lock().unwrap();
        let config = store.config();
        let workspace = config.active_workspace_id.clone();
        let expected = config
            .services
            .iter()
            .filter(|service| {
                workspace
                    .as_ref()
                    .is_none_or(|workspace| &service.workspace_id == workspace)
            })
            .count();

        if ids.len() != expected {
            return Err(
                "The reorder request did not include every service in this workspace.".into(),
            );
        }

        let mut by_id: HashMap<String, Service> = config
            .services
            .iter()
            .filter(|service| {
                workspace
                    .as_ref()
                    .is_none_or(|workspace| &service.workspace_id == workspace)
            })
            .cloned()
            .map(|service| (service.id.clone(), service))
            .collect();

        let mut ordered = Vec::with_capacity(ids.len());
        for id in &ids {
            let service = by_id
                .remove(id)
                .ok_or_else(|| "The reorder request named an unknown service.".to_string())?;
            ordered.push(service);
        }

        if !by_id.is_empty() {
            return Err("The reorder request was missing a service.".into());
        }

        if let Some(workspace) = workspace {
            let mut ordered = ordered.into_iter();
            let mut merged = Vec::with_capacity(config.services.len());
            for service in &config.services {
                if service.workspace_id == workspace {
                    if let Some(next) = ordered.next() {
                        merged.push(next);
                    }
                } else {
                    merged.push(service.clone());
                }
            }
            store.config_mut().services = merged;
        } else {
            store.config_mut().services = ordered;
        }
        store.save().map_err(save_error)?;
    }

    rebuild_menu(&app);
    Ok(snapshot(&state, None))
}

#[tauri::command]
pub fn set_sidebar(state: State<'_, AppState>, width: f64, collapsed: bool) -> Result<(), String> {
    let mut store = state.store.lock().unwrap();
    let width = if width.is_finite() {
        width.clamp(220.0, 360.0)
    } else {
        260.0
    };

    {
        let ui = &mut store.config_mut().ui;
        ui.sidebar_width = width;
        ui.sidebar_collapsed = collapsed;
    }

    store.save().map_err(save_error)
}

#[tauri::command]
pub fn set_bounds(state: State<'_, AppState>, bounds: Bounds) {
    state.webviews.update_bounds(bounds);
}

#[tauri::command]
pub fn set_overlay_hidden(state: State<'_, AppState>, hidden: bool) -> Result<(), String> {
    let active = active_service(&state);
    state.webviews.set_overlay(hidden, active.as_ref());
    Ok(())
}

#[tauri::command]
pub fn get_downloads(state: State<'_, AppState>) -> Vec<DownloadEntry> {
    state.downloads.snapshot()
}

#[tauri::command]
pub fn reveal_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.downloads.reveal(&id)
}

#[tauri::command]
pub fn open_downloads_folder(app: AppHandle) -> Result<(), String> {
    let dir = app
        .path()
        .download_dir()
        .map_err(|error| format!("Could not locate the Downloads folder: {error}"))?;
    open_path_in_file_manager(&dir)
        .map_err(|error| format!("Could not open the Downloads folder: {error}"))
}

/// Enables the native top-edge drag strip used when a full-bleed service fills
/// the window to the top.
#[tauri::command]
pub fn set_drag_strip(app: tauri::AppHandle, active: bool) {
    #[cfg(target_os = "macos")]
    crate::drag_strip::set_visible(&app, active);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, active);
}

/// Starts moving the window from an HTML drag region. `double_click` toggles
/// window zoom instead, matching the system title-bar behavior.
#[tauri::command]
pub fn begin_window_drag(app: tauri::AppHandle, double_click: bool) {
    #[cfg(target_os = "macos")]
    crate::drag_strip::begin_drag(&app, double_click);
    #[cfg(not(target_os = "macos"))]
    {
        let Some(window) = app.get_window(MAIN_WINDOW) else {
            return;
        };
        if double_click {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        } else {
            let _ = window.start_dragging();
        }
    }
}

fn with_active<F>(state: &AppState, action: F) -> Result<(), String>
where
    F: FnOnce(&WebviewManager, &Service) -> Result<(), String>,
{
    let service = active_service(state).ok_or_else(no_active)?;
    action(&state.webviews, &service)
}

#[tauri::command]
pub fn go_back(state: State<'_, AppState>) -> Result<(), String> {
    with_active(&state, |manager, service| manager.back(&service.id))
}

#[tauri::command]
pub fn go_forward(state: State<'_, AppState>) -> Result<(), String> {
    with_active(&state, |manager, service| manager.forward(&service.id))
}

/// Shortcut/tray dispatch helpers used by the Windows keyboard hook.
#[cfg(target_os = "windows")]
pub fn shortcut_back(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(service) = active_service(&state) {
        let _ = state.webviews.back(&service.id);
    }
}

#[cfg(target_os = "windows")]
pub fn shortcut_forward(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(service) = active_service(&state) {
        let _ = state.webviews.forward(&service.id);
    }
}

#[cfg(target_os = "windows")]
pub fn shortcut_home(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(service) = active_service(&state) {
        let _ = state.webviews.home(&service.id, &service.url);
    }
}

fn reload_active_impl(app: &AppHandle, state: &AppState) -> Result<Snapshot, String> {
    let service = active_service(state).ok_or_else(no_active)?;
    if state.webviews.is_crashed(&service.id) {
        state.webviews.activate(
            app,
            &service,
            Some(service.id.as_str()),
            state.webviews.overlay_hidden(),
        )?;
        unread::update_dock_badge(app);
    } else {
        state.webviews.reload(&service.id)?;
    }
    Ok(snapshot(state, None))
}

#[tauri::command]
pub async fn reload_service(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    reload_active_impl(&app, &state)
}

/// Reload the active service from the native menu. A crashed view is
/// recreated instead of sending a reload to a dead WKWebView.
pub fn reload_active(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Err(error) = reload_active_impl(&app, &state) {
            eprintln!("kestrel: could not reload the active service: {error}");
        }
    });
}

#[tauri::command]
pub fn go_home(state: State<'_, AppState>) -> Result<(), String> {
    with_active(&state, |manager, service| {
        manager.home(&service.id, &service.url)
    })
}

#[tauri::command]
pub fn copy_active_url(state: State<'_, AppState>) -> Result<String, String> {
    let service = active_service(&state).ok_or_else(no_active)?;
    let url = state.webviews.url(&service.id).unwrap_or(service.url);
    write_clipboard(&url)?;
    Ok(url)
}

#[tauri::command]
pub fn open_active_external(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let service = active_service(&state).ok_or_else(no_active)?;
    let url = state.webviews.url(&service.id).unwrap_or(service.url);
    crate::webviews::open_in_browser(&app, &url)
}

/// Brings Kestrel forward and activates a service. Used by notification taps.
pub fn focus_service(app: &AppHandle, id: &str) {
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    switch_from_menu(app, id);
}

/// Menu-driven activation: persist, show, then tell the shell to re-render.
/// Activated work runs on a worker thread because WebView2 child creation
/// must not block the UI thread on Windows.
pub fn switch_from_menu(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || switch_from_menu_impl(&app, &id));
}

fn switch_from_menu_impl(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    if let Some(service) = find_service(&state, id) {
        let active_workspace = {
            let store = state.store.lock().unwrap();
            store.config().active_workspace_id.clone()
        };
        if active_workspace.as_deref() != Some(service.workspace_id.as_str()) {
            if let Err(error) = switch_workspace_impl(app, &state, &service.workspace_id) {
                eprintln!("kestrel: could not switch workspace for menu item: {error}");
            }
        }
    }
    let previous = match select_service(&state, id) {
        Ok(previous) => previous,
        Err(error) => {
            let snapshot = snapshot(&state, Some(error));
            let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
            return;
        }
    };

    if let Some(service) = active_service(&state) {
        evict_for_incoming(&state, &service.id, previous.as_deref());
        let error = state
            .webviews
            .activate(
                app,
                &service,
                previous.as_deref(),
                state.webviews.overlay_hidden(),
            )
            .err();
        unread::update_dock_badge(app);
        let snapshot = snapshot(&state, error);
        let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
    } else {
        unread::update_dock_badge(app);
        let snapshot = snapshot(&state, None);
        let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
    }
}

const BACKGROUND_GRACE_SECONDS: u64 = 30;

/// Called from the Tauri window event handler. Background suspension is
/// opt-in; after 30 seconds without focus, every service view is destroyed.
/// Focus restoration wakes only views that were unloaded for that reason, so
/// manually/idle-hibernated services stay asleep.
pub fn handle_window_focus(app: &AppHandle, focused: bool) {
    unread::update_dock_badge(app);
    let state = app.state::<AppState>();
    let epoch = state.focus_epoch.fetch_add(1, Ordering::SeqCst) + 1;

    if focused {
        if let Some(active) = active_service(&state) {
            if state.webviews.wake_background_active(&active.id) {
                let app = app.clone();
                std::thread::spawn(move || {
                    let state = app.state::<AppState>();
                    let Some(service) = active_service(&state) else {
                        return;
                    };
                    let error = state
                        .webviews
                        .activate(&app, &service, None, state.webviews.overlay_hidden())
                        .err();
                    let snapshot = snapshot(&state, error);
                    let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
                });
            }
        }
        return;
    }

    let suspend = {
        let store = state.store.lock().unwrap();
        store.config().settings.suspend_in_background
    };
    if !suspend {
        return;
    }

    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(BACKGROUND_GRACE_SECONDS));

        let state = app.state::<AppState>();
        if state.focus_epoch.load(Ordering::SeqCst) != epoch {
            return;
        }

        let still_enabled = {
            let store = state.store.lock().unwrap();
            store.config().settings.suspend_in_background
        };
        if !still_enabled {
            return;
        }

        if let Some(window) = app.get_window(crate::MAIN_WINDOW) {
            if window.is_focused().unwrap_or(false) {
                return;
            }
        }

        let (services, include_live) = {
            let store = state.store.lock().unwrap();
            let services = store.config().services.clone();
            let include_live = state.governor.memory.lock().unwrap().level != "normal";
            (services, include_live)
        };

        if state
            .webviews
            .hibernate_for_background(&services, include_live)
        {
            let snapshot = snapshot(&state, None);
            let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
        }
    });
}

fn write_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start pbcopy: {error}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|error| format!("Could not copy the URL: {error}"))?;
        }

        let status = child
            .wait()
            .map_err(|error| format!("Could not copy the URL: {error}"))?;
        if !status.success() {
            return Err("The clipboard command failed.".into());
        }

        Ok(())
    }

    #[cfg(windows)]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("clip")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start clip: {error}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|error| format!("Could not copy to the clipboard: {error}"))?;
        }

        let status = child
            .wait()
            .map_err(|error| format!("Could not copy to the clipboard: {error}"))?;
        if !status.success() {
            return Err("The clipboard command failed.".into());
        }

        Ok(())
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = text;
        Err("Clipboard copy is not implemented on this platform yet.".into())
    }
}
