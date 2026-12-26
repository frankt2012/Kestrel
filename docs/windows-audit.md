# Kestrel Windows architecture and feasibility audit

Audited on 2026-12-21 against Kestrel 0.2.0 (`7476abd`), Tauri 2.13.0,
Wry 0.58.2, and the WebView2 backend used by Wry on Windows.

## Verdict

A Windows port is **feasible without forking the product model**. The trusted
Tauri shell, config schema, workspaces, command palette, memory-governor state
machine, rolling backups, notifications/tray concepts, icon cache, and updater
plugin are largely portable. The UI shell is also portable once macOS-specific
window chrome and shortcut copy are abstracted.

It is **not a one-command cross-compile**. Today the Rust crate does not compile
for Windows, and a few Windows/WebView2 behaviors require real design work
rather than `#[cfg]` toggles:

1. **Unconditional Apple dependencies and macOS-only code** in
   `src-tauri/Cargo.toml`, `lib.rs`, and `power.rs` are immediate compile
   blockers.
2. **`Window::add_child` deadlocks on Windows** when called from a synchronous
   Tauri command or event handler. Most service activation paths in
   `commands.rs` are synchronous and must become async/worker-thread operations.
3. **Window chrome, drag regions, and full-bleed mode are macOS-specific**.
   Windows needs either a native frame or a custom frameless titlebar, plus a
   Windows implementation for `begin_window_drag` / the full-bleed drag area.
4. **Crash recovery has no Tauri hook on Windows.** Tauri's
   `on_web_content_process_terminate` is macOS/iOS-only and Wry 0.58.2 has no
   WebView2 `ProcessFailed` hook; we need a WebView2 COM hook.
5. **`background_throttling` is unsupported on Windows.** Live services may be
   throttled/suspended by WebView2 while hidden; we need a workaround and
   measurement.
6. **WebView2 named profiles provide data isolation** through the existing
   `profile_identifier`, but all views share one WebView2 environment/browser
   process. Memory behavior and crash isolation differ from WKWebView.
7. **Several OS integrations are stubs or macOS commands**: clipboard
   (`pbcopy`), reveal/open folder (`open`/`open -R`), power/lock events
   (`NSWorkspace`), taskbar badges (`set_badge_count` is unsupported on
   Windows), tray title, and single-instance handling.
8. **Release/updater plumbing is macOS-only** (`macos-latest`, universal Apple
   target, DMG checksums, Darwin-only `latest.json` entries). Windows needs an
   NSIS/MSI build, Windows updater artifacts, a merged `latest.json`, and
   optional Authenticode signing.

Product caveat: Windows uses **Chromium/Edge WebView2**, not WKWebView. The
service model stays the same, but memory-per-view, background behavior, media
gestures, and Google sign-in/User-Agent behavior must be re-measured rather
than assumed. Kestrel's memory advantage is narrower on WebView2 because the
browser process baseline is larger, though destroying individual service
views still releases renderer state.

## Tauri / Wry / WebView2 capability matrix

Verified against the vendored Tauri 2.13.0, Wry 0.58.2, and plugin sources.

