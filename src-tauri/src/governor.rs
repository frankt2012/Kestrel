use crate::config::Service;
use crate::webviews::HibernateReason;
use crate::{commands, AppState, MAIN_WEBVIEW};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::System;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Normal,
    Warning,
    Critical,
    Emergency,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
            Self::Emergency => "emergency",
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
    pub available_percent: f64,
    pub total_mb: u64,
    pub available_mb: u64,
    pub level: String,
    pub last_action: Option<String>,
    pub last_action_at: Option<u64>,
}

impl Default for MemoryStatus {
    fn default() -> Self {
        Self {
            available_percent: 100.0,
            total_mb: 0,
            available_mb: 0,
            level: "normal".to_string(),
            last_action: None,
            last_action_at: None,
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GovernorStatus {
    pub memory: MemoryStatus,
    pub loaded_service_ids: Vec<String>,
    pub sleeping_service_ids: Vec<String>,
    pub lru_order: Vec<String>,
    pub media_playing: HashMap<String, bool>,
    pub sleeping_reasons: HashMap<String, String>,
    pub periodic_active: Option<String>,
    pub settings: crate::config::Settings,
}

pub struct Governor {
    pub memory: Mutex<MemoryStatus>,
    power_suspended: AtomicBool,
    last_pressure_action: Mutex<Option<Instant>>,
}

impl Default for Governor {
    fn default() -> Self {
        Self {
            memory: Mutex::new(MemoryStatus::default()),
            power_suspended: AtomicBool::new(false),
            last_pressure_action: Mutex::new(None),
        }
    }
}

impl Governor {
    pub fn power_suspended(&self) -> bool {
        self.power_suspended.load(Ordering::SeqCst)
    }

    fn set_power_suspended(&self, suspended: bool) {
        self.power_suspended.store(suspended, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, Debug)]
pub enum PowerEvent {
    WillSleep,
    DidWake,
    ScreensSleep,
    ScreensWake,
    SessionResign,
    SessionActive,
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        loop {
            cycle(&app);
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

fn cycle(app: &AppHandle) {
    persist_last_urls(app);

    let (settings, services, active) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let config = store.config();
        (
            config.settings.clone(),
            config.services.clone(),
            config.active_service_id.clone(),
        )
    };

    let (level, available_percent) = refresh_memory(app);
    let power = {
        let state = app.state::<AppState>();
        state.governor.power_suspended()
    };

    let mut changed = false;
    if !power {
        changed |= memory_actions(
            app,
            level,
            available_percent,
            &settings,
            &services,
            active.as_deref(),
        );
        changed |= idle_actions(app, &settings, &services, active.as_deref());
        changed |= periodic_actions(app, &settings, &services, active.as_deref());
    } else {
        changed |= periodic_actions(app, &settings, &services, active.as_deref());
    }

    if changed {
        let state = app.state::<AppState>();
        let snapshot = commands::snapshot(&state, None);
        let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
    }
}

fn refresh_memory(app: &AppHandle) -> (Level, f64) {
    let mut system = match System::new() {
        Ok(system) => system,
        Err(error) => {
            eprintln!("kestrel: memory information unavailable: {error}");
            return (Level::Normal, 100.0);
        }
    };
    system.refresh_memory();
    let total = system.total_memory();
    let available = system.available_memory();

    let available_percent = if total == 0 {
        100.0
    } else {
        (available as f64 / total as f64) * 100.0
    };

    let level = if available_percent < 4.0 {
        Level::Emergency
    } else if available_percent < 7.0 {
        Level::Critical
    } else if available_percent < 12.0 {
        Level::Warning
    } else {
        Level::Normal
    };

    let state = app.state::<AppState>();
    let mut status = state.governor.memory.lock().unwrap();
    status.available_percent = (available_percent * 10.0).round() / 10.0;
    status.total_mb = total / 1024 / 1024;
    status.available_mb = available / 1024 / 1024;
    status.level = level.as_str().to_string();
    drop(status);

    (level, available_percent)
}

fn memory_actions(
    app: &AppHandle,
    level: Level,
    available_percent: f64,
    settings: &crate::config::Settings,
    services: &[Service],
    active: Option<&str>,
) -> bool {
    if !settings.memory_guard_enabled || level == Level::Normal {
        return false;
    }

    let state = app.state::<AppState>();
    let now = Instant::now();
    {
        let last = state.governor.last_pressure_action.lock().unwrap();
        if last
            .map(|previous| now.duration_since(previous) < Duration::from_secs(60))
            .unwrap_or(false)
        {
            return false;
        }
    }

    let media = state.webviews.media_map();
    let mut hibernated = 0usize;

    match level {
        Level::Warning => {
            for id in state.webviews.lru_order() {
                if Some(id.as_str()) == active {
                    continue;
                }
                let Some(service) = services.iter().find(|service| service.id == id) else {
                    continue;
                };
                if service.keep_loaded
                    || service.notification_policy.is_live()
                    || media.get(&id).copied().unwrap_or(false)
                {
                    continue;
                }
                if state.webviews.hibernate(&id, HibernateReason::Pressure) {
                    hibernated += 1;
                    break;
                }
            }
        }
        Level::Critical => {
            for id in state.webviews.loaded_ids() {
                if Some(id.as_str()) == active {
                    continue;
                }
                let Some(service) = services.iter().find(|service| service.id == id) else {
                    continue;
                };
                if service.keep_loaded
                    || service.notification_policy.is_live()
                    || media.get(&id).copied().unwrap_or(false)
                {
                    continue;
                }
                if state.webviews.hibernate(&id, HibernateReason::Pressure) {
                    hibernated += 1;
                }
            }
        }
        Level::Emergency => {
            for id in state.webviews.loaded_ids() {
                let Some(service) = services.iter().find(|service| service.id == id) else {
                    continue;
                };
                if service.keep_loaded || media.get(&id).copied().unwrap_or(false) {
                    continue;
                }
                if !settings.hibernate_active_under_pressure && Some(id.as_str()) == active {
                    continue;
                }
                if state.webviews.hibernate(&id, HibernateReason::Pressure) {
                    hibernated += 1;
                }
            }
        }
        Level::Normal => {}
    }

    if hibernated == 0 {
        return false;
    }

    *state.governor.last_pressure_action.lock().unwrap() = Some(now);
    {
        let mut status = state.governor.memory.lock().unwrap();
        status.last_action = Some(format!(
            "{}: hibernated {} service{} at {:.1}% available",
            level.as_str(),
            hibernated,
            if hibernated == 1 { "" } else { "s" },
            available_percent
        ));
        status.last_action_at = Some(unix_secs());
    }
    true
}

fn idle_actions(
    app: &AppHandle,
    settings: &crate::config::Settings,
    services: &[Service],
    active: Option<&str>,
) -> bool {
    if !settings.auto_hibernate {
        return false;
    }

    let state = app.state::<AppState>();
    let cutoff = Duration::from_secs(settings.idle_seconds);
    let media = state.webviews.media_map();
    let mut changed = false;

    for id in state.webviews.inactive_ready(cutoff, active) {
        let Some(service) = services.iter().find(|service| service.id == id) else {
            continue;
        };
        if service.notification_policy.is_live()
            || !service.can_hibernate(media.get(&id).copied().unwrap_or(false))
        {
            continue;
        }
        changed |= state.webviews.hibernate(&id, HibernateReason::Idle);
    }
    changed
}

fn periodic_actions(
    app: &AppHandle,
    settings: &crate::config::Settings,
    services: &[Service],
    active: Option<&str>,
) -> bool {
    let state = app.state::<AppState>();
    let power = state.governor.power_suspended();
    let pressure_level = state.governor.memory.lock().unwrap().level.clone();
    let under_pressure = pressure_level != "normal";

    if power || under_pressure {
        return state
            .webviews
            .abort_periodic(active, HibernateReason::Pressure)
            .is_some();
    }

    let mut changed = state.webviews.finish_periodic_if_due(active).is_some();

    if state.webviews.periodic_active().is_some() {
        return changed;
    }

    let now = Instant::now();
    let media = state.webviews.media_map();

    for service in services {
        if Some(service.id.as_str()) == active {
            continue;
        }
        if !service.notification_policy.is_periodic()
            || !service.hibernate_enabled
            || service.keep_loaded
            || media.get(&service.id).copied().unwrap_or(false)
        {
            continue;
        }

        let anchor = state
            .webviews
            .last_periodic_at(&service.id)
            .or_else(|| state.webviews.last_used_at(&service.id));
        let jitter = stable_jitter(&service.id, settings.periodic_jitter_seconds);
        let wait = Duration::from_secs(settings.periodic_interval_seconds.saturating_add(jitter));
        // A service that has never been opened or polled has no anchor; it is
        // due immediately. Recomputing `now` each cycle would otherwise push
        // the first check out forever.
        if let Some(anchor) = anchor {
            if now.duration_since(anchor) < wait {
                continue;
            }
        }

        let window = Duration::from_secs(settings.periodic_window_seconds);
        match state.webviews.start_periodic(app, service, window) {
            Ok(true) => {
                changed = true;
                break;
            }
            Ok(false) => break,
            Err(error) => {
                eprintln!(
                    "webdeck: periodic check could not start for {}: {error}",
                    service.name
                );
            }
        }
    }

    changed
}

fn persist_last_urls(app: &AppHandle) {
    let pending = {
        let state = app.state::<AppState>();
        state.webviews.take_last_urls()
    };
    if pending.is_empty() {
        return;
    }

    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    let mut changed = false;
    for (id, url) in pending {
        if let Some(service) = store
            .config_mut()
            .services
            .iter_mut()
            .find(|service| service.id == id)
        {
            if service.last_url != url {
                service.last_url = url;
                changed = true;
            }
        }
    }
    if changed {
        if let Err(error) = store.save() {
            eprintln!("kestrel: could not persist last URLs: {error}");
        }
    }
}

fn stable_jitter(id: &str, max_seconds: u64) -> u64 {
    if max_seconds == 0 {
        return 0;
    }
    let mut hash: u64 = 5381;
    for byte in id.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(u64::from(*byte));
    }
    hash % max_seconds
}

pub fn status(state: &AppState) -> GovernorStatus {
    let (settings,) = {
        let store = state.store.lock().unwrap();
        (store.config().settings.clone(),)
    };
    GovernorStatus {
        memory: state.governor.memory.lock().unwrap().clone(),
        loaded_service_ids: state.webviews.loaded_ids(),
        sleeping_service_ids: state.webviews.sleeping_ids(),
        lru_order: state.webviews.lru_order(),
        media_playing: state.webviews.media_map(),
        sleeping_reasons: state.webviews.sleeping_reasons(),
        periodic_active: state.webviews.periodic_active(),
        settings,
    }
}

#[tauri::command]
pub fn get_governor_status(state: State<'_, AppState>) -> GovernorStatus {
    status(&state)
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn handle_power_event(app: &AppHandle, event: PowerEvent) {
    let state = app.state::<AppState>();
    let (reason, wake_reasons) = match event {
        PowerEvent::WillSleep => (
            Some((HibernateReason::Sleep, false)),
            vec![HibernateReason::Sleep],
        ),
        PowerEvent::ScreensSleep | PowerEvent::SessionResign => (
            Some((HibernateReason::Lock, true)),
            vec![HibernateReason::Lock],
        ),
        PowerEvent::DidWake => (None, vec![HibernateReason::Sleep, HibernateReason::Lock]),
        PowerEvent::ScreensWake | PowerEvent::SessionActive => (None, vec![HibernateReason::Lock]),
    };

    if let Some((reason, keep_media)) = reason {
        state.governor.set_power_suspended(true);
        if keep_media {
            state.webviews.hibernate_all_but_media(reason);
        } else {
            state.webviews.hibernate_all(reason);
        }
        let snapshot = commands::snapshot(&state, None);
        let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
        return;
    }

    state.governor.set_power_suspended(false);
    let active = commands::active_service(&state);
    if let Some(service) = active {
        if state.webviews.wake_if_reason(&service.id, &wake_reasons) {
            let error = state
                .webviews
                .activate(app, &service, None, state.webviews.overlay_hidden())
                .err();
            let snapshot = commands::snapshot(&state, error);
            let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
        }
    }
}
