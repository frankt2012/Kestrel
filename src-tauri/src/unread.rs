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

    #[cfg(target_os = "windows")]
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = if !show_badge {
            window.set_overlay_icon(None)
        } else if total > 0 {
            window.set_overlay_icon(Some(count_overlay_icon(total)))
        } else if any_dot {
            window.set_overlay_icon(Some(dot_overlay_icon()))
        } else {
            window.set_overlay_icon(None)
        };
    }

    #[cfg(not(target_os = "windows"))]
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

#[cfg(target_os = "windows")]
fn count_overlay_icon(total: u32) -> tauri::image::Image<'static> {
    let label = if total > 99 {
        "99+".to_string()
    } else {
        total.to_string()
    };
    let width = 32usize;
    let mut pixels = vec![0u8; width * width * 4];
    for y in 0..width {
        for x in 0..width {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            if dx * dx + dy * dy <= 15.5 * 15.5 {
                let index = (y * width + x) * 4;
                pixels[index] = 229;
                pixels[index + 1] = 72;
                pixels[index + 2] = 77;
                pixels[index + 3] = 255;
            }
        }
    }

    let glyphs: Vec<&str> = label.chars().filter_map(glyph).collect();
    let glyph_width = 3usize;
    let char_scale = if glyphs.len() <= 2 { 3usize } else { 2usize };
    let spacing = 1usize;
    let cell = glyph_width * char_scale;
    let text_width = glyphs.len() * cell + glyphs.len().saturating_sub(1) * spacing * char_scale;
    let text_height = 5 * char_scale;
    let start_x = (width - text_width) / 2;
    let start_y = (width - text_height) / 2;
    for (index, glyph) in glyphs.iter().enumerate() {
        let glyph_x = start_x + index * (cell + spacing * char_scale);
        for (row, line) in glyph.lines().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch != '#' {
                    continue;
                }
                for dy in 0..char_scale {
                    for dx in 0..char_scale {
                        let x = glyph_x + col * char_scale + dx;
                        let y = start_y + row * char_scale + dy;
                        let pixel = (y * width + x) * 4;
                        pixels[pixel] = 255;
                        pixels[pixel + 1] = 255;
                        pixels[pixel + 2] = 255;
                        pixels[pixel + 3] = 255;
                    }
                }
            }
        }
    }
    tauri::image::Image::new_owned(pixels, width as u32, width as u32)
}

#[cfg(target_os = "windows")]
fn dot_overlay_icon() -> tauri::image::Image<'static> {
    let width = 32usize;
    let mut pixels = vec![0u8; width * width * 4];
    for y in 0..width {
        for x in 0..width {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let radius = dx * dx + dy * dy;
            let index = (y * width + x) * 4;
            if radius <= 15.5 * 15.5 {
                pixels[index] = 229;
                pixels[index + 1] = 72;
                pixels[index + 2] = 77;
                pixels[index + 3] = 255;
            }
            if radius <= 5.0 * 5.0 {
                pixels[index] = 255;
                pixels[index + 1] = 255;
                pixels[index + 2] = 255;
                pixels[index + 3] = 255;
            }
        }
    }
    tauri::image::Image::new_owned(pixels, width as u32, width as u32)
}

#[cfg(target_os = "windows")]
fn glyph(ch: char) -> Option<&'static str> {
    Some(match ch {
        '0' => "###\n# #\n# #\n# #\n###",
        '1' => " # \n## \n # \n # \n###",
        '2' => "###\n  #\n###\n#  \n###",
        '3' => "###\n  #\n###\n  #\n###",
        '4' => "# #\n# #\n###\n  #\n  #",
        '5' => "###\n#  \n###\n  #\n###",
        '6' => "###\n#  \n###\n# #\n###",
        '7' => "###\n  #\n # \n # \n # ",
        '8' => "###\n# #\n###\n# #\n###",
        '9' => "###\n# #\n###\n  #\n###",
        '+' => "   \n # \n###\n # \n   ",
        _ => return None,
    })
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn set_dot_badge(window: &tauri::Window) {
    let _ = window.set_badge_count(Some(1));
}

#[cfg(target_os = "macos")]
fn set_dot_badge(window: &tauri::Window) {
    let _ = window.set_badge_label(Some("•".to_string()));
}

#[cfg(target_os = "macos")]
fn clear_badge_label(window: &tauri::Window) {
    let _ = window.set_badge_label(None);
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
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
