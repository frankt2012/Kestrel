use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;
use uuid::Uuid;

pub const CONFIG_VERSION: u32 = 5;

fn default_true() -> bool {
    true
}

fn default_accent_preset() -> String {
    "blue".to_string()
}

/// Preset ids understood by the shell. Keep this list in sync with
/// `ACCENT_PRESETS` in `src/main.ts`.
pub fn sanitize_accent_preset(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "sky" | "blue" | "teal" | "mint" | "green" | "amber" | "rose" | "violet" => value,
        _ => "blue".to_string(),
    }
}

fn default_zoom() -> f64 {
    1.0
}

/// Safari's public macOS user agent. WKWebView's stock agent omits the
/// `Version/... Safari/...` tokens, which several sites use to detect an
/// embedded browser.
#[cfg(not(target_os = "windows"))]
pub const UA_SAFARI: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";

/// A current desktop Chrome agent on macOS. This is the most reliable preset
/// for WhatsApp Web and Google Messages.
#[cfg(not(target_os = "windows"))]
pub const UA_CHROME: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

/// A current desktop Chrome agent on Windows. WebView2's stock agent includes
/// `Edg/...`, which some sites treat as an embedded browser; the Chrome preset
/// keeps Chromium's engine while presenting a plain desktop Chrome identity.
#[cfg(target_os = "windows")]
pub const UA_CHROME_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

const MAX_NAME_CHARS: usize = 64;
const MAX_UA_CHARS: usize = 1024;
const MAX_URL_CHARS: usize = 2048;
const MAX_BADGE_SELECTOR_CHARS: usize = 200;
const MAX_BADGE_SCRIPT_CHARS: usize = 4000;
const MAX_CUSTOM_CSS_CHARS: usize = 32_000;
const MAX_CUSTOM_JS_CHARS: usize = 64_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UaPreset {
    /// Use WKWebView's stock User-Agent (no override).
    #[default]
    Default,
    /// Replace it with a Safari macOS agent.
    Safari,
    /// Replace it with a Chrome macOS agent.
    Chrome,
    /// Replace it with a user-supplied agent.
    Custom,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IconMode {
    /// Fetch `<origin>/favicon.ico` automatically.
    #[default]
    Auto,
    /// Download a user-supplied image URL.
    Url,
    /// A local PNG/SVG/ICNS selected through the shell.
    File,
}

/// How a service is allowed to check for notifications while it is inactive.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NotificationPolicy {
    /// Keep the webview loaded and let WebKit run it while hidden.
    Live,
    /// Hibernate, then wake for a short poll window on an interval.
    Periodic,
    /// Hibernate until the user clicks it. No checks while asleep.
    #[default]
    Manual,
}

impl NotificationPolicy {
    pub fn is_live(self) -> bool {
        self == Self::Live
    }

    pub fn is_periodic(self) -> bool {
        self == Self::Periodic
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Periodic => "periodic",
            Self::Manual => "manual",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub ua_preset: UaPreset,
    #[serde(default)]
    pub custom_user_agent: String,
    /// Stable WKWebsiteDataStore identifier. Kept per service so cookies and
    /// local storage are isolated, and so logins survive restarts.
    #[serde(default)]
    pub profile_id: String,
    /// Mute excludes a service from the aggregated Dock badge. It is also the
    /// hook for native notification muting in a later stage.
    #[serde(default)]
    pub muted: bool,
    /// Show a dot when a title reports dot-only unread activity. Off by default
    /// except for new Discord services, where it is enabled automatically;
    /// some other services leave a dot in the title indefinitely.
    #[serde(default)]
    pub show_dot_badge: bool,
    #[serde(default)]
    pub icon_mode: IconMode,
    /// Image URL or original filename, depending on `icon_mode`.
    #[serde(default)]
    pub icon_value: String,
    /// Allow automatic (idle/LRU/background) hibernation.
    #[serde(default = "default_true")]
    pub hibernate_enabled: bool,
    /// Strong pin: never auto-hibernate except under critical memory pressure.
    #[serde(default)]
    pub keep_loaded: bool,
    /// Last successful top-level URL, used when waking.
    #[serde(default)]
    pub last_url: String,
    /// Workspace this service belongs to.
    #[serde(default)]
    pub workspace_id: String,
    /// Notification/wake behavior while this service is inactive.
    #[serde(default)]
    pub notification_policy: NotificationPolicy,
    /// Hide the shell's navigation/address bar while this service is active.
    #[serde(default)]
    pub hide_toolbar: bool,
    /// Open top-level links outside the service origin in the default browser.
    #[serde(default = "default_true")]
    pub open_links_externally: bool,
    /// Optional CSS selector for a page element that carries unread state.
    #[serde(default)]
    pub badge_selector: String,
    /// Optional page-context script returning `{count, dot}` for sites whose
    /// title does not carry unread state.
    #[serde(default)]
    pub badge_script: String,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default)]
    pub custom_css_enabled: bool,
    #[serde(default)]
    pub custom_js: String,
    #[serde(default)]
    pub custom_js_enabled: bool,
    #[serde(default = "default_zoom")]
    pub zoom_level: f64,
    #[serde(default = "default_true")]
    pub spellcheck_enabled: bool,
    /// Stored for documentation/future native proxy support; WKWebView uses
    /// the system proxy in this build.
    #[serde(default)]
    pub proxy_url: String,
}

