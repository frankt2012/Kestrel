use crate::config::Service;
use crate::webviews::Unread;
use crate::{notifications, AppState, MAIN_WEBVIEW, MAIN_WINDOW};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UnreadPayload {
    pub unread: HashMap<String, Unread>,
}

/// Reads the normalized object maintained by UNREAD_OBSERVER_SCRIPT. This keeps
/// remote service pages away from Tauri IPC entirely.
pub fn spawn_poller(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        loop {
            let views = {
                let state = app.state::<AppState>();
                state.webviews.loaded_views()
            };

            for (id, webview) in views {
                let app_callback = app.clone();
                let id_callback = id.clone();
                let _ = webview.eval_with_callback(
                    "({ unread: window.__WEBDECK_UNREAD__ || null, media: window.__WEBDECK_MEDIA_PLAYING__ === true })",
                    move |result| {
                        let Some((unread, media)) = parse_state(&result) else {
                            return;
                        };
                        let state = app_callback.state::<AppState>();
                        state.webviews.set_media_playing(&id_callback, media);

                        let Some(unread) = unread else {
                            return;
                        };
                        let previous = state.webviews.unread_for(&id_callback);
                        if state.webviews.set_unread(&id_callback, unread) {
                            if let Some(previous) = previous {
                                notifications::notify_unread(
                                    &app_callback,
                                    &id_callback,
                                    previous,
                                    unread,
                                );
                            }
                            let payload = UnreadPayload {
                                unread: state.webviews.unread_map(),
                            };
                            update_dock_badge(&app_callback);
                            let _ = app_callback.emit_to(MAIN_WEBVIEW, "unread-changed", payload);
                        }
                    },
                );
            }

            std::thread::sleep(Duration::from_secs(4));
        }
    });
}

fn parse_state(result: &str) -> Option<(Option<Unread>, bool)> {
    let value: Value = serde_json::from_str(result).ok()?;
    let value = match value {
        Value::Null => return None,
        Value::String(inner) => serde_json::from_str(&inner).ok()?,
        other => other,
    };
    let object = value.as_object()?;

    // Current format: { unread: {...} | null, media: bool }
    if object.contains_key("unread") || object.contains_key("media") {
        let media = object
            .get("media")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let unread = object
            .get("unread")
            .and_then(Value::as_object)
            .map(|unread| Unread {
                count: unread
                    .get("count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .min(9999) as u32,
                dot: unread.get("dot").and_then(Value::as_bool).unwrap_or(false),
            });
        return Some((unread, media));
    }

    // Compatibility with a direct unread object.
    Some((
        Some(Unread {
            count: object
                .get("count")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(9999) as u32,
            dot: object.get("dot").and_then(Value::as_bool).unwrap_or(false),
        }),
        false,
    ))
}

/// Total unread count and dot-only activity across non-muted services,
/// including the active service even while the window is focused.
pub fn unread_summary(app: &AppHandle) -> (u32, bool) {
    let services = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        store.config().services.clone()
    };
    let unread = {
        let state = app.state::<AppState>();
        state.webviews.unread_map()
    };
    summarize_unread(&services, &unread)
}

fn summarize_unread(services: &[Service], unread: &HashMap<String, Unread>) -> (u32, bool) {
    let mut total: u32 = 0;
    let mut any_dot = false;
    for service in services {
        if service.muted {
            continue;
        }
        if let Some(state) = unread.get(&service.id) {
            total = total.saturating_add(state.count);
            any_dot |= state.dot && service.show_dot_badge;
        }
    }
    (total, any_dot)
}

/// Aggregates non-muted services onto the macOS Dock icon. Dot-only activity
/// uses a bullet label; explicit counts use the numeric badge.
pub fn update_dock_badge(app: &AppHandle) {
    let (total, any_dot) = unread_summary(app);
    let show_badge = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        store.config().settings.show_dock_badge
    };

    if let Some(window) = app.get_window(MAIN_WINDOW) {
        if !show_badge {
            let _ = window.set_badge_count(None);
            clear_badge_label(&window);
        } else if total > 0 {
            clear_badge_label(&window);
            let _ = window.set_badge_count(Some(total as i64));
        } else if any_dot {
            let _ = window.set_badge_count(None);
            set_dot_badge(&window);
        } else {
            let _ = window.set_badge_count(None);
            clear_badge_label(&window);
        }
    }

    crate::tray::refresh(app);
}

#[cfg(target_os = "macos")]
fn set_dot_badge(window: &tauri::Window) {
    let _ = window.set_badge_label(Some("•".to_string()));
}

#[cfg(not(target_os = "macos"))]
fn set_dot_badge(window: &tauri::Window) {
    let _ = window.set_badge_count(Some(1));
}

#[cfg(target_os = "macos")]
fn clear_badge_label(window: &tauri::Window) {
    let _ = window.set_badge_label(None);
}

#[cfg(not(target_os = "macos"))]
fn clear_badge_label(_window: &tauri::Window) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(id: &str) -> Service {
        Service {
            id: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn unread_summary_includes_active_and_aggregates_counts() {
        let mut gmail = service("gmail");
        gmail.show_dot_badge = false;
        let mut discord = service("discord");
        discord.show_dot_badge = true;
        let services = vec![gmail, discord];
        let unread = HashMap::from([
            (
                "gmail".to_string(),
                Unread {
                    count: 2,
                    dot: false,
                },
            ),
            (
                "discord".to_string(),
                Unread {
                    count: 0,
                    dot: true,
                },
            ),
        ]);

        assert_eq!(summarize_unread(&services, &unread), (2, true));
    }

    #[test]
    fn unread_summary_excludes_muted_services_from_count_and_dot() {
        let mut muted = service("muted");
        muted.muted = true;
        muted.show_dot_badge = true;
        let services = vec![muted];
        let unread = HashMap::from([(
            "muted".to_string(),
            Unread {
                count: 5,
                dot: true,
            },
        )]);

        assert_eq!(summarize_unread(&services, &unread), (0, false));
    }

    #[test]
    fn unread_summary_honors_per_service_dot_badge_setting() {
        let mut discord = service("discord");
        discord.show_dot_badge = false;
        let services = vec![discord];
        let unread = HashMap::from([(
            "discord".to_string(),
            Unread {
                count: 0,
                dot: true,
            },
        )]);

        assert_eq!(summarize_unread(&services, &unread), (0, false));
    }

    #[test]
    fn unread_summary_clears_when_everything_is_read() {
        let services = vec![service("gmail")];
        let unread = HashMap::from([(
            "gmail".to_string(),
            Unread {
                count: 0,
                dot: false,
            },
        )]);

        assert_eq!(summarize_unread(&services, &unread), (0, false));
    }
}