| Capability | Windows support | Impact on Kestrel |
| --- | --- | --- |
| Tauri child webviews (`Window::add_child`, `unstable` feature) | Supported on desktop, **but deadlocks if created synchronously on the main thread**. Tauri docs call this out for Windows. | Main architectural blocker. Activation paths must run off the main thread and use `async` commands / worker threads. Keep `tauri` feature `unstable`. |
| `WebviewBuilder::profile_identifier` | Supported on Windows via WebView2 named profiles (requires WebView2 Runtime 101+). Profiles live inside the shared data directory. | Existing per-service `profile_id` can be reused for cookie/storage isolation. Auth popups must explicitly pass the same profile identifier. |
| `WebviewBuilder::background_throttling` | **Unsupported on Windows** (Tauri docs). | Live-policy views hidden for minutes may be throttled/suspended. Needs a WebView2 workaround (e.g. Web Locks script or browser args) and verification. |
| `on_download` / `DownloadEvent::{Requested, Finished}` | Supported via WebView2 `DownloadStarting` + `DownloadOperation.StateChanged`. Context-menu downloads go through the same `DownloadStarting` event. | Existing `on_download` handler can work on Windows. The macOS-only private context-menu delegate in `downloads.rs` is not needed there. Progress polling remains file-size based. Test destination overrides and URL matching. |
| `on_navigation`, `on_page_load`, `on_permission_request` | Supported. Mic/camera map to WebView2 permission requests. | Existing navigation sentinel, loading/URL events, and mic/camera allow-list are portable. Windows OS privacy settings can still deny devices. |
| Initialization scripts (`initialization_script`, `..._for_all_frames`) | Supported, but Tauri docs note **Windows runs initialization scripts in subframes as well**. | Unread/media/link scripts may execute in every iframe on Windows. Add top-frame guards where appropriate and test Gmail/iframes. |
| `on_new_window` + `WebviewWindowBuilder::window_features` | Supported on Windows. `window_features` shares the WebView2 **environment**, but does not carry the opener's profile name. | Current auth popup builder in `webviews.rs` must call `.profile_identifier(profile)` on Windows (or all platforms) so OAuth cookies stay in the service profile. Verify popup creation on the event thread. |
| `with_webview` / `PlatformWebview` | Supported. On Windows, `PlatformWebview::controller()` and `.environment()` expose WebView2 COM interfaces; `.inner()` is Apple-only. | Windows-specific hooks can reach `ICoreWebView2Controller`/`ICoreWebView2` through `controller()`. Requires Windows/WebView2 COM crates. |
| `on_web_content_process_terminate` | **macOS/iOS only.** No `ProcessFailed` hook in Tauri 2.13 or Wry 0.58.2. | Crash recovery must hook WebView2 `add_ProcessFailed` per view (and shell if desired) via `with_webview`, then feed the existing crashed-state UI. |
| Navigation gestures / mouse back-forward | Wry WebView2 has `SetIsSwipeNavigationEnabled(attributes.back_forward_navigation_gestures)` but Tauri 2.13 exposes no builder method for it; default is false. | Keep the existing macOS `allowsBackForwardNavigationGestures` code behind `cfg(macos)`. On Windows, set `ICoreWebView2Settings6::SetIsSwipeNavigationEnabled(true)` via `with_webview` or upstream a Tauri/Wry option. Test mouse X-buttons too. |
| `browser_accelerator_keys` | Windows-only. Defaults to `true` in WebView2/Wry. | Set `.browser_accelerator_keys(false)` for service views so WebView2 doesn't steal Ctrl+R/F/P and Kestrel menu accelerators work while a service has focus. Verify all shortcuts. |
| `set_zoom` | Supported via `ICoreWebView2Controller::SetZoomFactor`. | Portable (`webviews.rs` apply/zoom). |
| `clear_all_browsing_data` | Supported on Windows via `ICoreWebView2Profile2::ClearBrowsingDataAll`; older runtimes may error. | Existing "Clear data" flow works if WebView2 is current; verify profile scoping. |
| `proxy_url` | Wry adds `--proxy-server=` to WebView2 **environment** options. Tauri documents the builder feature primarily for macOS; all views in one data directory share the browser environment. | Per-service proxy cannot be isolated by WebView2 profile alone; it needs separate data directories/environments per proxy. Keep the stored field/documentation as-is for now or explicitly defer. |
| Context menus | WebView2 default context menus enabled by default in Wry. | Downloads from context menus route through `DownloadStarting`; the macOS ObjC class-injection module stays `cfg(target_os = "macos")`. |
| Tray | Supported. `icon_templated` falls back to a normal icon on Windows; `set_title` is **unsupported on Windows**. | Unread count cannot be shown in the tray title on Windows. Use tooltip/overlay icon instead. Supply a Windows-friendly tray icon (the current white template cutout is macOS-oriented). |
| Native menu | `AppHandle::set_menu` attaches the menu to Windows windows; `CmdOrCtrl` accelerators map to Ctrl. | macOS-only predefined items (`about`, `services`, `hide`, `hide_others`, `show_all`) and the app-menu structure should be simplified per platform. Test accelerators with a focused child WebView2 and whether the menu bar conflicts with a frameless custom titlebar. |
| Notifications (`tauri-plugin-notification`) | Supported via `notify-rust`/Windows toast. Click callbacks (`on_action`) work **only while the toast is on screen**, not from Action Center. Grouping/scheduling options are ignored; sound default is passed through. | Existing unread/download notices can work. `focus_service` must not run on the main thread if it activates a WebView2 child. Verify toast click payload (`extra.serviceId`) and installed-app AUMID behavior. |
| Autostart plugin | Supports Windows registry; `MacosLauncher` argument is ignored on non-macOS. | Init call still compiles and works; verify the exe path and settings label ("launch at login" -> platform wording). |
| Window state / dialog / opener / updater | Cross-platform. Updater supports Windows NSIS and MSI. | Updater manifest needs Windows target entries; open/reveal paths need Windows commands. |
| Single instance | Not built in. Official `tauri-plugin-single-instance` exists. | Add it, especially for Windows, so a second launch does not race the config and WebView2 profile data directory. |
| Dock/taskbar badge | `Window::set_badge_count` is **unsupported on Windows**; use `Window::set_overlay_icon` (Windows only). | `unread.rs` currently has a non-mac fallback to `set_badge_count`, which is a no-op at runtime. Generate an overlay icon for counts/dots or accept tray-only badges for the preview. |

## Compile blockers in the current source

1. **`src-tauri/Cargo.toml`**
   - `block2`, `objc2`, `objc2-foundation`, `objc2-web-kit`, and
     `objc2-app-kit` are unconditional dependencies. Move them under
     `[target.'cfg(target_os = "macos")'.dependencies]`.
   - Add Windows target dependencies for WebView2 process-failure hooks and
     Windows power/message integration (likely `webview2-com` and `windows` or
     `windows-sys`), plus `tauri-plugin-single-instance`.
   - Add target-specific description/package metadata if desired; current
     descriptions say macOS/WKWebView.

