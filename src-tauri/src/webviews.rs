use crate::config::Service;
use crate::{AppState, MAIN_WEBVIEW, MAIN_WINDOW};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::webview::{
    DownloadEvent, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse,
    WebviewBuilder, WebviewWindowBuilder,
};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};
use url::Url;
use uuid::Uuid;

/// Marker consumed by the patched `tauri-runtime-wry` (see `vendor/README.md`).
/// It must be the first custom initialization script on remote-content views:
/// the runtime strips Tauri's bootstrap scripts up to this marker and leaves
/// the app scripts that follow it, hiding `window.isTauri` and IPC from remote
/// pages while keeping shell IPC in the main webview intact.
const REMOTE_WEBVIEW_MARKER: &str = "/* kestrel:remote-webview-no-tauri-globals */";

/// Runs in every frame (including Gmail's email iframe). It turns off-origin
/// link clicks into a sentinel navigation, which the native policy opens in the
/// default browser. This also covers services that use `window.open` or swallow
/// the click in their own handlers.
pub fn link_observer_script(service: &Service) -> String {
    let home = Url::parse(&service.url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let base = registrable_base(&home);
    let home_json = serde_json::to_string(&home).unwrap_or_else(|_| "\"\"".to_string());
    let base_json = serde_json::to_string(&base).unwrap_or_else(|_| "\"\"".to_string());
    const TEMPLATE: &str = r##"
(function () {
  if (window.__WEBDECK_LINKS_INSTALLED__) return;
  window.__WEBDECK_LINKS_INSTALLED__ = true;

  var home = @@HOME@@;
  var base = @@BASE@@;
  var auth = [
    'accounts.google.com', 'accounts.youtube.com',
    'login.microsoftonline.com', 'login.live.com',
    'appleid.apple.com', 'github.com', 'gitlab.com',
    'okta.com', 'auth0.com'
  ];

  var internal = function (host) {
    host = String(host || '').toLowerCase();
    if (!host) return false;
    if (host === home) return true;
    return Boolean(base) && (host === base || host.endsWith('.' + base));
  };

  var authHost = function (host) {
    host = String(host || '').toLowerCase();
    for (var i = 0; i < auth.length; i++) {
      if (host === auth[i] || host.endsWith('.' + auth[i])) return true;
    }
    return false;
  };

  var openExternal = function (target) {
    location.href = 'https://webdeck.invalid/open?url=' + encodeURIComponent(target);
  };

  document.addEventListener('click', function (event) {
    if (event.defaultPrevented || event.button !== 0) return;
    var element = event.target;
    if (!element || !element.closest) return;
    var anchor = element.closest('a[href]');
    if (!anchor || anchor.hasAttribute('download')) return;

    var href = anchor.getAttribute('href') || '';
    if (!href || href.charAt(0) === '#' || /^javascript:/i.test(href)) return;

    var target = null;
    if (/^(mailto|tel):/i.test(href)) {
      target = href;
    } else {
      var url;
      try { url = new URL(href, document.baseURI || location.href); } catch (e) { return; }
      if (url.protocol !== 'http:' && url.protocol !== 'https:') return;

      if (internal(url.hostname)) {
        if (url.pathname === '/url' || url.pathname === '/url/') {
          var query = url.searchParams.get('q') || url.searchParams.get('url') || url.searchParams.get('u');
          if (query) {
            try {
              var redirected = new URL(query);
              if ((redirected.protocol === 'http:' || redirected.protocol === 'https:')
                  && !internal(redirected.hostname)
                  && !authHost(redirected.hostname)) {
                target = redirected.href;
              }
            } catch (e) {}
          }
        }
        if (!target) return;
      } else if (authHost(url.hostname)) {
        return;
      } else {
        target = url.href;
      }
    }

    if (!target) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    openExternal(target);
  }, true);
})();
"##;
    TEMPLATE
        .replace("@@HOME@@", &home_json)
        .replace("@@BASE@@", &base_json)
}

/// Injected into every service page. It keeps a small, normalized unread
/// snapshot in `window.__WEBDECK_UNREAD__`; Rust polls that property instead of
/// exposing Tauri IPC to remote content. Titles like `(3) Gmail`, `[5] Slack`,
/// `(99+) Inbox`, `* Slack`, or `• Discord` are recognized as the fallback.
///
/// A per-service selector or page-context script can override the title parse.
/// Both run inside the page only; they never receive Tauri IPC or app state.
pub fn unread_observer_script(service: &Service) -> String {
    const TEMPLATE: &str = r##"
(function () {
  if (window.__WEBDECK_UNREAD_INSTALLED__) return;
  window.__WEBDECK_UNREAD_INSTALLED__ = true;

  var customSelector = @@SELECTOR@@;
  var customScript = @@SCRIPT@@;

  var titleText = function () {
    return String(document.title || '').slice(0, 200);
  };

  var parseTitle = function (title) {
    var text = String(title || '');
    var count = 0;
    var dot = false;
    var m = text.match(/[\(\[]\s*(\d{1,4})\s*\+?\s*[\)\]]/);
    if (m) count = Math.min(9999, parseInt(m[1], 10));
    if (!count) {
      var lead = text.match(/^\s*(\d{1,4})\s*[•·*\-–—]/);
      if (lead) count = Math.min(9999, parseInt(lead[1], 10));
    }
    if (!count) {
      if (/^\s*[!*•●·]\s*/.test(text)) dot = true;
      else if (/^\s*[\(\[]\s*[•●·*]\s*[\)\]]\s*/.test(text)) dot = true;
    }
    return { count: count, dot: dot, title: text.slice(0, 200) };
  };

  var normalize = function (value) {
    if (value === null || value === undefined) return null;
    if (typeof value === 'number' && isFinite(value)) {
      return {
        count: Math.max(0, Math.min(9999, Math.floor(value))),
        dot: false,
        title: titleText()
      };
    }
    if (typeof value === 'boolean') {
      return { count: 0, dot: value, title: titleText() };
    }
    if (typeof value === 'object') {
      var count = Number(value.count);
      count = isFinite(count) ? Math.max(0, Math.min(9999, Math.floor(count))) : 0;
      return {
        count: count,
        dot: value.dot === true,
        title: typeof value.title === 'string' ? value.title.slice(0, 200) : titleText()
      };
    }
    return null;
  };

  var custom = function () {
    if (customScript) {
      try {
        var fn = new Function('document', 'window', customScript);
        var value = normalize(fn(document, window));
        if (value) return value;
      } catch (e) {}
    }
    if (customSelector) {
      try {
        var element = document.querySelector(customSelector);
        if (element) {
          var raw = String(
            element.getAttribute('data-count') ||
            element.getAttribute('aria-label') ||
            element.textContent ||
            ''
          ).trim();
          var match = raw.match(/(\d{1,4})/);
          if (match) {
            return {
              count: Math.min(9999, parseInt(match[1], 10)),
              dot: false,
              title: titleText()
            };
          }
          if (raw) {
            return { count: 0, dot: true, title: titleText() };
          }
        }
      } catch (e) {}
    }
    return null;
  };

  var update = function () {
    var next = custom() || parseTitle(document.title);
    var prev = window.__WEBDECK_UNREAD__;
    if (!prev || prev.count !== next.count || prev.dot !== next.dot || prev.title !== next.title) {
      window.__WEBDECK_UNREAD__ = next;
    }
  };

  update();

  var titleAttached = false;
  var attach = function () {
    if (titleAttached) return true;
    var title = document.querySelector('title');
    if (!title) return false;
    titleAttached = true;
    new MutationObserver(update).observe(title, {
      childList: true,
      characterData: true,
      subtree: true
    });
    return true;
  };

  var watchDocument = function () {
    if (!attach()) return false;
    update();
    return true;
  };

  if (!watchDocument()) {
    var headObserver = new MutationObserver(function () {
      if (watchDocument()) headObserver.disconnect();
    });
    var startWatching = function () {
      if (document.documentElement) {
        headObserver.observe(document.documentElement, { childList: true, subtree: true });
      }
    };
    if (document.documentElement) startWatching();
    else document.addEventListener('readystatechange', startWatching, { once: true });
  }

  document.addEventListener('DOMContentLoaded', function () {
    attach();
    update();
  }, { once: true });
  setInterval(update, 2000);
})();
"##;

    let selector =
        serde_json::to_string(&service.badge_selector).unwrap_or_else(|_| "\"\"".to_string());
    let script =
        serde_json::to_string(&service.badge_script).unwrap_or_else(|_| "\"\"".to_string());

    TEMPLATE
        .replace("@@SELECTOR@@", &selector)
        .replace("@@SCRIPT@@", &script)
}

/// WebView2 consumes a few reserved browser shortcuts before
/// `AcceleratorKeyPressed` fires (notably Ctrl+N). This bridge catches Ctrl+N in
/// page content and asks the native side to open Add Service through the same
/// scoped `webdeck.invalid` sentinel used for external links. Only that safe UI
/// action is exposed; no Tauri IPC is available to remote pages.
#[cfg(target_os = "windows")]
pub fn windows_shortcut_bridge_script() -> &'static str {
    r##"
(function () {
  if (window.__KESTREL_SHORTCUT_BRIDGE__) return;
  window.__KESTREL_SHORTCUT_BRIDGE__ = true;
  document.addEventListener('keydown', function (event) {
    if (event.defaultPrevented) return;
    if (!event.ctrlKey || event.shiftKey || event.altKey || event.metaKey) return;
    if (String(event.key || '').toLowerCase() !== 'n') return;
    event.preventDefault();
    event.stopImmediatePropagation();
    var target = 'https://webdeck.invalid/action?name=add-service';
    try {
      (window.top || window).location.href = target;
    } catch (error) {
      location.href = target;
    }
  }, true);
})();
"##
}