impl Service {
    pub fn webview_label(&self) -> String {
        format!("svc-{}", self.id)
    }

    /// The User-Agent passed to wry, or `None` to leave WKWebView's default.
    pub fn resolved_user_agent(&self) -> Option<String> {
        match self.ua_preset {
            UaPreset::Default => None,
            #[cfg(target_os = "windows")]
            UaPreset::Safari | UaPreset::Chrome => Some(UA_CHROME_WINDOWS.to_string()),
            #[cfg(not(target_os = "windows"))]
            UaPreset::Safari => Some(UA_SAFARI.to_string()),
            #[cfg(not(target_os = "windows"))]
            UaPreset::Chrome => Some(UA_CHROME.to_string()),
            UaPreset::Custom => {
                let agent = sanitize_user_agent(&self.custom_user_agent);
                if agent.is_empty() {
                    None
                } else {
                    Some(agent)
                }
            }
        }
    }

    /// 16-byte profile identifier for WKWebsiteDataStore on macOS 14+.
    pub fn profile_identifier(&self) -> Option<[u8; 16]> {
        Uuid::parse_str(&self.profile_id)
            .ok()
            .map(|uuid| *uuid.as_bytes())
    }

    /// Prefer the last successful URL, but only if it is a safe web URL.
    pub fn wake_url(&self) -> &str {
        if let Ok(parsed) = Url::parse(&self.last_url) {
            if matches!(parsed.scheme(), "http" | "https")
                && parsed.host_str().map(str::is_empty) == Some(false)
            {
                return self.last_url.as_str();
            }
        }
        self.url.as_str()
    }