2. **`src-tauri/src/lib.rs`**
   - `.on_web_content_process_terminate(...)` on the Tauri builder is
     `#[cfg(any(target_os = "macos", target_os = "ios"))]`; must be cfg-gated or
     replaced by a platform helper.
   - `RunEvent::Reopen { .. }` is `#[cfg(target_os = "macos")]`; the `.run`
     match will not compile on Windows. Move it behind `cfg(target_os = "macos")`
     and provide Windows window-restore behavior via tray/single-instance.
   - `mod power;` is unconditional, but `power.rs` imports `objc2_app_kit`;
     make it a macOS module and add a Windows implementation.
   - `#[cfg(target_os = "macos")]` already guards `drag_strip` and
     `downloads::install_context_menu_downloads`; keep those guards.
   - `migrate::legacy_identifier()` runs unconditionally and uses macOS
     `~/Library` paths; make it macOS-only (or no-op elsewhere).
   - Tray install currently waits 3 seconds with an AppKit-specific comment and
     uses `run_on_main_thread`; Windows can install directly or keep the
     delayed thread as harmless, but the comment/logic should be split.
   - Add single-instance plugin registration and platform-specific setup.

3. **`src-tauri/src/power.rs`**
   - Entire file is AppKit `NSWorkspace` notification observers. Replace with
     `#[cfg(target_os = "macos")]` implementation plus a Windows module that
     emits the same `governor::PowerEvent` variants.

4. **`src-tauri/src/webviews.rs`**
   - `enable_navigation_gestures` is already `cfg(macos)` (objc2 only used
     there), and the private context-menu download module in `downloads.rs` is
     already `cfg(macos)`.
   - Everything else uses cross-platform Tauri APIs, but behavior needs Windows
     adaptations listed below.
   - `ensure()` holds the `webviews` mutex across `window.add_child(...)`; when
     moving creation off the main thread, avoid holding the lock during the
     blocking WebView2 creation call to prevent UI/state deadlocks.

## Behavioral work per area

### Service webview lifecycle (`src-tauri/src/webviews.rs`)

- **Make `add_child` off-main-thread safe.** All activation/preload/recreate
  callers must run on a worker/async thread on Windows; see command list below.
- **Configure the Tauri builder per platform:**
  - Keep `.background_throttling(...)` only for macOS/iOS (or accept it is
    ignored on Windows), and add a Windows Live-service workaround after
    measuring hidden behavior.
  - Add `.browser_accelerator_keys(false)` on Windows.
  - Keep `.profile_identifier(profile)` (works on Windows with named profiles).
  - `.accept_first_mouse(true)` is macOS-oriented; harmless if ignored.
  - Consider `initialization_script_for_all_frames` frame guards on Windows
    because Wry docs say Windows initialization scripts also run in subframes.
- **Auth popup profile:** in the `on_new_window` handler, pass the service's
  `profile_identifier` to the `WebviewWindowBuilder` (especially on Windows)
  so OAuth cookies land in the service profile. Verify `window_features` +
  builder creation on Windows does not deadlock from `NewWindowRequested`.
- **Crash recovery:** per service view, use `with_webview` +
  `PlatformWebview::controller()` to register WebView2 `ProcessFailed`. Map
  renderer crashed/exited kinds to `commands::handle_service_crash` and
  schedule recreation off the main thread. The current class-injection
  `_webView:contextMenuDidCreateDownload:` hook is not needed on Windows;
  WebView2 routes context-menu downloads through `DownloadStarting`.
- **Failure handling:** if `window.add_child` fails on Windows, surface the
  existing service creation error; ensure no stale lock/crashed flag remains.
- **Download progress:** file-size polling in `downloads.rs` is cross-platform;
  verify WebView2's started `Destination`/`ResultFilePath` exists early enough
  and that `Finished` URL matching works for redirects/blob downloads.

### Activation/deadlock refactor (`src-tauri/src/commands.rs`)

Tauri's own `add_child` docs say: on Windows, `add_child` deadlocks when called
synchronously from a command or event handler. Today these paths call
`webviews.activate`, `preload`, or `clear_data` while synchronous:

- `restore_session`
- `activate_service`
- `save_service` (activation/preload after save)
- `delete_service` (activates next service)
- `move_service_to_workspace`
- `delete_workspace` (calls `switch_workspace_impl`)
- `switch_workspace` / `switch_workspace_impl`
- `wake_service`
- `clear_service_data` (calls `ensure` via `clear_data`)
- `reload_service` / `reload_active_impl` (crashed view recreation)
- `switch_from_menu` and `focus_service` (called from menu/tray/notifications;
  `notifications.rs` currently wraps `focus_service` in `run_on_main_thread`,
  which makes the deadlock worse)
- `handle_window_focus` (window event handler may call `activate` when waking
  the active service after background suspension)
- `governor.rs` calls `activate` from its background thread (already off the
  main thread, but still verify no main-thread command waits on it).