/// Per-service stylesheet injected at document start. Runs on every page load.
pub fn custom_css_script(css: &str) -> String {
    let css = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function () {{
  var css = {css};
  if (!css) return;
  var apply = function () {{
    var style = document.getElementById('__webdeck_custom_css');
    if (!style) {{
      style = document.createElement('style');
      style.id = '__webdeck_custom_css';
      (document.head || document.documentElement).appendChild(style);
    }}
    style.textContent = css;
  }};
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
  else apply();
}})();"#
    )
}

/// Per-service JavaScript injected at document start and run once the DOM is
/// ready. It has page context only, never Tauri IPC.
pub fn custom_js_script(js: &str) -> String {
    format!(
        r#"(function () {{
  var run = function () {{
    try {{
{js}
    }} catch (error) {{
      console.error('Kestrel custom JavaScript:', error);
    }}
  }};
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run, {{ once: true }});
  else run();
}})();"#
    )
}

pub fn spellcheck_script(enabled: bool) -> String {
    format!(
        r#"(function () {{
  var enabled = {enabled};
  var apply = function () {{
    var root = document.documentElement;
    if (!root) return;
    root.setAttribute('spellcheck', enabled ? 'true' : 'false');
    var fields = document.querySelectorAll('input, textarea, [contenteditable]');
    for (var i = 0; i < fields.length; i++) {{
      try {{ fields[i].spellcheck = enabled; }} catch (e) {{}}
    }}
  }};
  apply();
  document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
}})();"#
    )
}

const OFFLINE_RETRY_SCRIPT: &str = r##"
(function () {
  if (window.__WEBDECK_OFFLINE_INSTALLED__) return;
  window.__WEBDECK_OFFLINE_INSTALLED__ = true;

  var show = function () {
    if (document.getElementById('__webdeck_offline')) return;
    var box = document.createElement('div');
    box.id = '__webdeck_offline';
    box.setAttribute('style', 'position:fixed;inset:0;z-index:2147483646;display:grid;place-items:center;background:#0b0d12;color:#e9edf5;font:14px -apple-system,BlinkMacSystemFont,sans-serif;text-align:center;padding:24px;');
    box.innerHTML = '<div><div style="font-size:18px;font-weight:650;margin-bottom:8px">This service is offline</div><div style="color:#8b93a5;margin-bottom:18px">Check your connection, then try again.</div><button id="__webdeck_retry" style="border:0;border-radius:8px;background:#7d8cff;color:#0b0e18;font-weight:650;padding:9px 16px;cursor:pointer">Retry</button></div>';
    (document.body || document.documentElement).appendChild(box);
    var retry = document.getElementById('__webdeck_retry');
    if (retry) retry.addEventListener('click', function () { location.reload(); });
  };

  var hide = function () {
    var box = document.getElementById('__webdeck_offline');
    if (box) box.remove();
  };

  window.addEventListener('offline', show);
  window.addEventListener('online', hide);
  if (navigator.onLine === false) show();
})();
"##;

/// Tracks audio/video playback so the governor never hibernates a page that
/// is actively playing media or in a call.
pub const MEDIA_OBSERVER_SCRIPT: &str = r##"
(function () {
  if (window.__WEBDECK_MEDIA_INSTALLED__) return;
  window.__WEBDECK_MEDIA_INSTALLED__ = true;

  var update = function () {
    var playing = false;
    var media = document.querySelectorAll('audio,video');
    for (var i = 0; i < media.length; i++) {
      var el = media[i];
      if (!el.paused && !el.ended && el.readyState > 2) {
        playing = true;
        break;
      }
    }
    window.__WEBDECK_MEDIA_PLAYING__ = playing;
  };

  ['play', 'playing', 'pause', 'ended', 'emptied', 'volumechange'].forEach(function (event) {
    document.addEventListener(event, update, true);
  });
  document.addEventListener('visibilitychange', update);
  setInterval(update, 3000);
  update();
})();
"##;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HibernateReason {
    Manual,
    Idle,
    Background,
    Lru,
    Pressure,
    Sleep,
    Lock,
    Periodic,
    Startup,
    Workspace,
}