    /// Active services are always allowed to run; this only answers whether
    /// background/idle eviction is allowed for an inactive service.
    pub fn can_hibernate(&self, media_playing: bool) -> bool {
        self.hibernate_enabled && !self.keep_loaded && !media_playing
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct UiState {
    pub sidebar_width: f64,
    pub sidebar_collapsed: bool,
    /// Most-recently activated services, newest first. Used by Quick Switch.
    pub recent_service_ids: Vec<String>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            sidebar_width: 260.0,
            sidebar_collapsed: true,
            recent_service_ids: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Hibernate services that have not been active for `idle_seconds`.
    pub auto_hibernate: bool,
    /// Idle timeout in seconds. Presets: 10, 30, 60, 300, 600, 1800, 3600.
    pub idle_seconds: u64,
    /// Migration shim for the Stage 2 key. Never serialized after normalize.
    #[serde(
        default,
        rename = "idleMinutes",
        skip_serializing_if = "Option::is_none"
    )]
    pub idle_minutes_legacy: Option<u32>,
    /// Hide the shell top bar and let the service view fill the title-bar area.
    pub full_bleed: bool,
    /// Mark non-active services asleep at launch (they are not preloaded).
    pub hibernate_on_startup: bool,
    /// Unload services after the app has been in the background.
    pub suspend_in_background: bool,
    /// Aggregate unread counts onto the macOS Dock icon.
    pub show_dock_badge: bool,
    /// Register Kestrel as a login item.
    pub launch_at_login: bool,
    /// Suppress native notifications until explicitly turned off.
    pub global_dnd: bool,
    /// Accent preset id; applied by the shell to its CSS variables.
    #[serde(default = "default_accent_preset")]
    pub accent_preset: String,
    /// Maximum inactive webviews kept alongside the active one.
    pub max_loaded_inactive: u32,
    pub memory_guard_enabled: bool,
    /// Allow the memory guard to hibernate the active service at <4% free.
    pub hibernate_active_under_pressure: bool,
    /// Periodic policy: how often a sleeping service is checked.
    pub periodic_interval_seconds: u64,
    /// Periodic policy: how long the temporary poll view stays alive.
    pub periodic_window_seconds: u64,
    /// Random-ish per-service staggering for periodic checks.
    pub periodic_jitter_seconds: u64,
    /// Suppress native notifications during the daily DND window.
    pub dnd_enabled: bool,
    /// Minutes since local midnight; 1320 = 22:00.
    pub dnd_start_minutes: u32,
    /// Minutes since local midnight; 420 = 07:00. May be earlier than start
    /// for an overnight window.
    pub dnd_end_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_hibernate: true,
            idle_seconds: 1800,
            idle_minutes_legacy: None,
            hibernate_on_startup: true,
            full_bleed: false,
            suspend_in_background: false,
            show_dock_badge: true,
            launch_at_login: false,
            global_dnd: false,
            accent_preset: default_accent_preset(),
            max_loaded_inactive: 2,
            memory_guard_enabled: true,
            hibernate_active_under_pressure: false,
            periodic_interval_seconds: 600,
            periodic_window_seconds: 45,
            periodic_jitter_seconds: 120,
            dnd_enabled: false,
            dnd_start_minutes: 1320,
            dnd_end_minutes: 420,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}

impl Workspace {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
        }
    }
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: "Main".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: u32,
    pub services: Vec<Service>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: Option<String>,
    pub active_service_id: Option<String>,
    pub ui: UiState,
    pub settings: Settings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            services: Vec::new(),
            workspaces: Vec::new(),
            active_workspace_id: None,
            active_service_id: None,
            ui: UiState::default(),
            settings: Settings::default(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInput {
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub ua_preset: UaPreset,
    #[serde(default)]
    pub custom_user_agent: String,
    #[serde(default = "default_true")]
    pub hibernate_enabled: bool,
    #[serde(default)]
    pub keep_loaded: bool,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub notification_policy: NotificationPolicy,
    #[serde(default)]
    pub hide_toolbar: bool,
    #[serde(default = "default_true")]
    pub open_links_externally: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub show_dot_badge: bool,
    #[serde(default)]
    pub badge_selector: String,
    #[serde(default)]
    pub badge_script: String,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default)]
    pub custom_css_enabled: bool,
    #[serde(default)]
    pub custom_js: String,
    #[serde(default)]
    pub custom_js_enabled: bool,
    #[serde(default = "default_zoom")]
    pub zoom_level: f64,
    #[serde(default = "default_true")]
    pub spellcheck_enabled: bool,
    #[serde(default)]
    pub proxy_url: String,
}

pub struct ConfigStore {
    path: PathBuf,
    config: Config,
}

/// Parses a user-selected export/import file. Requires the top-level shape of
/// a Kestrel config, repairs legacy fields, and validates service URLs.
pub fn parse_config_json(raw: &str) -> Result<Config, String> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| format!("That file is not valid JSON: {error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "That file does not contain a Kestrel configuration.".to_string())?;
    if !object
        .get("services")
        .is_some_and(serde_json::Value::is_array)
        || !object
            .get("settings")
            .is_some_and(serde_json::Value::is_object)
    {
        return Err("That file does not look like a Kestrel configuration.".into());
    }

    let mut config: Config = serde_json::from_value(value)
        .map_err(|error| format!("That file is not a valid Kestrel configuration: {error}"))?;
    normalize(&mut config);

    for service in &config.services {
        normalize_url(&service.url)
            .map_err(|error| format!("Service “{}” has an invalid URL: {error}", service.name))?;
    }

    Ok(config)
}