Convert the Tauri commands to `async fn` (so Tauri runs them off the UI thread)
or schedule the activation work on a worker thread, and make
menu/tray/notification/window-event callbacks similarly dispatch activation off
the main thread. Window show/focus calls can stay on the main thread; only the
blocking WebView2 controller creation must be off it.

### Window chrome, drag, and full-bleed

- `src-tauri/tauri.conf.json` has `titleBarStyle: "Overlay"`,
  `hiddenTitle`, `trafficLightPosition`, and `acceptFirstMouse`. Tauri only
  applies these on macOS (`runtime-wry` cfg blocks them); on Windows the
  window currently keeps `decorations: true`. Tauri supports an automatically
  merged platform config file: **`src-tauri/tauri.windows.conf.json`**.
- Choose one Windows chrome strategy:
  1. **Native titlebar (faster preview):** keep `decorations: true`; adapt the
     HTML topbar/sidebar spacing instead of reserving 78px for traffic lights;
     hide/disable full-bleed under the native titlebar or accept it is
     macOS-only initially. Native window controls, menu bar, and snap work.
  2. **Frameless custom chrome (parity):** set `decorations: false` in
     `tauri.windows.conf.json`, add HTML min/max/close buttons, implement drag
     via Tauri `start_dragging`/`toggle_maximize` (or Rust `window.start_dragging`),
     and handle full-bleed top drag with a Win32 `WM_NCHITTEST` hit-test or
     transparent overlay. Resize edges and Windows 11 Snap Layouts need testing.