impl HibernateReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Idle => "idle",
            Self::Background => "background",
            Self::Lru => "lru",
            Self::Pressure => "pressure",
            Self::Sleep => "sleep",
            Self::Lock => "lock",
            Self::Periodic => "periodic",
            Self::Startup => "startup",
            Self::Workspace => "workspace",
        }
    }
}

struct PeriodicCheck {
    service_id: String,
    until: Instant,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Unread {
    pub count: u32,
    pub dot: bool,
}

/// Position and size of the service view, in logical pixels relative to the
/// window's client area. Driven by the shell's content rectangle.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 46.0,
            width: 1200.0,
            height: 700.0,
        }
    }
}

impl Bounds {
    fn sanitized(self) -> Self {
        Self {
            x: if self.x.is_finite() {
                self.x.max(0.0)
            } else {
                0.0
            },
            y: if self.y.is_finite() {
                self.y.max(0.0)
            } else {
                46.0
            },
            width: if self.width.is_finite() {
                self.width.max(1.0)
            } else {
                800.0
            },
            height: if self.height.is_finite() {
                self.height.max(1.0)
            } else {
                600.0
            },
        }
    }
}

/// Must match `app.windows[0].additionalBrowserArgs` in
/// `tauri.windows.conf.json`. WebView2 refuses to create a second environment
/// for the same user-data directory when browser arguments differ.
#[cfg(target_os = "windows")]
pub(crate) const WINDOWS_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-timer-throttling --disable-backgrounding-occluded-windows --disable-renderer-backgrounding";

/// Owns one WKWebView per service, created lazily on first activation and
/// kept alive (hidden) afterwards so chats keep their state.
#[derive(Default)]
pub struct WebviewManager {
    webviews: Mutex<HashMap<String, Webview>>,
    bounds: Mutex<Bounds>,
    overlay_hidden: AtomicBool,
    hibernated: Mutex<HashMap<String, HibernateReason>>,
    inactive_since: Mutex<HashMap<String, Instant>>,
    last_used: Mutex<HashMap<String, Instant>>,
    unread: Mutex<HashMap<String, Unread>>,
    media: Mutex<HashMap<String, bool>>,
    last_urls: Mutex<HashMap<String, String>>,
    periodic: Mutex<Option<PeriodicCheck>>,
    last_periodic: Mutex<HashMap<String, Instant>>,
    crashed: Mutex<HashSet<String>>,
}

impl WebviewManager {
    pub fn overlay_hidden(&self) -> bool {
        self.overlay_hidden.load(Ordering::SeqCst)
    }

    pub fn set_bounds(&self, bounds: Bounds) {
        *self.bounds.lock().unwrap() = bounds.sanitized();
    }

    /// Updates the stored bounds and applies them to every live view. The
    /// shell calls this whenever its content rectangle changes.
    pub fn update_bounds(&self, bounds: Bounds) {
        let bounds = bounds.sanitized();
        *self.bounds.lock().unwrap() = bounds;

        if self.overlay_hidden() {
            return;
        }

        let webviews = self.webviews.lock().unwrap();
        for webview in webviews.values() {
            let _ = webview.set_position(LogicalPosition::new(bounds.x, bounds.y));
            let _ = webview.set_size(LogicalSize::new(bounds.width, bounds.height));
        }
    }

    /// Creates the service view if needed, then shows it and hides the
    /// previously active one.
    pub fn activate(
        &self,
        app: &AppHandle,
        service: &Service,
        previous: Option<&str>,
        hidden: bool,
    ) -> Result<(), String> {
        self.cancel_periodic_for(&service.id);

        let throttling = if service.notification_policy.is_live() {
            BackgroundThrottlingPolicy::Disabled
        } else {
            BackgroundThrottlingPolicy::Suspend
        };
        let webview = self.ensure(app, service, throttling)?;

        // Any activation (click, menu, wake command) wakes a sleeping service.
        self.hibernated.lock().unwrap().remove(&service.id);
        self.inactive_since.lock().unwrap().remove(&service.id);
        self.last_used
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());

        if let Some(previous) = previous {
            if previous != service.id {
                if let Some(old) = self.get(previous) {
                    let _ = old.hide();
                }
                self.inactive_since
                    .lock()
                    .unwrap()
                    .insert(previous.to_string(), Instant::now());
            }
        }

        self.apply_bounds(&webview);

        if hidden {
            let _ = webview.hide();
        } else {
            webview
                .show()
                .map_err(|error| format!("Could not show the service view: {error}"))?;
            let _ = webview.set_focus();
        }