impl ConfigStore {
    /// Loads `config.json` from `dir`, creating it when missing. A malformed
    /// file is moved aside rather than crashing the app.
    pub fn load(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let path = dir.join("config.json");

        let mut config = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<Config>(&raw) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("kestrel: could not parse config.json: {error}");
                    let backup =
                        path.with_file_name(format!("config.corrupt-{}.json", unix_secs()));
                    let _ = fs::rename(&path, backup);
                    Config::default()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Config::default(),
            Err(error) => return Err(error),
        };

        normalize(&mut config);

        let store = Self { path, config };
        // Persist the normalized form (and create the file on first run).
        store.save()?;
        Ok(store)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }

    pub fn save(&self) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(&self.config)
            .map_err(|error| io::Error::other(error.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        self.maybe_roll_backup();
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Keeps the last few structural states in `backups/`. Active-service
    /// switches and sidebar layout tweaks do not create noisy snapshots.
    fn maybe_roll_backup(&self) {
        let Some(dir) = self.path.parent() else {
            return;
        };
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return;
        };
        let Ok(existing) = serde_json::from_str::<Config>(&raw) else {
            return;
        };
        let backup_dir = dir.join("backups");
        if let Ok(entries) = fs::read_dir(&backup_dir) {
            let mut names: Vec<String> = entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| is_backup_name(name))
                .collect();
            names.sort();
            if let Some(latest) = names.last() {
                if let Ok(contents) = fs::read_to_string(backup_dir.join(latest)) {
                    if let Ok(config) = serde_json::from_str::<Config>(&contents) {
                        if backup_signature(&config) == backup_signature(&existing) {
                            return;
                        }
                    }
                }
            }
        }

        if fs::create_dir_all(&backup_dir).is_err() {
            return;
        }
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut sequence = 1u32;
        let name = loop {
            let candidate = format!("config-{stamp}-{sequence:02}.json");
            if !backup_dir.join(&candidate).exists() {
                break candidate;
            }
            sequence += 1;
        };
        if fs::write(backup_dir.join(name), raw.as_bytes()).is_err() {
            return;
        }

        let mut backups: Vec<PathBuf> = fs::read_dir(&backup_dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_backup_name)
            })
            .collect();
        backups.sort();
        let keep = 5usize;
        if backups.len() > keep {
            for path in &backups[..backups.len() - keep] {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn is_backup_name(name: &str) -> bool {
    name.starts_with("config-") && name.ends_with(".json")
}

fn backup_signature(config: &Config) -> String {
    #[derive(Serialize)]
    struct Structural<'a> {
        version: u32,
        services: &'a [Service],
        workspaces: &'a [Workspace],
        settings: &'a Settings,
    }
    serde_json::to_string(&Structural {
        version: config.version,
        services: &config.services,
        workspaces: &config.workspaces,
        settings: &config.settings,
    })
    .unwrap_or_default()
}

/// Validates and normalizes a service submitted from the UI.
pub fn validate_service(
    input: &ServiceInput,
    existing: Option<&Service>,
) -> Result<Service, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Give the service a name.".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Names are limited to {MAX_NAME_CHARS} characters."));
    }

    let url = normalize_url(&input.url)?;
    let custom_user_agent = sanitize_user_agent(&input.custom_user_agent);

    let last_url = existing
        .filter(|old| old.url == url)
        .map(|old| old.last_url.clone())
        .unwrap_or_default();

    if input.ua_preset == UaPreset::Custom && custom_user_agent.is_empty() {
        return Err("Paste a custom User-Agent or pick a preset.".into());
    }
    if custom_user_agent.chars().count() > MAX_UA_CHARS {
        return Err(format!(
            "User-Agent strings are limited to {MAX_UA_CHARS} characters."
        ));
    }

    let profile_id = existing
        .map(|service| service.profile_id.clone())
        .filter(|profile| Uuid::parse_str(profile).is_ok())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let show_dot_badge = input.show_dot_badge || (existing.is_none() && is_discord_url(&url));

    Ok(Service {
        id: existing
            .map(|service| service.id.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        name: name.to_string(),
        url,
        ua_preset: input.ua_preset,
        custom_user_agent,
        profile_id,
        muted: input.muted,
        workspace_id: input.workspace_id.clone(),
        show_dot_badge,
        icon_mode: existing
            .map(|service| service.icon_mode)
            .unwrap_or_default(),
        icon_value: existing
            .map(|service| service.icon_value.clone())
            .unwrap_or_default(),
        hibernate_enabled: input.hibernate_enabled,
        keep_loaded: input.keep_loaded,
        last_url,
        notification_policy: input.notification_policy,
        hide_toolbar: input.hide_toolbar,
        open_links_externally: input.open_links_externally,
        badge_selector: input
            .badge_selector
            .trim()
            .chars()
            .take(MAX_BADGE_SELECTOR_CHARS)
            .collect(),
        badge_script: input
            .badge_script
            .trim()
            .chars()
            .take(MAX_BADGE_SCRIPT_CHARS)
            .collect(),
        custom_css: input
            .custom_css
            .chars()
            .take(MAX_CUSTOM_CSS_CHARS)
            .collect(),
        custom_css_enabled: input.custom_css_enabled,
        custom_js: input.custom_js.chars().take(MAX_CUSTOM_JS_CHARS).collect(),
        custom_js_enabled: input.custom_js_enabled,
        zoom_level: if input.zoom_level.is_finite() {
            input.zoom_level.clamp(0.5, 2.0)
        } else {
            1.0
        },
        spellcheck_enabled: input.spellcheck_enabled,
        proxy_url: input.proxy_url.trim().chars().take(512).collect(),
    })
}