- `src-tauri/src/drag_strip.rs` is entirely AppKit. The current non-mac
  branches in `commands.rs` (`set_drag_strip`, `begin_window_drag`) are no-ops,
  so topbar dragging does not work on Windows today. Add a Windows
  implementation (or use Tauri's built-in drag region / `start_dragging`).
- Frontend: `.traffic-gap` (78px, 72px narrow), `.titlebar-drag`,
  `FULL_BLEED_RAIL_WIDTH = 92`, topbar/sidebar layout, and the mousedown
  `[data-drag-region]` handler all assume macOS chrome. Add a platform class
  to the shell and branch layout/labels.

### Native OS integration

- **Clipboard:** `commands.rs::copy_diagnostics` and
  `write_clipboard` (used by `copy_active_url`) shell out to `pbcopy`; the
  non-macOS path of `write_clipboard` returns "implemented for macOS only".
  Use a cross-platform clipboard crate/plugin or `clip.exe` on Windows.
- **Reveal/open folders:** `downloads.rs::DownloadManager::reveal` uses
  `open -R`; `commands::open_config_folder` and `open_downloads_folder` use
  `open`. Use Tauri opener plugin (`reveal_item_in_dir`/`open_path`) or Windows
  `explorer.exe` (`explorer /select,<path>`, `explorer <dir>`), and change
  "Finder"/"Show in Finder" wording per platform.
- **Diagnostics:** `commands.rs::diagnostics_text` calls `sw_vers` and prints
  a "macOS:" line. Replace with platform-aware OS/version reporting.
- **Power/lock events:** implement Windows `power.rs` equivalent: suspend/resume
  (`WM_POWERBROADCAST` or `PowerRegisterSuspendResumeNotification`) and session
  lock/unlock (`WM_WTSSESSION_CHANGE` / `WTSRegisterSessionNotification`) via
  the main HWND/Win32 message hook, feeding `governor::handle_power_event`.
  Sleep/lock hibernation is a core memory-governor feature and should not be
  left out of the preview.
- **Taskbar badge:** `unread.rs::update_dock_badge` calls
  `set_badge_count`, which is unsupported on Windows. Use
  `Window::set_overlay_icon` with a generated count/dot icon, or temporarily
  rely on tray tooltip and hide/label the setting as Dock-only.
- **Tray:** `tray.rs` uses `icon_templated` (falls back to plain icon on
  Windows) and `set_title` (unsupported on Windows). Provide a Windows tray
  icon asset and use tooltip/overlay for counts. Left-click menu behavior is
  supported. Verify tray restore path when all windows are hidden.
- **Notifications:** verify Windows toast clicks carry `serviceId`, work while
  the toast is on screen, and restore/focus Kestrel without deadlocking. The
  plugin ignores grouping/scheduling options on desktop; `sound("default")`
  needs a Windows check.
- **Single instance:** add `tauri-plugin-single-instance` and focus the main
  window on a second launch; avoid two processes sharing the WebView2 data
  directory and config.
- **Icons:** `icons.rs::write_icon` uses macOS `sips` to convert ICO/ICNS to
  PNG; `sips` does not exist on Windows. Either serve `.ico` directly to the
  WebView (supported by Chromium), convert with the Rust `image` crate, and
  treat ICNS as macOS-only. The frontend file input currently accepts only
  `.png,.svg,.icns` and validation rejects `.ico`; add `.ico` on Windows.
- **UA presets / Google:** `config.rs::UA_SAFARI` and `UA_CHROME` are macOS
  strings; templates default to `uaPreset: "chrome"`. WebView2 is Chromium, so
  map presets per platform (e.g. Chrome Windows/Edge on Windows instead of
  Macintosh UA strings), rename UI labels ("Safari macOS"/"Chrome macOS"),
  and re-test Google account sign-in (embedded WebView2 policy may differ from
  WKWebView). Update the Google notice/copy and `main.ts` messages accordingly.
- **Settings/copy:** `index.html` has hardcoded `⌘` shortcut hints, "Option",
  "Show in Finder", "traffic lights", "macOS memory guard", "Dock", "WKWebView",
  "macOS system proxy", and Windows lacks an ICO file option. Add a platform
  descriptor from Rust (e.g. `platform` in Snapshot or a small command), apply a
  `platform-windows` class, and use `Ctrl`/`Alt`/`Show in Explorer`/`Taskbar`
  strings on Windows. `main.ts` also hardcodes `⌘` index hints, `Option+↑/↓`
  titles, "Show in Finder", and WKWebView/Safari wording. The existing
  `Cmd+K` handler already accepts `metaKey || ctrlKey`; menu accelerators use
  `CmdOrCtrl`.
- **Fonts/CSS:** add `"Segoe UI"` to the font stack; adapt traffic-light gap
  and full-bleed rail width for the chosen Windows chrome. No
  `-webkit-app-region` dependency was found; drag uses custom mousedown +
  `data-drag-region`.

### Memory governor and background behavior

- `governor.rs` uses `sysinfo` memory stats and portable state logic; the 12/7/4%
  thresholds should be recalibrated after measuring WebView2's baseline browser
  process and per-view renderer memory.
- Live services need a Windows strategy to avoid suspension when hidden
  (Web Locks or WebView2 browser args/visibility policy), while Manual/Periodic
  behavior should remain unchanged.
- `webviews.rs::ensure` uses `background_throttling`; on Windows this is
  ignored, so do not rely on it for Live behavior.
- `unread.rs` polls via `eval` through Tauri; verify eval/URL/clear data works
  across hidden WebView2 controllers and after restore/wake.

### Build, CI, and release

- **`src-tauri/tauri.windows.conf.json`** (automatic Tauri platform config):
  configure `bundle.windows.webviewInstallMode` (default
  `DownloadBootstrapper`; consider `EmbedBootstrapper` or `OfflineInstaller`),
  `minimumWebview2Version` (101+ for named profiles; test required version),
  `bundle.windows.nsis`/`wix`, and window `decorations` if choosing frameless
  chrome. Keep `.ico` in bundle icons (already present). Update
  short/longDescription for cross-platform.
- **Installers:** choose NSIS (simplest updater path and usual free Windows
  choice) or MSI; avoid shipping both in the first preview unless needed. Tauri
  requires Windows host for NSIS/MSI bundling and produces
  `*-setup.exe`/`.nsis.zip` + updater artifacts.
- **Updater manifest:** `latest.json` must gain Windows platform entries. The
  updater plugin looks up `{os}-{arch}-{installer}` first and falls back to
  `{os}-{arch}` (`windows-x86_64-nsis` / `windows-x86_64`). Do not let separate
  CI jobs overwrite each other's `latest.json`: either build in one job, use a
  combine job that merges Darwin + Windows platform objects, or generate the
  manifest explicitly from both signatures.
- **CI:** add a `windows-latest` job to `.github/workflows/ci.yml` (frontend
  build, `cargo fmt`, clippy, tests) early so Windows compile drift is caught.
- **Release workflow:** add a Windows build job (Windows x64 first; ARM64 later)
  to `.github/workflows/release.yml`, upload installer/updater artifacts and
  include Windows hashes in `SHA256SUMS.txt`. Authenticode signing/SmartScreen
  is optional for an internal preview but strongly recommended for public
  distribution (separate certificate/secret, not macOS Developer ID).
- **Docs:** update `README.md`, `docs/release.md`, Gatekeeper/SmartScreen
  instructions, platform support table, and config paths (`%APPDATA%` on
  Windows vs `~/Library/Application Support` on macOS).

## Priority implementation map

| Priority | Files / areas | Work |
| --- | --- | --- |
| P0 | `src-tauri/Cargo.toml`, `lib.rs`, `power.rs` | Target-gate Apple crates/modules; remove/guard macOS-only builder APIs and `RunEvent::Reopen`; get Windows compile + CI check green. |
| P0 | `commands.rs`, `menu.rs`, `notifications.rs`, `tray.rs`, `webviews.rs` | Move all WebView2 child creation off the main thread; convert sync activation commands to async/worker-safe paths; guard menu/tray callbacks. |
| P0 | `webviews.rs` | Windows `add_child` integration smoke test; pass profile identifier to auth popup; set `browser_accelerator_keys(false)`; verify bounds/hide/show/zoom/reload/clear data. |
| P0 | `tauri.windows.conf.json`, `drag_strip.rs`, `commands.rs`, `index.html`, `main.ts`, `styles.css` | Decide native vs frameless chrome; implement dragging/full-bleed hit-test or disable full-bleed on preview; add platform labels/class and Windows shortcut copy. |
| P1 | `downloads.rs`, `commands.rs`, `icons.rs` | Windows reveal/open folder, clipboard, diagnostics, ICO handling; verify WebView2 downloads and progress. |
| P1 | `power.rs` (Windows module), `unread.rs`, `tray.rs` | Sleep/lock events, taskbar overlay/tray icon, Windows notification/tray behavior, single-instance plugin. |
| P1 | `webviews.rs` + Windows COM deps | WebView2 `ProcessFailed` crash recovery hook and off-main recreation. |
| P1 | `webviews.rs` / `config.rs` | Windows UA presets / Google sign-in test / copy updates; Live background-throttling workaround. |
| P2 | `governor.rs` | Recalibrate memory thresholds after measuring WebView2 processes. |
| P2 | `.github/workflows/*`, `docs/*`, `tauri.windows.conf.json` | Windows NSIS build, updater manifest merge, Authenticode signing, docs. |

## Recommended feasibility spike (before full port)

Start on a Windows 11 x64 VM or physical machine, not by guessing from macOS.

1. **Compile scaffold:** target-gate Apple deps/modules, add `tauri.windows.conf.json`
   and a `windows-latest` CI compile job. Build an NSIS installer with `npm run tauri build`.
2. **Minimal shell + child view:** launch a basic Windows window, add a
   `WebviewBuilder` child on a worker thread, load a test page, confirm bounds,
   hide/show, zoom, reload, and clear-data.
3. **Validate the risky pieces in one spike build:**
   - Per-service `profile_identifier` isolation with two test services on the
     same site (separate cookie/localStorage state).
   - Memory footprint of 1 active + 2 inactive views; destroy/hibernate and
     confirm renderer memory drops.
   - Hidden Live-view behavior after >5 minutes; test Web Locks/browser-args
     workaround.
   - Right-click Download Image/File and normal downloads; verify Downloads
     panel, collision naming, and Show in Explorer.
   - Auth popup: create service with `https://accounts.google.com`/mock OAuth
     flow; confirm popup shares service profile and closes back to the service.
   - Kill the WebView2 renderer from Task Manager; confirm `ProcessFailed`
     hook fires and the existing "Needs reload" UI can recreate the view.
   - `Ctrl+R`, `Ctrl+[`, `Ctrl+]`, `Ctrl+K`, `Ctrl+1..9` while a service view
     has focus; test menu accelerators vs WebView2 browser shortcuts.
   - Native vs frameless titlebar spike: drag, double-click maximize, full-bleed
     top strip, window resize, tray restore.
4. **OS integration smoke test:** clipboard copy URL/diagnostics, open config
   and Downloads folders, sleep/lock power events, notification click-to-focus,
   autostart, second-instance launch, tray menu.
5. **Release smoke test:** NSIS installer on a clean VM, WebView2 bootstrapper
   behavior, updater signature verification, and a `latest.json` containing both
   macOS and Windows entries.

Rough effort: **1 week spike**, then roughly **3–5 weeks for a core Windows
technical preview** and **another 2–4 weeks** for OS integration, chrome
polish, packaging/signing, and updater testing. The first preview should focus
on core service hosting, workspaces, memory governor, downloads, notifications,
tray, and updates; Touch ID-equivalent app lock (Windows Hello), Windows ARM64,
and advanced proxy support can follow.

## Open decisions to settle before coding the port

- Native Windows titlebar for speed vs frameless custom chrome for Kestrel
  visual parity (affects `tauri.windows.conf.json`, `drag_strip.rs`, CSS, and
  frontend controls).
- Whether to ship Windows with a temporary reduction (e.g. no full-bleed under
  a native titlebar, no taskbar count badge) or wait for full parity.
- NSIS-only vs MSI/NSIS for the first preview; WebView2 bootstrapper vs offline
  installer.
- Upstream WebView2 `ProcessFailed` / navigation-gesture hooks into Tauri/Wry
  or keep a Kestrel-local Windows COM module.
- Windows UA preset mapping and whether to keep the "Safari macOS" identity for
  Google services or split presets by platform.
- Authenticode certificate budget/timing for public Windows distribution.

## Implementation progress on `windows-port`

The first spike milestone is now implemented and exercised on a Windows 11
ARM64 VM (200% display scaling, WebView2 Runtime 159, Node 22, Rust stable,
MSVC ARM64 toolchain). This is still a development build via
`tauri build --no-bundle`; installers and the Windows release workflow are not
yet wired up.

### Completed and verified

- **Compile scaffold + Windows config:** Apple-only crates/modules are
  target-gated; Windows dependencies (`webview2-com`, `windows`, single-instance
  plugin) are in place. `src-tauri/tauri.windows.conf.json` keeps the native
  Windows title bar/menu and sets `additionalBrowserArgs` plus the minimum
  WebView2 version (`101.0.1210.39` for named profiles).
- **Off-main-thread child views:** service activation and menu/tray/power
  paths create WebView2 children on worker threads instead of the UI thread.
- **Remote-page hardening / Tauri detection:** service webviews and auth
  popups no longer expose Tauri's bootstrap globals or IPC bridge. A small
  vendored `tauri-runtime-wry` patch (`vendor/README.md`) strips Tauri/plugin
  initialization scripts and skips Wry's IPC handler for views that carry a
  marker script as their first custom script; Kestrel adds that marker to every
  service view and auth popup, while the main shell keeps full Tauri IPC. An
  isolated macOS test build confirmed a service page sees
  `{isTauri: "absent", internals: "undefined", ipc: "undefined"}` (and the same
  in an auth popup) while the shell UI and popup still work normally. This
  fixes Proton Mail's late-2026 `9200 INBOX_DESKTOP_TRIAL_END` paywall error
  for free accounts: Proton's web client treats any Tauri window with
  `window.isTauri` as its own desktop app, picks the desktop client ID, and
  rejects new free-account logins. Proton works with a custom ChromeOS UA as
  an interim workaround, but after this fix the service can go back to Safari
  or Default WebKit.
- **Named profile isolation:** two probe services on the same origin keep
  separate `localStorage` / cookie state (`alpha` vs `beta`) via WebView2
  named profiles. Auth popups receive the opener's profile identifier; a
  popup opened from the `alpha` service displayed `stored tag: alpha` in the
  managed "Sign in" window, confirming profile sharing on Windows.
- **Crash recovery:** a WebView2 `ICoreWebView2::add_ProcessFailed` hook maps
  renderer/browser exits into the existing crashed-service state and recreates
  views off the callback thread. Killing a service renderer marked only that
  service "Needs reload"; selecting it recreated the renderer with its profile
  intact. The main shell also installs the hook and reloads itself.
- **Keyboard shortcuts:** `Ctrl+1..9`, `Ctrl+R`, `Ctrl+[`/`]`,
  `Ctrl+Shift+H`, `Ctrl+K`, `Ctrl+B`, `Ctrl+N`, `Ctrl+Shift+D`, `Ctrl+W`, and
  `Ctrl+Q` work while a service WebView2 (or the shell) has focus. They are
  handled through WebView2's per-controller `AcceleratorKeyPressed` event and
  marked handled. Ctrl+N is reserved by WebView2 before that event fires, so
  service pages also get a small document-created bridge that routes Ctrl+N
  through the existing `webdeck.invalid` sentinel to open Add Service (the
  only action exposed through that bridge). This is not a global low-level
  hook: an initial
  `WH_KEYBOARD_LL` implementation compiled and worked, but Windows Defender
  flagged the custom test executable as `Trojan:Win32/Bearfoos.B!ml` and
  quarantined it, so that approach was discarded. Modifier state is tracked
  from WebView2 key events as a fallback for synthetic input (with a short
  expiry) and ORed with `GetAsyncKeyState` for real hardware.
- **Memory footprint (initial measurement):** with the shell plus one active
  service on the 8 GB ARM64 VM, Kestrel used ~37 MB working set; the WebView2
  browser process ~124 MB, GPU process ~130 MB, two utilities ~42 + 22 MB, and
  the two renderers (shell + service) ~109 + 65 MB — roughly 528 MB total. The
  memory governor's 12/7/4% thresholds are unchanged; a multi-service profile
  and a Windows-specific threshold review are still open.
- **Power/session hooks:** a message-only window registers
  `WM_POWERBROADCAST` (suspend/resume via `PBT_APMSUSPEND` /
  `PBT_APMRESUMEAUTOMATIC`, display state via `GUID_CONSOLE_DISPLAY_STATE`)
  and `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK`).
  Events queue to a governor worker thread. Posting synthetic suspend, resume,
  lock, and unlock messages to the window produced renderer counts
  `3 -> 1 -> 2 -> 1 -> 2` (shell + two loaded services, then only the shell,
  then shell + active service), confirming the governor's hibernate/wake path
  runs without deadlocking. Real OS sleep/display-off transitions were not
  exercised on this VM.