        Ok(())
    }

    /// Creates a hidden view for a Live service (or an explicitly kept view)
    /// without making it active. Used at startup and when a service is edited
    /// into Live mode.
    pub fn preload(&self, app: &AppHandle, service: &Service) -> Result<(), String> {
        let throttling = if service.notification_policy.is_live() {
            BackgroundThrottlingPolicy::Disabled
        } else {
            BackgroundThrottlingPolicy::Suspend
        };
        let webview = self.ensure(app, service, throttling)?;
        self.hibernated.lock().unwrap().remove(&service.id);
        self.inactive_since
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());
        self.last_used
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());
        self.apply_bounds(&webview);
        let _ = webview.hide();
        Ok(())
    }

    pub fn loaded_ids(&self) -> Vec<String> {
        self.webviews.lock().unwrap().keys().cloned().collect()
    }

    pub fn crashed_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.crashed.lock().unwrap().iter().cloned().collect();
        ids.sort();
        ids
    }

    pub fn is_crashed(&self, id: &str) -> bool {
        self.crashed.lock().unwrap().contains(id)
    }

    /// Called when WebKit reports that this service's web content process
    /// terminated. The dead view is destroyed and remembered as crashed until
    /// the user reloads it or selects another service.
    pub fn mark_crashed(&self, id: &str) -> bool {
        self.cancel_periodic_for(id);
        if !self.crashed.lock().unwrap().insert(id.to_string()) {
            return false;
        }
        self.hibernated.lock().unwrap().remove(id);
        self.inactive_since.lock().unwrap().remove(id);
        self.media.lock().unwrap().remove(id);
        if let Some(webview) = self.webviews.lock().unwrap().remove(id) {
            let _ = webview.hide();
            let _ = webview.close();
        }
        true
    }

    pub fn sleeping_ids(&self) -> Vec<String> {
        self.hibernated.lock().unwrap().keys().cloned().collect()
    }

    pub fn is_sleeping(&self, id: &str) -> bool {
        self.hibernated.lock().unwrap().contains_key(id)
    }

    pub fn loaded_views(&self) -> Vec<(String, Webview)> {
        self.webviews
            .lock()
            .unwrap()
            .iter()
            .map(|(id, webview)| (id.clone(), webview.clone()))
            .collect()
    }

    pub fn sleeping_reasons(&self) -> HashMap<String, String> {
        self.hibernated
            .lock()
            .unwrap()
            .iter()
            .map(|(id, reason)| (id.clone(), reason.as_str().to_string()))
            .collect()
    }

    pub fn sleeping_reason(&self, id: &str) -> Option<HibernateReason> {
        self.hibernated.lock().unwrap().get(id).copied()
    }

    /// Marks a service as sleeping without requiring a live webview. Used for
    /// "hibernate on startup" so non-active services appear and behave asleep.
    pub fn mark_sleeping(&self, id: &str, reason: HibernateReason) {
        if !self.webviews.lock().unwrap().contains_key(id) {
            self.hibernated
                .lock()
                .unwrap()
                .insert(id.to_string(), reason);
        }
    }

    pub fn wake_if_reason(&self, id: &str, reasons: &[HibernateReason]) -> bool {
        let mut sleeping = self.hibernated.lock().unwrap();
        if sleeping
            .get(id)
            .map(|reason| reasons.contains(reason))
            .unwrap_or(false)
        {
            sleeping.remove(id);
            true
        } else {
            false
        }
    }

    pub fn media_map(&self) -> HashMap<String, bool> {
        self.media.lock().unwrap().clone()
    }

    pub fn is_media_playing(&self, id: &str) -> bool {
        self.media.lock().unwrap().get(id).copied().unwrap_or(false)
    }

    /// Returns true when the media state changed.
    pub fn set_media_playing(&self, id: &str, playing: bool) -> bool {
        let mut media = self.media.lock().unwrap();
        if media.get(id).copied() == Some(playing) {
            return false;
        }
        media.insert(id.to_string(), playing);
        true
    }

    pub fn last_used_at(&self, id: &str) -> Option<Instant> {
        self.last_used.lock().unwrap().get(id).copied()
    }

    /// Loaded views ordered oldest-to-newest. This is the LRU eviction order.
    pub fn lru_order(&self) -> Vec<String> {
        let mut loaded: Vec<(String, Instant)> = {
            let webviews = self.webviews.lock().unwrap();
            let last_used = self.last_used.lock().unwrap();
            webviews
                .keys()
                .map(|id| {
                    (
                        id.clone(),
                        last_used.get(id).copied().unwrap_or_else(Instant::now),
                    )
                })
                .collect()
        };
        loaded.sort_by_key(|(_, used)| *used);
        loaded.into_iter().map(|(id, _)| id).collect()
    }

    pub fn set_last_url(&self, id: &str, url: &str) {
        if let Ok(parsed) = Url::parse(url) {
            if matches!(parsed.scheme(), "http" | "https")
                && parsed.host_str().map(str::is_empty) == Some(false)
            {
                self.last_urls
                    .lock()
                    .unwrap()
                    .insert(id.to_string(), url.to_string());
            }
        }
    }

    pub fn take_last_urls(&self) -> Vec<(String, String)> {
        self.last_urls.lock().unwrap().drain().collect()
    }

    pub fn periodic_active(&self) -> Option<String> {
        self.periodic
            .lock()
            .unwrap()
            .as_ref()
            .map(|check| check.service_id.clone())
    }

    pub fn last_periodic_at(&self, id: &str) -> Option<Instant> {
        self.last_periodic.lock().unwrap().get(id).copied()
    }

    pub fn start_periodic(
        &self,
        app: &AppHandle,
        service: &Service,
        window: Duration,
    ) -> Result<bool, String> {
        if self.periodic.lock().unwrap().is_some() {
            return Ok(false);
        }

        if self.webviews.lock().unwrap().contains_key(&service.id) {
            self.close(&service.id);
        }

        let webview = self.ensure(app, service, BackgroundThrottlingPolicy::Disabled)?;
        self.hibernated.lock().unwrap().remove(&service.id);
        self.inactive_since
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());
        self.last_periodic
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());
        self.last_used
            .lock()
            .unwrap()
            .insert(service.id.clone(), Instant::now());
        let _ = webview.hide();

        // Claim the slot last, after every operation that may need to take
        // the periodic lock (close/hibernate) has finished.
        let mut slot = self.periodic.lock().unwrap();
        if slot.is_some() {
            drop(slot);
            self.hibernate(&service.id, HibernateReason::Periodic);
            return Ok(false);
        }
        *slot = Some(PeriodicCheck {
            service_id: service.id.clone(),
            until: Instant::now() + window,
        });
        Ok(true)
    }

    pub fn cancel_periodic_for(&self, id: &str) {
        let mut slot = self.periodic.lock().unwrap();
        if slot
            .as_ref()
            .map(|check| check.service_id == id)
            .unwrap_or(false)
        {
            *slot = None;
        }
    }

    /// Ends the periodic poll if its window has elapsed. If the user activated
    /// the service in the meantime, keep it loaded and just clear the timer.
    pub fn finish_periodic_if_due(&self, active: Option<&str>) -> Option<String> {
        let id = {
            let mut slot = self.periodic.lock().unwrap();
            let due = slot
                .as_ref()
                .map(|check| Instant::now() >= check.until)
                .unwrap_or(false);
            if !due {
                return None;
            }
            slot.take().map(|check| check.service_id)?
        };
        if Some(id.as_str()) != active {
            self.hibernate(&id, HibernateReason::Periodic);
        }
        Some(id)
    }

    pub fn abort_periodic(&self, active: Option<&str>, reason: HibernateReason) -> Option<String> {
        let id = {
            let mut slot = self.periodic.lock().unwrap();
            slot.take().map(|check| check.service_id)?
        };
        if Some(id.as_str()) != active {
            self.hibernate(&id, reason);
        }
        Some(id)
    }

    /// Enforces `1 active + max_inactive` loaded views before a new view is
    /// created. Pinned, media-playing, and Live services are protected; the
    /// current active view is the last candidate. Returns the evicted ids.
    /// The memory guard can still unload Live services at emergency pressure.
    pub fn evict_for_capacity(
        &self,
        incoming: &str,
        active: Option<&str>,
        services: &[Service],
        max_inactive: u32,
    ) -> Vec<String> {
        if self.webviews.lock().unwrap().contains_key(incoming) {
            return Vec::new();
        }
        // Before creating the incoming view, leave room for it: the final
        // count is 1 active + max_inactive. The previous active may be
        // evicted if the cap is 0.
        self.evict_until(Some(incoming), active, services, max_inactive, true)
    }

    /// Applies a newly lowered cap without creating a view. The active view
    /// is never evicted here.
    pub fn enforce_capacity(
        &self,
        active: Option<&str>,
        services: &[Service],
        max_inactive: u32,
    ) -> Vec<String> {
        self.evict_until(None, active, services, 1 + max_inactive, false)
    }

    fn evict_until(
        &self,
        incoming: Option<&str>,
        active: Option<&str>,
        services: &[Service],
        max_loaded: u32,
        allow_active_eviction: bool,
    ) -> Vec<String> {
        let media = self.media_map();
        let mut evicted = Vec::new();
        loop {
            let loaded_count = self.webviews.lock().unwrap().len() as u32;
            if loaded_count <= max_loaded {
                break;
            }

            let last_used = self.last_used.lock().unwrap().clone();
            let mut candidates: Vec<(String, Instant, bool)> = self
                .loaded_ids()
                .into_iter()
                .filter(|id| Some(id.as_str()) != incoming)
                .filter(|id| allow_active_eviction || Some(id.as_str()) != active)
                .filter(|id| !media.get(id).copied().unwrap_or(false))
                .filter_map(|id| {
                    let service = services.iter().find(|service| service.id == id)?;
                    if service.keep_loaded || service.notification_policy.is_live() {
                        return None;
                    }
                    Some((
                        id.clone(),
                        last_used.get(&id).copied().unwrap_or_else(Instant::now),
                        Some(id.as_str()) == active,
                    ))
                })
                .collect();

            candidates.sort_by_key(|(_, used, is_active)| (*is_active, *used));

            let Some((victim, _, _)) = candidates.into_iter().next() else {
                break;
            };
            if !self.hibernate(&victim, HibernateReason::Lru) {
                break;
            }
            evicted.push(victim);
        }
        evicted
    }

    /// Hibernates for background suspension. Live services (and explicit pins
    /// or media) are exempt unless memory pressure is high.
    pub fn hibernate_for_background(&self, services: &[Service], include_live: bool) -> bool {
        let media = self.media_map();
        let mut changed = false;
        for id in self.loaded_ids() {
            let Some(service) = services.iter().find(|service| service.id == id) else {
                continue;
            };
            if service.keep_loaded || media.get(&id).copied().unwrap_or(false) {
                continue;
            }
            if service.notification_policy.is_live() && !include_live {
                continue;
            }
            changed |= self.hibernate(&id, HibernateReason::Background);
        }
        changed
    }

    /// Closes a service webview and remembers why it is sleeping. Manual
    /// hibernation can also mark a never-opened service as sleeping.
    pub fn hibernate(&self, id: &str, reason: HibernateReason) -> bool {
        self.cancel_periodic_for(id);
        self.crashed.lock().unwrap().remove(id);
        let was_loaded = self.webviews.lock().unwrap().contains_key(id);
        if was_loaded {
            self.close(id);
        }
        if was_loaded || reason == HibernateReason::Manual {
            self.hibernated
                .lock()
                .unwrap()
                .insert(id.to_string(), reason);
        }
        self.inactive_since.lock().unwrap().remove(id);
        self.media.lock().unwrap().remove(id);
        was_loaded
    }

    /// When switching workspaces, release views from every other workspace.
    /// Pins and media-playing services stay loaded but are hidden; all other
    /// services are destroyed.
    pub fn hibernate_other_workspaces(
        &self,
        workspace_id: &str,
        services: &[Service],
        active: Option<&str>,
        reason: HibernateReason,
    ) -> bool {
        let media = self.media_map();
        let mut changed = false;
        for id in self.loaded_ids() {
            let Some(service) = services.iter().find(|service| service.id == id) else {
                continue;
            };
            if service.workspace_id == workspace_id || Some(id.as_str()) == active {
                continue;
            }
            let pinned = service.keep_loaded || media.get(&id).copied().unwrap_or(false);
            if pinned {
                if let Some(webview) = self.get(&id) {
                    let _ = webview.hide();
                }
            } else {
                changed |= self.hibernate(&id, reason);
            }
        }
        changed
    }

    /// Clears this service's WebKit data store (cookies, storage, cache) and
    /// leaves it sleeping so the next open creates a fresh session.
    pub fn clear_data(&self, app: &AppHandle, service: &Service) -> Result<(), String> {
        let webview = self.ensure(app, service, BackgroundThrottlingPolicy::Suspend)?;
        webview
            .clear_all_browsing_data()
            .map_err(|error| format!("Could not clear the session: {error}"))?;
        self.hibernate(&service.id, HibernateReason::Manual);
        Ok(())
    }

    pub fn hibernate_inactive(&self, active: Option<&str>, reason: HibernateReason) -> bool {
        let ids = self.loaded_ids();
        let mut changed = false;
        for id in ids {
            if Some(id.as_str()) != active {
                changed |= self.hibernate(&id, reason);
            }
        }
        changed
    }

    pub fn hibernate_all(&self, reason: HibernateReason) -> bool {
        let ids = self.loaded_ids();
        let mut changed = false;
        for id in ids {
            changed |= self.hibernate(&id, reason);
        }
        changed
    }

    /// Used for screen lock / fast-user-switch: release views but keep media
    /// playing (music, calls) alive. A full system sleep still uses
    /// `hibernate_all`.
    pub fn hibernate_all_but_media(&self, reason: HibernateReason) -> bool {
        let media = self.media_map();
        let mut changed = false;
        for id in self.loaded_ids() {
            if media.get(&id).copied().unwrap_or(false) {
                continue;
            }
            changed |= self.hibernate(&id, reason);
        }
        changed
    }

    /// Called when the window regains focus. Only services unloaded because
    /// of background suspension are woken automatically; manual/idle sleep
    /// stays asleep until the user clicks it.
    pub fn wake_background_active(&self, id: &str) -> bool {
        let mut sleeping = self.hibernated.lock().unwrap();
        if sleeping.get(id) == Some(&HibernateReason::Background) {
            sleeping.remove(id);
            true
        } else {
            false
        }
    }

    /// Returns loaded, non-active services that have been inactive for at
    /// least `cutoff`.
    pub fn inactive_ready(&self, cutoff: Duration, active: Option<&str>) -> Vec<String> {
        let loaded: std::collections::HashSet<String> =
            self.webviews.lock().unwrap().keys().cloned().collect();
        let now = Instant::now();
        self.inactive_since
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, since)| {
                Some(id.as_str()) != active
                    && loaded.contains(*id)
                    && now.duration_since(**since) >= cutoff
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn unread_map(&self) -> HashMap<String, Unread> {
        self.unread.lock().unwrap().clone()
    }

    pub fn unread_for(&self, id: &str) -> Option<Unread> {
        self.unread.lock().unwrap().get(id).copied()
    }

    /// Returns true when the stored value changed.
    pub fn set_unread(&self, id: &str, unread: Unread) -> bool {
        let mut map = self.unread.lock().unwrap();
        if map.get(id) == Some(&unread) {
            return false;
        }
        map.insert(id.to_string(), unread);
        true
    }

    pub fn clear_unread(&self, id: &str) {
        self.unread.lock().unwrap().remove(id);
    }

    /// Removes all runtime state for a deleted service.
    pub fn forget(&self, id: &str) {
        self.close(id);
        self.crashed.lock().unwrap().remove(id);
        self.hibernated.lock().unwrap().remove(id);
        self.inactive_since.lock().unwrap().remove(id);
        self.last_used.lock().unwrap().remove(id);
        self.unread.lock().unwrap().remove(id);
        self.media.lock().unwrap().remove(id);
        self.last_urls.lock().unwrap().remove(id);
        self.last_periodic.lock().unwrap().remove(id);
    }

    /// Hides the active view while a shell dialog is open, then shows it again.
    pub fn set_overlay(&self, hidden: bool, active: Option<&Service>) {
        self.overlay_hidden.store(hidden, Ordering::SeqCst);

        let Some(service) = active else {
            return;
        };
        let Some(webview) = self.get(&service.id) else {
            return;
        };

        if hidden {
            let _ = webview.hide();
        } else {
            self.apply_bounds(&webview);
            let _ = webview.show();
            let _ = webview.set_focus();
        }
    }

    pub fn close(&self, id: &str) {
        self.cancel_periodic_for(id);
        self.crashed.lock().unwrap().remove(id);
        if let Some(webview) = self.webviews.lock().unwrap().remove(id) {
            let _ = webview.close();
        }
        self.media.lock().unwrap().remove(id);
    }

    pub fn close_all(&self) {
        let mut webviews = self.webviews.lock().unwrap();
        for (_, webview) in webviews.drain() {
            let _ = webview.close();
        }
        drop(webviews);
        self.hibernated.lock().unwrap().clear();
        self.inactive_since.lock().unwrap().clear();
        self.last_used.lock().unwrap().clear();
        self.unread.lock().unwrap().clear();
        self.media.lock().unwrap().clear();
        self.last_urls.lock().unwrap().clear();
        self.periodic.lock().unwrap().take();
        self.last_periodic.lock().unwrap().clear();
        self.crashed.lock().unwrap().clear();
    }

    /// Current page URL for a live view, falling back to `None` when the view
    /// has not been created yet.
    pub fn url(&self, id: &str) -> Option<String> {
        self.get(id)?.url().ok().map(|url| url.to_string())
    }

    pub fn back(&self, id: &str) -> Result<(), String> {
        self.eval(id, "window.history.back()")
    }

    pub fn forward(&self, id: &str) -> Result<(), String> {
        self.eval(id, "window.history.forward()")
    }

    pub fn reload(&self, id: &str) -> Result<(), String> {
        let webview = self.live(id)?;
        webview
            .reload()
            .map_err(|error| format!("Could not reload the service: {error}"))
    }

    pub fn home(&self, id: &str, url: &str) -> Result<(), String> {
        let parsed = Url::parse(url).map_err(|_| {
            "This service has an invalid home URL. Edit it and try again.".to_string()
        })?;
        let webview = self.live(id)?;
        webview
            .navigate(parsed)
            .map_err(|error| format!("Could not navigate home: {error}"))
    }

    fn eval(&self, id: &str, script: &str) -> Result<(), String> {
        let webview = self.live(id)?;
        webview
            .eval(script)
            .map_err(|error| format!("Could not run the navigation command: {error}"))
    }

    fn live(&self, id: &str) -> Result<Webview, String> {
        self.get(id)
            .ok_or_else(|| "This service is not loaded yet. Select it first.".to_string())
    }

    fn get(&self, id: &str) -> Option<Webview> {
        self.webviews.lock().ok()?.get(id).cloned()
    }

    fn apply_bounds(&self, webview: &Webview) {
        let bounds = *self.bounds.lock().unwrap();
        let _ = webview.set_position(LogicalPosition::new(bounds.x, bounds.y));
        let _ = webview.set_size(LogicalSize::new(bounds.width, bounds.height));
    }

    fn ensure(
        &self,
        app: &AppHandle,
        service: &Service,
        throttling: BackgroundThrottlingPolicy,
    ) -> Result<Webview, String> {
        let mut webviews = self.webviews.lock().unwrap();
        self.crashed.lock().unwrap().remove(&service.id);
        if let Some(webview) = webviews.get(&service.id) {
            return Ok(webview.clone());
        }

        let window = app
            .get_window(MAIN_WINDOW)
            .ok_or_else(|| "The main window is not available.".to_string())?;

        let url = Url::parse(service.wake_url())
            .map_err(|_| format!("“{}” has an invalid URL. Edit the service.", service.name))?;

        let bounds = *self.bounds.lock().unwrap();

        let navigation_app = app.clone();
        // Only the scoped sentinel opens the system browser. Arbitrary
        // off-origin navigations stay inside the service view; otherwise
        // challenge iframes (Reddit reCAPTCHA, Cloudflare, etc.) would launch
        // in the user's browser. User link clicks are handled by the
        // all-frame link observer, which navigates through the sentinel.
        let navigation_policy = move |target: &Url| -> bool {
            if sentinel_action(target, "add-service") {
                let _ = navigation_app.emit_to(MAIN_WEBVIEW, "add-service", ());
                return false;
            }
            if let Some(external) = sentinel_target(target) {
                let _ = open_in_browser(&navigation_app, &external);
                return false;
            }
            match target.scheme() {
                "http" | "https" | "about" => true,
                "mailto" | "tel" => {
                    let _ = open_in_browser(&navigation_app, target.as_str());
                    false
                }
                _ => false,
            }
        };

        let mut builder = WebviewBuilder::new(service.webview_label(), WebviewUrl::External(url))
            .focused(false)
            .accept_first_mouse(true)
            .browser_accelerator_keys(false)
            .background_throttling(throttling)
            .initialization_script(REMOTE_WEBVIEW_MARKER)
            .initialization_script(unread_observer_script(service))
            .initialization_script(MEDIA_OBSERVER_SCRIPT)
            .initialization_script(spellcheck_script(service.spellcheck_enabled))
            .initialization_script(OFFLINE_RETRY_SCRIPT)
            // Keep embedded content on the web. This blocks file://, tauri:// and
            // javascript: navigation from a misbehaving page.
            .on_navigation(navigation_policy)
            .on_permission_request(|_webview, kind| match kind {
                PermissionKind::Microphone | PermissionKind::Camera => PermissionResponse::Allow,
                _ => PermissionResponse::Default,
            });

        #[cfg(target_os = "windows")]
        {
            builder = builder
                .additional_browser_args(WINDOWS_BROWSER_ARGS)
                .initialization_script_for_all_frames(windows_shortcut_bridge_script());
        }
        if service.custom_css_enabled && !service.custom_css.is_empty() {
            builder = builder.initialization_script(custom_css_script(&service.custom_css));
        }
        if service.custom_js_enabled && !service.custom_js.is_empty() {
            builder = builder.initialization_script(custom_js_script(&service.custom_js));
        }
        if service.open_links_externally {
            builder = builder.initialization_script_for_all_frames(link_observer_script(service));
        }

        if let Some(user_agent) = service.resolved_user_agent() {
            builder = builder.user_agent(&user_agent);
        }

        if let Some(profile) = service.profile_identifier() {
            builder = builder.profile_identifier(profile);
        }

        // target="_blank" links, OAuth popups and share dialogs go to the
        // user's real browser instead of spawning an unmanaged window.
        let popup_app = app.clone();
        let popup_home = Url::parse(&service.url).ok();
        #[cfg(target_os = "windows")]
        let popup_profile = service.profile_identifier();
        builder = builder.on_new_window(move |url, features| {
            if sentinel_action(&url, "add-service") {
                let _ = popup_app.emit_to(MAIN_WEBVIEW, "add-service", ());
                return NewWindowResponse::Deny;
            }
            if let Some(external) = sentinel_target(&url) {
                let _ = open_in_browser(&popup_app, &external);
                return NewWindowResponse::Deny;
            }

            if !matches!(url.scheme(), "http" | "https" | "about") {
                let _ = open_in_browser(&popup_app, url.as_str());
                return NewWindowResponse::Deny;
            }

            let host = url.host_str().unwrap_or("");
            let home_host = popup_home
                .as_ref()
                .and_then(|home| home.host_str())
                .unwrap_or("")
                .to_string();
            let internal = host_is_internal(host, &home_host);
            if !internal && !is_auth_host(host) && url.scheme() != "about" {
                let _ = open_in_browser(&popup_app, url.as_str());
                return NewWindowResponse::Deny;
            }

            // Build a managed WebKit window with the opener's configuration so
            // the popup shares the service profile. Track auth navigation and
            // close it automatically once the callback returns to the service.
            let label = format!("auth-{}", Uuid::new_v4());
            let visited_auth = Arc::new(AtomicBool::new(is_auth_host(host)));
            let closing = Arc::new(AtomicBool::new(false));
            let nav_visited = visited_auth.clone();
            let load_visited = visited_auth.clone();
            let nav_closing = closing.clone();
            let load_closing = closing.clone();
            let nav_home = home_host.clone();
            let load_home = home_host.clone();
            let nav_app = popup_app.clone();
            let nav_label = label.clone();
            let auth_url = url.clone();

            #[allow(unused_mut)]
            let mut builder = WebviewWindowBuilder::new(
                &popup_app,
                &label,
                tauri::WebviewUrl::External(auth_url),
            )
            .window_features(features)
            .initialization_script(REMOTE_WEBVIEW_MARKER)
            .title("Sign in");
            #[cfg(target_os = "windows")]
            {
                builder = builder.additional_browser_args(WINDOWS_BROWSER_ARGS);
                if let Some(profile) = popup_profile {
                    builder = builder.profile_identifier(profile);
                }
            }
            let builder = builder
                .on_navigation(move |target| {
                    let host = target.host_str().unwrap_or("");
                    if is_auth_host(host) {
                        nav_visited.store(true, Ordering::SeqCst);
                    } else if nav_visited.load(Ordering::SeqCst)
                        && (target.scheme() == "about" || host_is_internal(host, &nav_home))
                        && !nav_closing.swap(true, Ordering::SeqCst)
                    {
                        // Fallback for callback pages that do not emit a finished
                        // page-load event (SPA redirects).
                        let app = nav_app.clone();
                        let label = nav_label.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(3000));
                            if let Some(window) = app.get_webview_window(&label) {
                                let _ = window.close();
                            }
                        });
                    }
                    true
                })
                .on_page_load(move |window, payload| {
                    if payload.event() != PageLoadEvent::Finished {
                        return;
                    }
                    let target = payload.url();
                    let returned = target.scheme() == "about"
                        || host_is_internal(target.host_str().unwrap_or(""), &load_home);
                    if load_visited.load(Ordering::SeqCst)
                        && returned
                        && !load_closing.swap(true, Ordering::SeqCst)
                    {
                        let window = window.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(1200));
                            let _ = window.close();
                        });
                    }
                });

            match builder.build() {
                Ok(window) => NewWindowResponse::Create { window },
                Err(error) => {
                    eprintln!("kestrel: could not create auth window: {error}");
                    let _ = open_in_browser(&popup_app, url.as_str());
                    NewWindowResponse::Deny
                }
            }
        });

        let load_app = app.clone();
        let service_id = service.id.clone();
        let last_url_app = app.clone();
        let last_url_id = service.id.clone();
        builder = builder.on_page_load(move |_webview, payload| {
            let event = match payload.event() {
                PageLoadEvent::Started => "service-loading",
                PageLoadEvent::Finished => "service-url",
            };
            let url = payload.url().as_str();

            if matches!(payload.event(), PageLoadEvent::Finished) {
                if let Some(state) = last_url_app.try_state::<AppState>() {
                    state.webviews.set_last_url(&last_url_id, url);
                }
            }

            let payload = serde_json::json!({
                "id": service_id.as_str(),
                "url": url,
            });
            let _ = load_app.emit_to(MAIN_WEBVIEW, event, payload);
        });

        let download_app = app.clone();
        builder = builder.on_download(move |_webview, event| {
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let suggested = destination
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_owned)
                        .or_else(|| {
                            url.path_segments()
                                .and_then(|mut segments| segments.next_back())
                                .filter(|name| !name.is_empty())
                                .map(str::to_owned)
                        })
                        .unwrap_or_else(|| "download".to_string());
                    let path = crate::downloads::unique_download_path(&download_app, &suggested);
                    *destination = path.clone();
                    if let Some(state) = download_app.try_state::<AppState>() {
                        state.downloads.start(&download_app, &url, &path);
                    }
                }
                DownloadEvent::Finished { url, success, .. } => {
                    if let Some(state) = download_app.try_state::<AppState>() {
                        state.downloads.finish(&download_app, &url, success);
                    }
                }
                _ => {}
            }
            true
        });

        let webview = window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(bounds.width, bounds.height),
            )
            .map_err(|error| {
                format!(
                    "Could not create the “{}” view: {error}. Check its URL and try again.",
                    service.name
                )
            })?;

        #[cfg(target_os = "macos")]
        crate::drag_strip::refresh(app);

        #[cfg(target_os = "macos")]
        enable_navigation_gestures(&webview);

        #[cfg(target_os = "windows")]
        {
            crate::shortcuts::attach(&webview);
            install_process_failed_hook(app, &webview, Some(&service.id));
        }

        self.apply_bounds(&webview);
        let _ = webview.set_zoom(service.zoom_level);
        webviews.insert(service.id.clone(), webview.clone());
        Ok(webview)
    }
}

