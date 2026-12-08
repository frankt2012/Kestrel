use crate::config::Settings;
use crate::webviews::Unread;
use crate::{AppState, MAIN_WINDOW};
use chrono::{Local, Timelike};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

/// Registers the single click handler used by native notifications. The
/// notification payload carries only a service id; no page can call this path.
pub fn install(app: AppHandle) {
    let handle = app.clone();
    if let Err(error) = app.notification().on_action(move |performed| {
        let service_id = performed
            .notification()
            .and_then(|notification| notification.extra().get("serviceId"))
            .and_then(|value| value.as_str())
            .map(str::to_owned);

        let Some(service_id) = service_id else {
            return;
        };

        let app = handle.clone();
        let _ = app.clone().run_on_main_thread(move || {
            crate::commands::focus_service(&app, &service_id);
        });
    }) {
        eprintln!("kestrel: could not register notification click handler: {error}");
    }
}

/// Called by the unread poller only when a visible service's unread state
/// increased. Muted services and the scheduled DND window are suppressed.
pub fn notify_unread(app: &AppHandle, service_id: &str, previous: Unread, current: Unread) {
    if current.count <= previous.count && !(current.dot && !previous.dot) {
        return;
    }

    let (service, settings, active_id) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let config = store.config();
        let Some(service) = config
            .services
            .iter()
            .find(|service| service.id == service_id)
            .cloned()
        else {
            return;
        };
        (
            service,
            config.settings.clone(),
            config.active_service_id.clone(),
        )
    };

    if service.muted || dnd_active(&settings) {
        return;
    }

    // If the user is already looking at this service, a banner is redundant.
    if active_id.as_deref() == Some(service.id.as_str()) {
        if let Some(window) = app.get_window(MAIN_WINDOW) {
            if window.is_focused().unwrap_or(false) {
                return;
            }
        }
    }

    let delta = current.count.saturating_sub(previous.count);
    let body = if current.count > 0 {
        if delta > 1 {
            format!("{delta} new · {} unread", current.count)
        } else {
            format!("{} unread", current.count)
        }
    } else {
        "New activity".to_string()
    };

    if let Err(error) = app
        .notification()
        .builder()
        .title(&service.name)
        .body(body)
        .sound("default")
        .group(&service.id)
        .extra("serviceId", service.id.clone())
        .show()
    {
        eprintln!(
            "webdeck: could not show notification for {}: {error}",
            service.name
        );
    }
}

/// Daily DND in local time. A start after end means an overnight window;
/// equal start/end means all day.
pub fn dnd_active(settings: &Settings) -> bool {
    if settings.global_dnd {
        return true;
    }
    if !settings.dnd_enabled {
        return false;
    }
    let now = Local::now();
    dnd_active_at(settings, now.hour() * 60 + now.minute())
}

fn dnd_active_at(settings: &Settings, minute: u32) -> bool {
    if settings.global_dnd {
        return true;
    }
    if !settings.dnd_enabled {
        return false;
    }
    let start = settings.dnd_start_minutes.min(1439);
    let end = settings.dnd_end_minutes.min(1439);
    let minute = minute.min(1439);

    if start == end {
        true
    } else if start < end {
        minute >= start && minute < end
    } else {
        minute >= start || minute < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(start: u32, end: u32) -> Settings {
        Settings {
            dnd_enabled: true,
            dnd_start_minutes: start,
            dnd_end_minutes: end,
            ..Settings::default()
        }
    }

    #[test]
    fn disabled_dnd_never_blocks() {
        let mut value = settings(0, 0);
        value.dnd_enabled = false;
        assert!(!dnd_active_at(&value, 720));
    }

    #[test]
    fn daytime_window_is_half_open() {
        let value = settings(9 * 60, 17 * 60);
        assert!(!dnd_active_at(&value, 8 * 60 + 59));
        assert!(dnd_active_at(&value, 9 * 60));
        assert!(dnd_active_at(&value, 16 * 60 + 59));
        assert!(!dnd_active_at(&value, 17 * 60));
        assert!(!dnd_active_at(&value, 20 * 60));
    }

    #[test]
    fn overnight_window_wraps_midnight() {
        let value = settings(22 * 60, 7 * 60);
        assert!(dnd_active_at(&value, 23 * 60));
        assert!(dnd_active_at(&value, 0));
        assert!(dnd_active_at(&value, 6 * 60 + 59));
        assert!(!dnd_active_at(&value, 7 * 60));
        assert!(!dnd_active_at(&value, 12 * 60));
    }

    #[test]
    fn equal_bounds_mean_all_day() {
        let value = settings(12 * 60, 12 * 60);
        assert!(dnd_active_at(&value, 0));
        assert!(dnd_active_at(&value, 23 * 60 + 59));
    }
    #[test]
    fn global_dnd_overrides_schedule() {
        let mut value = settings(9 * 60, 17 * 60);
        value.global_dnd = true;
        assert!(dnd_active_at(&value, 0));
        assert!(dnd_active_at(&value, 20 * 60));
    }
}