- **Background timers:** every WebView (main, service children, and auth
  popups) passes the same browser arguments:
  `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-timer-throttling --disable-backgrounding-occluded-windows --disable-renderer-backgrounding`.
  The running browser process command line was verified to contain these
  flags. All WebView environments sharing the user-data directory must use
  identical arguments; a mismatch would make WebView2 refuse to create the
  next environment. A hidden Live-service soak test (a probe page incrementing
  its title every 2 seconds while covered by other windows) reached 71 unread
  updates over ~2.2 minutes, confirming hidden timers keep running with these
  arguments. Longer multi-hour socket/media soak testing is still advisable.
- **Unread polling / taskbar badge:** WebView2 runs document-created scripts
  in a DOM where `document.documentElement` (and `<title>`) may still be
  absent; the unread observer previously threw on `headObserver.observe(null)`
  and never reached its interval, so every page reported `{count:0}`. The
  observer and spellcheck script now tolerate document-start DOM absence, and
  unread counts are picked up correctly from titles on Windows. Taskbar
  unread badges are implemented with `Window::set_overlay_icon` and a generated
  32×32 count/dot icon (replacing the unsupported `set_badge_count`); the path
  was exercised with a live hidden service reporting `(2)`. Tray icon on
  Windows uses the colored app tile and keeps the count in the tooltip.