/// WebView2 has no Tauri termination hook; listen for process failures on the
/// core webview and route renderer/browser exits into the same crash recovery
/// state used by the macOS WKWebView path.
#[cfg(target_os = "windows")]
pub(crate) fn install_process_failed_hook(
    app: &AppHandle,
    webview: &Webview,
    service_id: Option<&str>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED,
    };
    use webview2_com::ProcessFailedEventHandler;

    let app = app.clone();
    let service_id = service_id.map(str::to_string);
    let _ = webview.with_webview(move |platform| {
        let controller = platform.controller();
        let result: windows::core::Result<()> = (|| {
            let core = unsafe { controller.CoreWebView2()? };
            let app = app.clone();
            let service_id = service_id.clone();
            let handler = ProcessFailedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if unsafe { args.ProcessFailedKind(&mut kind) }.is_ok()
                    && matches!(
                        kind,
                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED
                    )
                {
                    let app = app.clone();
                    let service_id = service_id.clone();
                    // Never close/recreate the view from inside the WebView2 event callback.
                    std::thread::spawn(move || match service_id {
                        Some(service_id) => {
                            crate::commands::handle_service_crash(&app, &service_id);
                        }
                        None => {
                            if let Some(webview) = app.get_webview(crate::MAIN_WEBVIEW) {
                                let _ = webview.reload();
                            }
                        }
                    });
                }
                Ok(())
            }));
            let mut token = 0i64;
            unsafe { core.add_ProcessFailed(&handler, &mut token) }
        })();
        if let Err(error) = result {
            eprintln!("kestrel: could not install WebView2 process-failed hook: {error}");
        }
    });
}