pub fn normalize_url(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Enter the service URL.".into());
    }
    if raw.chars().count() > MAX_URL_CHARS {
        return Err("That URL is too long.".into());
    }

    let candidate = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };

    let parsed = Url::parse(&candidate)
        .map_err(|_| "That doesn't look like a valid URL. Try https://example.com.".to_string())?;

    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("Only http:// and https:// URLs are supported.".into()),
    }

    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err("That URL is missing a host.".into());
    }

    Ok(parsed.to_string())
}

pub fn sanitize_user_agent(raw: &str) -> String {
    raw.chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

fn is_discord_url(raw: &str) -> bool {
    Url::parse(raw)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|host| {
            host == "discord.com"
                || host.ends_with(".discord.com")
                || host == "discordapp.com"
                || host.ends_with(".discordapp.com")
        })
}

fn normalize(config: &mut Config) {
    let previous_version = config.version;
    config.version = CONFIG_VERSION;

    if !config.ui.sidebar_width.is_finite() {
        config.ui.sidebar_width = 260.0;
    }
    config.ui.sidebar_width = config.ui.sidebar_width.clamp(220.0, 360.0);

    if let Some(minutes) = config.settings.idle_minutes_legacy.take() {
        if config.settings.idle_seconds == Settings::default().idle_seconds {
            config.settings.idle_seconds = (minutes as u64).saturating_mul(60);
        }
    }
    config.settings.accent_preset = sanitize_accent_preset(&config.settings.accent_preset);
    config.settings.idle_seconds = config.settings.idle_seconds.clamp(10, 3600);
    config.settings.max_loaded_inactive = config.settings.max_loaded_inactive.min(8);
    config.settings.periodic_interval_seconds =
        config.settings.periodic_interval_seconds.clamp(60, 3600);
    config.settings.periodic_window_seconds =
        config.settings.periodic_window_seconds.clamp(10, 120);
    config.settings.periodic_jitter_seconds = config.settings.periodic_jitter_seconds.min(600);
    config.settings.dnd_start_minutes = config.settings.dnd_start_minutes.min(1439);
    config.settings.dnd_end_minutes = config.settings.dnd_end_minutes.min(1439);

    if config.workspaces.is_empty() {
        config.workspaces.push(Workspace::new("Main"));
    }
    let mut workspace_ids = HashSet::new();
    config.workspaces.retain(|workspace| {
        if workspace.id.is_empty() || !workspace_ids.insert(workspace.id.clone()) {
            return false;
        }
        true
    });
    if config.workspaces.is_empty() {
        config.workspaces.push(Workspace::new("Main"));
    }
    let default_workspace = config.workspaces[0].id.clone();
    for workspace in &mut config.workspaces {
        workspace.name = workspace.name.trim().to_string();
        if workspace.name.is_empty() {
            workspace.name = "Workspace".to_string();
        }
        if workspace.name.chars().count() > MAX_NAME_CHARS {
            workspace.name = workspace.name.chars().take(MAX_NAME_CHARS).collect();
        }
    }

    let mut seen = HashSet::new();
    for service in &mut config.services {
        if Uuid::parse_str(&service.id).is_err() || !seen.insert(service.id.clone()) {
            service.id = Uuid::new_v4().to_string();
            seen.insert(service.id.clone());
        }

        if Uuid::parse_str(&service.profile_id).is_err() {
            service.profile_id = Uuid::new_v4().to_string();
        }

        // Discord commonly reports dot-only unread state in its title. Turn
        // the dot badge on once when upgrading older configs so its Dock/tray
        // indicator works out of the box; users can still disable it per service.
        if previous_version < 5 && is_discord_url(&service.url) {
            service.show_dot_badge = true;
        }

        service.name = service.name.trim().to_string();
        if service.name.is_empty() {
            service.name = "Service".to_string();
        }
        if service.name.chars().count() > MAX_NAME_CHARS {
            service.name = service.name.chars().take(MAX_NAME_CHARS).collect();
        }

        service.url = service.url.trim().to_string();
        if service.url.is_empty() {
            // Leave it empty; activation will surface a clear error rather
            // than silently guessing a URL.
            service.url.clear();
        }

        service.custom_user_agent = sanitize_user_agent(&service.custom_user_agent);
        service.icon_value = service.icon_value.trim().to_string();
        if service.icon_mode == IconMode::Url && service.icon_value.is_empty() {
            service.icon_mode = IconMode::Auto;
        }
        service.last_url = service.last_url.trim().to_string();
        if let Ok(parsed) = Url::parse(&service.last_url) {
            if !matches!(parsed.scheme(), "http" | "https")
                || parsed.host_str().map(str::is_empty).unwrap_or(true)
            {
                service.last_url.clear();
            }
        } else {
            service.last_url.clear();
        }

        if !config
            .workspaces
            .iter()
            .any(|workspace| workspace.id == service.workspace_id)
        {
            service.workspace_id = default_workspace.clone();
        }

        service.badge_selector = service
            .badge_selector
            .trim()
            .chars()
            .take(MAX_BADGE_SELECTOR_CHARS)
            .collect();
        service.badge_script = service
            .badge_script
            .trim()
            .chars()
            .take(MAX_BADGE_SCRIPT_CHARS)
            .collect();
        service.custom_css = service
            .custom_css
            .chars()
            .take(MAX_CUSTOM_CSS_CHARS)
            .collect();
        service.custom_js = service
            .custom_js
            .chars()
            .take(MAX_CUSTOM_JS_CHARS)
            .collect();
        if !service.zoom_level.is_finite() {
            service.zoom_level = 1.0;
        }
        service.zoom_level = service.zoom_level.clamp(0.5, 2.0);
        service.proxy_url = service.proxy_url.trim().chars().take(512).collect();
    }

    let valid_ids: HashSet<String> = config
        .services
        .iter()
        .map(|service| service.id.clone())
        .collect();
    config
        .ui
        .recent_service_ids
        .retain(|id| valid_ids.contains(id));
    let mut recent_seen = HashSet::new();
    config
        .ui
        .recent_service_ids
        .retain(|id| recent_seen.insert(id.clone()));
    config.ui.recent_service_ids.truncate(12);

    let active_workspace = config
        .active_workspace_id
        .clone()
        .filter(|id| {
            config
                .workspaces
                .iter()
                .any(|workspace| &workspace.id == id)
        })
        .unwrap_or_else(|| config.workspaces[0].id.clone());
    config.active_workspace_id = Some(active_workspace.clone());

    let active_service = config
        .active_service_id
        .clone()
        .filter(|id| {
            config
                .services
                .iter()
                .any(|service| &service.id == id && service.workspace_id == active_workspace)
        })
        .or_else(|| {
            config
                .services
                .iter()
                .find(|service| service.workspace_id == active_workspace)
                .map(|service| service.id.clone())
        });
    config.active_service_id = active_service;
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn migrates_v3_services_into_a_default_workspace() {
        let raw = r#"{
          "version": 3,
          "services": [
            { "id": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b11", "name": "Gmail",
              "profileId": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b12",
              "url": "https://mail.google.com/" }
          ],
          "activeServiceId": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b11"
        }"#;
        let mut config: Config = serde_json::from_str(raw).expect("v3 config should deserialize");
        normalize(&mut config);

        assert_eq!(config.version, CONFIG_VERSION);
        assert_eq!(config.workspaces.len(), 1);
        let workspace = &config.workspaces[0];
        assert_eq!(
            config.active_workspace_id.as_deref(),
            Some(workspace.id.as_str())
        );
        assert_eq!(config.services[0].workspace_id, workspace.id);
        assert_eq!(
            config.active_service_id.as_deref(),
            Some(config.services[0].id.as_str())
        );
    }

    #[test]
    fn enables_dot_badge_for_existing_discord_services_on_upgrade() {
        let raw = r#"{
          "version": 4,
          "workspaces": [
            { "id": "11111111-1111-4111-8111-111111111111", "name": "Main" }
          ],
          "activeWorkspaceId": "11111111-1111-4111-8111-111111111111",
          "services": [
            { "id": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b11", "name": "Discord",
              "profileId": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b12",
              "url": "https://discord.com/app",
              "workspaceId": "11111111-1111-4111-8111-111111111111" },
            { "id": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b21", "name": "Gmail",
              "profileId": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b22",
              "url": "https://mail.google.com/",
              "workspaceId": "11111111-1111-4111-8111-111111111111" }
          ]
        }"#;
        let mut config: Config = serde_json::from_str(raw).expect("v4 config should deserialize");
        normalize(&mut config);

        assert_eq!(config.version, CONFIG_VERSION);
        assert!(config.services[0].show_dot_badge);
        assert!(!config.services[1].show_dot_badge);
    }

    #[test]
    fn asks_for_a_workspace_service_when_the_active_one_is_elsewhere() {
        let raw = r#"{
          "version": 4,
          "workspaces": [
            { "id": "11111111-1111-4111-8111-111111111111", "name": "Work" },
            { "id": "22222222-2222-4222-8222-222222222222", "name": "Personal" }
          ],
          "activeWorkspaceId": "11111111-1111-4111-8111-111111111111",
          "services": [
            { "id": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b11", "name": "Mail",
              "profileId": "8ae4c2a0-1f0a-4a9e-9d1d-3c0f5a5e1b12",
              "url": "https://mail.google.com/",
              "workspaceId": "22222222-2222-4222-8222-222222222222" }
          ]
        }"#;
        let mut config: Config = serde_json::from_str(raw).expect("config should deserialize");
        normalize(&mut config);

        assert_eq!(
            config.active_workspace_id.as_deref(),
            Some("11111111-1111-4111-8111-111111111111")
        );
        assert!(config.active_service_id.is_none());
    }
    #[test]
    fn accent_defaults_to_macos_blue() {
        assert_eq!(Settings::default().accent_preset, "blue");
        assert_eq!(sanitize_accent_preset("not-a-preset"), "blue");
        assert_eq!(sanitize_accent_preset("sky"), "sky");
    }

    #[test]
    fn rolling_backups_skip_layout_only_saves_and_keep_five() {
        let dir = std::env::temp_dir().join(format!("kestrel-backup-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp config dir");
        let mut config = Config::default();
        normalize(&mut config);
        fs::write(
            dir.join("config.json"),
            serde_json::to_vec_pretty(&config).expect("serialize config"),
        )
        .expect("seed config");

        let mut store = ConfigStore::load(dir.clone()).expect("load config");
        let backups = |dir: &Path| -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(dir.join("backups"))
                .map(|entries| {
                    entries
                        .filter_map(|entry| entry.ok())
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .filter(|name| is_backup_name(name))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        };

        // Layout-only saves should not churn the backup set.
        store.config_mut().active_service_id = None;
        store.save().expect("save active service");
        assert_eq!(backups(&dir).len(), 1);

        // Structural edits roll the previous state into the backup folder.
        for (index, accent) in ["sky", "teal", "mint", "green", "amber", "rose", "violet"]
            .into_iter()
            .enumerate()
        {
            store.config_mut().settings.accent_preset = accent.to_string();
            store.save().expect("save structural change");
            assert!(backups(&dir).len() <= 5, "backup count after save {index}");
        }
        let names = backups(&dir);
        assert_eq!(names.len(), 5);
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);

        let _ = fs::remove_dir_all(&dir);
    }
}