- **Downloads:** `DownloadStarting` plus file-size polling saved a
  probe-downloaded file to `C:\Users\frank\Downloads\sample-kestrel.txt`
  (3300 bytes) with the expected filename. Reveal/open use
  `explorer.exe /select,` and `explorer.exe`; clipboard uses `clip.exe`.
- **Single instance / close-to-tray:** a second launch of the exe while Kestrel
  was running exited 0 and left one `kestrel` process, with the plugin callback
  showing and focusing the main window. Pressing Ctrl+W (or closing the window)
  hid Kestrel while keeping the process and WebView2 runtime alive; launching a
  second instance restored the hidden window.
- **Launch at login:** toggling `launchAtLogin` on Windows added
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Kestrel` pointing at
  the running executable; turning it off removed the Run entry.
- **Windows menu layout:** Windows now gets a conventional
  File / Edit / View / Services / Window / Help menu bar instead of the macOS
  app menu. Exit lives under File (custom `quit` event), Help contains Check for
  Updates, and Fullscreen uses a custom window handler because muda's
  predefined fullscreen item has no Windows implementation.
- **NSIS installer:** `tauri.windows.conf.json` selects NSIS only with the
  embedded WebView2 bootstrapper. The ARM64 VM built
  `Kestrel_0.2.0_arm64-setup.exe` (~4 MB); silent install exited 0, created
  `%LOCALAPPDATA%\Kestrel\kestrel.exe` plus uninstaller, Start Menu/Desktop
  shortcuts, and the Uninstall registry entry. The installed executable
  launched and loaded the probe services with the Windows menu layout.
- **Windows release workflow:** `.github/workflows/release.yml` now has a
  `windows` job after `macos` (serialized so tauri-action merges `latest.json`
  without races), builds the x64 NSIS installer with updater artifacts enabled,
  prefers NSIS in the updater manifest, and uploads Windows checksums that a
  final `checksums` job combines with the macOS hashes into `SHA256SUMS.txt`.
  The release workflow has not yet been exercised end-to-end by a tag. A local
  release-config build on the VM with a temporary signing key confirmed the
  Tauri 2.13 updater artifact shape on Windows: the NSIS `setup.exe` plus
  `setup.exe.sig` (the v2 updater installs the NSIS executable directly; no
  legacy `.nsis.zip` wrapper is produced).
- **Windows UI/copy:** snapshots now carry `platform`; the shell adds a
  `platform-windows` class, swaps shortcut hints to `Ctrl+`/`Shift+`/`Alt`,
  uses Windows wording (`Show in Explorer`, `taskbar`, `WebView2`, `Start with
  Windows`), hides the macOS traffic-light gap, and adapts UA preset labels.
  On Windows, both the `safari` (Gmail/Google templates) and `chrome` presets
  resolve to a plain Windows desktop Chrome User-Agent without the `Edg/`
  token; the Google notice recommends the Chrome preset. ICO files are now
  accepted by the icon picker and cached directly on Windows (no `sips`).
- **CI:** `.github/workflows/ci.yml` now runs the frontend build, fmt, clippy,
  and Rust tests on both `macos-latest` and `windows-latest`, and triggers on
  `windows-port` pushes.

### Still open for the full port

- Auth popup end-to-end OAuth/profile-sharing test (profile sharing itself is
  verified); notification click callback on Windows. Toast banners were not
  visible in the VM screenshot even though Windows Settings showed
  Notifications On, Do Not Disturb Off, `WpnService` running, and
  `ToastEnabled=1`; a raw WinRT `ToastNotification` with the same AUMID also
  produced no visible banner, so this looks like a VM/OS toast-display policy
  issue rather than Kestrel-specific, but still needs verification on a real
  Windows desktop. Tray menu interaction and visual check of the overlay icon
  on a visible taskbar; real sleep/display-off hardware test.
- Multi-minute hidden Live-service soak test and memory measurement per
  WebView2 service (the Windows memory-governor thresholds are still the macOS
  12/7/4% defaults).
- End-to-end signed Windows release/updater test (installer build is verified
  on the ARM64 VM; x64 runtime/packaging and updater install/signature
  verification still need a real release run). Windows CI compiles/tests on
  x64 and builds the NSIS ARM64 installer locally on the VM.
- Simplify the native menu for Windows (the current menu borrows macOS
  predefined items) and decide whether to keep the native title bar or build a
  frameless custom chrome; the first spike uses the native title bar with the
  existing HTML toolbar below it.
- Re-test Google account sign-in with WebView2's real policy behavior;
  client hints may still identify the embedded engine even with a Chrome UA.