/// Let WKWebView handle the system back/forward swipe gesture natively.
#[cfg(target_os = "macos")]
fn enable_navigation_gestures(webview: &Webview) {
    let _ = webview.with_webview(|platform| {
        let ptr = platform.inner();
        if ptr.is_null() {
            return;
        }
        let object = ptr.cast::<objc2::runtime::AnyObject>();
        let _: () = unsafe {
            objc2::msg_send![
                object,
                setAllowsBackForwardNavigationGestures: objc2::runtime::Bool::YES
            ]
        };
    });
}

/// Service webviews use the `svc-<id>` label assigned by `Service::webview_label`.
#[allow(dead_code)]
pub fn service_id_from_label(label: &str) -> Option<&str> {
    label.strip_prefix("svc-").filter(|id| !id.is_empty())
}

/// Scoped Kestrel UI actions routed through the same sentinel origin as
/// external links. Keep this allow-list limited to safe shell actions.
fn sentinel_action(url: &Url, action: &str) -> bool {
    if url.scheme() != "https" || url.host_str() != Some("webdeck.invalid") {
        return false;
    }
    if url.path() != "/action" {
        return false;
    }
    url.query_pairs()
        .any(|(key, value)| key == "name" && value == action)
}

/// Web pages open external links through this sentinel so the native
/// navigation policy can hand them to the system browser without exposing IPC.
fn sentinel_target(url: &Url) -> Option<String> {
    if url.host_str() != Some("webdeck.invalid") || url.path() != "/open" {
        return None;
    }
    let value = url
        .query_pairs()
        .find(|(key, _)| key == "url")
        .map(|(_, value)| value.into_owned())?;
    let parsed = Url::parse(&value).ok()?;
    if matches!(parsed.scheme(), "http" | "https" | "mailto" | "tel") {
        Some(value)
    } else {
        None
    }
}

fn host_is_internal(host: &str, home_host: &str) -> bool {
    if host.is_empty() || home_host.is_empty() {
        return false;
    }
    let host = host.to_ascii_lowercase();
    let home_host = home_host.to_ascii_lowercase();
    if host == home_host {
        return true;
    }
    let base = registrable_base(&home_host);
    !base.is_empty() && (host == base || host.ends_with(&format!(".{base}")))
}

fn is_auth_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    matches!(
        host.as_str(),
        "accounts.google.com"
            | "accounts.youtube.com"
            | "www.google.com"
            | "login.microsoftonline.com"
            | "login.live.com"
            | "appleid.apple.com"
            | "github.com"
            | "gitlab.com"
            | "okta.com"
            | "auth0.com"
            | "recaptcha.net"
            | "challenges.cloudflare.com"
            | "hcaptcha.com"
            | "arkoselabs.com"
            | "funcaptcha.com"
    ) || host.ends_with(".okta.com")
        || host.ends_with(".auth0.com")
}

/// Conservative registrable-domain approximation used to decide whether a
/// navigation belongs to the service. Handles common two-label public suffixes.
fn registrable_base(host: &str) -> String {
    if host.is_empty() {
        return String::new();
    }
    if host.parse::<IpAddr>().is_ok() || !host.contains('.') {
        return host.to_ascii_lowercase();
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() <= 2 {
        return host.to_ascii_lowercase();
    }
    let last_two =
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]).to_ascii_lowercase();
    const SECOND_LEVEL: &[&str] = &[
        "co.uk", "org.uk", "com.au", "co.nz", "co.jp", "com.br", "co.in", "com.mx", "com.sg",
        "com.hk",
    ];
    if SECOND_LEVEL.contains(&last_two.as_str()) && parts.len() >= 3 {
        format!(
            "{}.{}",
            parts[parts.len() - 3].to_ascii_lowercase(),
            last_two
        )
    } else {
        last_two
    }
}

/// Google/Gmail wrap outbound links as `/url?q=<target>` (or `url=`/`u=`).
pub fn open_in_browser(app: &AppHandle, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| format!("Could not open the default browser: {error}"))
}

#[cfg(test)]
mod bounds_tests {
    use super::*;

    #[test]
    fn bounds_keep_fractional_geometry() {
        let bounds = Bounds {
            x: 220.25,
            y: 46.5,
            width: 812.5,
            height: 644.75,
        }
        .sanitized();

        assert_eq!(bounds.x, 220.25);
        assert_eq!(bounds.y, 46.5);
        assert_eq!(bounds.width, 812.5);
        assert_eq!(bounds.height, 644.75);
    }

    #[test]
    fn service_labels_map_back_to_ids() {
        assert_eq!(service_id_from_label("svc-abc-123"), Some("abc-123"));
        assert_eq!(service_id_from_label("main"), None);
        assert_eq!(service_id_from_label("svc-"), None);
    }

    #[test]
    fn bounds_sanitize_invalid_geometry() {
        let bounds = Bounds {
            x: f64::NAN,
            y: -12.0,
            width: 0.0,
            height: f64::INFINITY,
        }
        .sanitized();

        assert_eq!(bounds.x, 0.0);
        assert_eq!(bounds.y, 0.0);
        assert_eq!(bounds.width, 1.0);
        assert_eq!(bounds.height, 600.0);
    }
}
