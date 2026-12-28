<div align="center">

<img src="src-tauri/icons/kestrel-source.png" width="112" alt="Kestrel app icon" />

# Kestrel

**All your web services, one quiet window.**

A native macOS workspace for the web apps you live in — Gmail, Discord, Slack,
WhatsApp, Notion, and anything else with a URL — built with **Tauri v2**,
**Rust**, and Apple's **WKWebView**.

[![Download for macOS](https://img.shields.io/badge/Download-macOS%20universal-0a84ff?logo=apple&logoColor=white)](https://github.com/frankt2012/Kestrel/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-2ea44f.svg)](LICENSE)
[![Built with AI](https://img.shields.io/badge/built%20with-AI%20assistance-8b5cf6.svg)](#ai-assistance)

![Kestrel with an empty workspace](docs/screenshots/01-empty-state.png)

</div>

## Download

The latest build is a **universal macOS app** for Apple Silicon and Intel Macs.
It requires **macOS 14 Sonoma or newer**.

**[Download the latest DMG from Releases →](https://github.com/frankt2012/Kestrel/releases/latest)**

1. Open the DMG and drag **Kestrel** into **Applications**.
2. Launch it. This build is **not notarized yet**, so macOS may block the first
   launch: right-click the app, choose **Open**, then confirm. Alternatively:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Kestrel.app
   ```
3. Click **+** and pick from 436 service presets — or paste any URL.

> Kestrel 0.2.2 is ad-hoc signed. A Developer ID-signed and notarized build is
> planned. Auto-updates use a separate minisign key and are verified before
> installation.

## Why Kestrel?

- **Real isolation, not tabs.** Every service runs in its own native WKWebView
  with its own cookie store, cache, and User-Agent. Gmail, WhatsApp Web, and
  Google Messages see a normal Safari-class browser instead of an embedded one.
- **Light on memory.** A memory governor hibernates idle services, protects
  media calls, and respects macOS memory pressure, so a dozen services do not
  cost a dozen Chromiums.
- **Keyboard first.** `⌘K` Quick Switch, `⌘1`–`⌘9` service jumps, and a compact
  icon rail keep everything one keystroke away.
- **Natural navigation.** Two-finger swipe gestures and mouse back/forward side
  buttons move through each service's history natively.
- **A real Mac app.** Native notifications, Dock badges, a menu-bar tray, launch
  at login, window-state restore, and a global Do Not Disturb window.
- **Yours.** No accounts, no telemetry, no cloud sync. Configuration, cookies,
  and per-service data stay on your Mac, with JSON backup and restore built in.

## Screenshots

### Add a service from 436 presets, or paste any URL

![Add service dialog with presets](docs/screenshots/02-add-service.png)

### Switch with ⌘K

![Quick Switch command palette](docs/screenshots/03-command-palette.png)

### Keep every service in one window

![Kestrel with three services](docs/screenshots/04-services.png)

### Tune appearance, memory, and notifications

![Kestrel settings](docs/screenshots/05-settings.png)

## Features

- Per-service **native WebKit views**, isolated cookie stores, and User-Agent
  presets (Safari, Chrome, Firefox, Edge, or a custom string).
- **Live / Periodic / Manual** policies, idle hibernation, startup hibernation,
  LRU limits, media-aware guards, and a memory-pressure governor.
- **Workspaces** with previous-workspace hibernation.
- **Quick Switch** (`⌘K`) with recents, unread, sleeping state, and actions
  (Do Not Disturb, workspace switches, Settings, hibernate inactive, updates,
  and more).
- **Native notifications**, unread title detection, sidebar and Dock badges,
  per-service mute, and scheduled or global **Do Not Disturb**.
- **Menu-bar tray**, launch at login, close-to-tray behavior, and persistent
  window size/position.
- **Custom CSS and JavaScript** per service, zoom, spellcheck,
  external-link handling, and per-service data clearing.
- **Downloads panel** in the sidebar with live size/status, a badge while
  transfers are active or unseen, completion notifications, and **Show in
  Finder** for recent files. Files save to `~/Downloads` with collision-safe
  names that keep their extension.
- **Backup & restore** of services, workspaces, and settings as JSON, plus
  diagnostics and config-folder shortcuts.
- **Signed auto-updates** from GitHub Releases with download progress and
  relaunch.

## AI assistance

Kestrel was built with substantial **AI assistance**. Its architecture, Rust
backend, TypeScript shell, tests, documentation, and product design were
developed in collaboration with AI coding agents under human direction and
review. The project is maintained and tested by a human; issues and pull
requests are welcome.

## Cross-platform roadmap

Kestrel is macOS-only today because it is built directly on Apple's WKWebView.
**Windows and Linux versions are planned for the future.** They will need a
different webview layer, but the shell, service model, memory governor,
workspaces, and settings are designed to carry over. There is no release date
yet.

The cross-platform milestone will also include a **graphics performance and
energy pass**. That means validating GPU acceleration and hardware video decode
on WebView2 and WebKitGTK, profiling canvas/WebGL workloads and high-refresh
displays, and providing a documented software-rendering fallback for Linux
driver configurations that cannot use the GPU path. This is platform tuning,
not a user-facing “GPU acceleration” feature: on macOS, WebKit already renders
through its GPU process, Core Animation, and Metal.

## License

Kestrel is released under the **MIT License**. See [LICENSE](LICENSE).

---

## Requirements

| Tool | Version |
| --- | --- |
| macOS | 14 Sonoma or newer (per-service WebKit profiles use macOS 14 APIs) |
| Xcode Command Line Tools | `xcode-select --install` |
| Rust | stable (edition 2021; tested with 1.99) |
| Node.js | 20.19+ or 22.12+ (tested with 26) |
| Tauri CLI | 2.13 (`cargo install tauri-cli --version "^2" --locked`) |

WebKit ships with macOS; there is no Chromium or Electron runtime to download.

---

## Quick start

```bash
# From the repository root

npm install

# One-time: install the Tauri CLI if `cargo tauri` is unknown
cargo install tauri-cli --version "^2" --locked

# Run the app (Vite dev server + native window)
cargo tauri dev
```

`cargo tauri dev` runs `npm run dev` (Vite on port `1420`) and then builds and
launches the Rust app. The first build compiles the Tauri dependency tree and
can take a few minutes; later launches are incremental.

Alternative, if you prefer the npm CLI:

```bash
npm run tauri dev
```

Production bundle:

```bash
cargo tauri build
```

This produces `target/release/bundle/macos/Kestrel.app` and a DMG.
See **Packaging a DMG** below for universal builds, signing, notarization, and
WKWebView caveats.

---

## What you can do

- Resize or collapse the left sidebar; the width and collapsed state persist.
  The window's size, position, and maximized state persist across launches too,
  so a window stretched to fit Gmail or another service reopens at that size.
- Closing the window **hides Kestrel instead of quitting**. Live/Periodic
  services, badges, and notifications keep running; click the Dock icon (or
  reopen the app) to show the window again. Use **⌘Q** or the app menu to quit.
- The sidebar starts as an **icon-only rail** so the service view gets the
  space. Toggle it with the **Collapse/Expand** row at the bottom of the
  sidebar, or **⌘B**. The rail keeps service icons, unread badges, add, Memory,
  and Settings buttons; labels appear only when expanded.
- Drag anywhere on the top bar (including the Kestrel wordmark and the empty
  space in the URL pill) to move the window. The URL text itself is the copy
  control. When a full-bleed service hides the top bar, the page fills the
  window to the very top edge and a transparent full-width drag strip over the
  top 28 px still moves the window (double-click zooms). The first click on an
  inactive window is accepted, so controls respond immediately after switching
  apps.
- Back, Forward, Reload, Home, Copy URL, and Open in default browser from the
  compact top bar. Reload spins its icon while a page is loading.
- Add, edit, delete, and drag-reorder services — grab an icon in the compact
  rail or a row in the expanded sidebar and drop it where you want. The
  right-click menu also has **Move up** / **Move down**, and **Option+↑/↓**
  reorders the focused service. Everything is saved to a JSON config file.
- Pick a User-Agent preset per service: **Default WebKit**, **Safari macOS**,
  **Chrome macOS**, or a **custom** string.
- Switch services with **⌘1 … ⌘9** and reload with **⌘R** even while a service
  page has focus.
- Searchable quick-add catalog of **436 Ferdium recipes**: WhatsApp, Google
  Messages, Telegram, Slack, Discord, Gmail, Notion, Jira, Nextcloud, and more.
  Entries needing a team or self-hosted server URL are marked **URL** and ask
  for it instead of guessing.
- Each visited service keeps its own WebKit profile, so logins survive restarts
  and two accounts on the same site do not collide.

Stage 2 additions:

- **Hibernate / wake** any service from its sidebar moon button or right-click
  menu. Hibernation destroys the native WebKit view; clicking the sleeping
  service (or **Wake service**) reloads it with the same profile.
- **Auto-hibernate** services that have been inactive for the configured idle
  timeout (presets from 10 seconds to 1 hour; default 30 minutes).
- **Suspend in the background** (optional): after 30 seconds without focus,
  every service view is unloaded. This covers minimized windows, app hiding,
  and display sleep, since all three resign the window's focus. The active
  service is reloaded when Kestrel returns.
- **Mute** a service from its context menu. Muted services are excluded from
  the aggregated Dock badge and are marked with a speaker-off icon.
- **Custom icons**: automatic favicons, a custom image URL, or a local
  PNG/SVG/ICNS file. Everything is cached in the app data folder.
- **Unread badges** parsed from each page's title (`(3) Gmail`, `[5] Slack`,
  `* Slack`, `• Discord`) shown on the sidebar icon and optionally aggregated
  onto the macOS Dock icon.
- **Settings** for auto-hibernation, idle timeout, background suspension, and
  Dock badge aggregation.

Stage 3.1 additions:

- **Live / Periodic / Manual** wake policy per service. Live keeps WebKit
  running while hidden; Periodic wakes one service at a time for a short
  badge/notification poll; Manual sleeps until opened (the default).
- **Last-URL restore**, so waking resumes the last page instead of the home URL
  when possible.
- **LRU cap** on hidden views, with pinned, media-playing, and Live services
  protected.
- **Media guard**: audio/video playback (calls, music, video) prevents
  hibernation.
- **macOS memory guard** at 12%, 7%, and 4% available memory, with a cooldown
  and a pause while asleep or locked.
- **Memory governor view** showing memory level, loaded/sleeping counts, LRU
  rank, policy, media state, and sleep reasons.
- **Hibernate on startup** and macOS sleep/lock/session-switch handling.
- **Icon-only sidebar rail** by default, with an expand button and persisted
  width/state, giving the service view more room.
- **Hide navigation bar** per service, from the service editor or its
  right-click menu. The shell toolbar collapses to a compact 32 px strip with
  the traffic lights, brand, and sidebar toggle; back, forward, reload, and home
  remain available from the menu and keyboard shortcuts.

Stage 3.2 additions:

- **Quick Switch / command palette (`⌘K`)**: a fuzzy-search palette over
  service names, hosts, and app actions. Services start with your persisted
  recents order and show unread badges, policy, and whether each is active,
  awake, sleeping, or idle; actions include Do Not Disturb, hibernating
  inactive services, switching workspaces, opening Settings or Workspaces,
  adding a service, the Memory view, toggling the sidebar, and checking for
  updates. Enter wakes/switches services or runs the selected action; the
  existing LRU/memory governor still bounds loaded views.
- **Native macOS notifications** when a loaded service's unread count rises or
  a new dot appears. Clicking a notification brings Kestrel forward and
  switches to that service. Muted services and the scheduled DND window are
  skipped.
- **Scheduled Do Not Disturb**: set a daily window in Settings, including
  overnight ranges. Badges keep updating while notifications are suppressed.
- **Custom unread badges** per service: a CSS selector (count text or
  `data-count`) or a page-context script returning `{count, dot}`. Title
  parsing stays the fallback.
- **External links open in the default browser** while the service stays on its
  page, including links in Gmail's email iframe and `target="_blank"` links.
  Gmail's `google.com/url?q=…` wrappers are unwrapped. Challenge/auth iframes
  (reCAPTCHA, Cloudflare) stay inside the service view. Auth popups
  (Google/Microsoft/Apple/Reddit) open as native WebKit windows that share the
  service's profile, so the sign-in can complete and return to Kestrel. Auth
  popups close automatically once the callback returns to the service;
  unrelated popups still open in the system browser. This is a per-service
  option; disable it if a sign-in flow must stay embedded.

Stage 3.3 additions:

- **Workspaces.** Group services into named workspaces from the button at the
  bottom of the sidebar. The sidebar, `⌘K` Quick Switch, native Services menu,
  and tray only show the active workspace. Switching workspaces **hibernates
  the previous workspace's views** unless a service is pinned (Keep loaded) or
  playing media; Live services preload only in the active workspace. This is
  the opposite of Ferdium's keep-all-workspaces-loaded memory trap. The
  Workspaces dialog is an organization board: drag service chips between
  workspaces, reorder workspaces with the grip (or Option+↑/↓ on a focused
  grip), and use the service context menu's **Move to workspace** list as a
  quick alternative. Rename, create, and delete workspaces in the same dialog;
  deleting one moves its services to another workspace. Moving the active
  service leaves the current workspace active and selects the next service in
  it.
- **Per-service custom CSS and JavaScript.** Add a stylesheet or a page-context
  script in the service editor with independent enable toggles. They are
  installed as WebKit initialization scripts, so they run on every navigation
  without a hangover. Custom JS cannot call Tauri or read Kestrel state.
  Editing either reloads that service.
- **Accent color presets.** Settings → **Accent color** switches buttons,
  selection, focus rings, and badges between macOS Blue (default), Light Blue,
  Teal, Mint, Green, Amber, Rose, and Violet.
- **WebKit controls**: zoom presets (80–150%), spellcheck on/off, a stored
  proxy field (WKWebView uses the macOS system proxy in this build), and
  **Clear cookies and site data** for one service. Downloads go to
  `~/Downloads` with collision-safe names and appear in the sidebar
  **Downloads** panel with progress, completion status, and **Show in
  Finder**. Native right-click **Download Image**, **Download Linked File**,
  and **Download Media** actions save the same way and keep the suggested
  filename. Two-finger back/forward swipes and mouse side buttons navigate
  service history.
- **Crash recovery.** If WebKit terminates a service's content process (a page
  crash or memory-pressure kill), Kestrel removes the dead view and shows a
  recovery screen with **Reload service** and **Open in Browser**. The sidebar,
  `⌘K` Quick Switch, and Memory governor mark it **Needs reload**; selecting
  the service, clicking its reload action, or pressing `⌘R` recreates it with
  the same cookies and profile.
- **Offline/retry overlay** inside a service when the network drops, with a
  Retry button that reloads the page.
- **Menu-bar tray**: shows the total unread count (or a dot) in the menu bar,
  and offers Show/Hide Kestrel, Quick Switch, a workspace submenu, Sleep Other
  Services, and Quit. Closing the window still only hides it.

### Catalog icon audit

`python3 scripts/audit-icons.py` checks every URL in the 436-entry quick-add
catalog using the app's favicon order (page icons, conventional paths, Google
product artwork, DuckDuckGo, Google, Yandex) and writes
`docs/icon-audit.md` plus `docs/icon-audit.json`. Run
`python3 scripts/icon-audit-gallery.py` to render `docs/icon-audit.html`, a
visual grid of every catalog icon and its initial-letter fallback. In 0.2.0 the
catalog was cleaned up: five defunct services (Flowdock, Microsoft Kaizala,
Stride, Sendtask, Magic Level) were removed, BigBlueButton now asks for a
team/server URL instead of shipping a placeholder domain, stale URLs for JSON
Crack, Scrumpy, and Toggl Plan (formerly Teamweek) were updated, and
known-host artwork was added for Postman, Superlist, Shad, and Toggl Plan so
their icons resolve even when probing fails. The 2026-12-08 audit snapshot is
kept in `docs/` for history; the current catalog has **436** entries, 364 with
URLs and 72 that need a team or server URL.

### Launch-prep additions

- **Launch at login** from Settings, registered as a macOS login item.
- **Global Do Not Disturb** toggle in Settings, the tray menu, and the View menu
  (`⌘⇧D`). Notifications are suppressed immediately; badges keep updating.
- **Config export/import** for services, workspaces, and settings. Import
  replaces the current configuration, saves a `config.pre-import-*.json`
  backup, and restarts Kestrel.
- **Rolling automatic config backups**: the last 5 structural states
  (services, workspaces, settings) are kept as timestamped JSON files in the
  `backups/` folder inside the config directory. Layout-only saves such as
  switching active services do not create noisy snapshots.
- **Diagnostics** in Settings: copy a report with version, paths, service
  counts, policy mix, memory, and settings, or open the config folder.
- **Signed auto-updates**: the shell checks GitHub Releases after launch and
  from Settings / the app menu / the tray. Updates are downloaded only when
  their minisign signature matches the embedded public key, installed, and
  followed by a relaunch.

---

## Packaging and releases

A normal `cargo tauri build` produces an ad-hoc local build. Public releases
have two supported modes:

- **Unsigned (free):** an ad-hoc signed universal DMG. Users apply the
  documented first-launch Gatekeeper workaround. This is how Kestrel ships.
- **Signed and notarized:** requires a **Developer ID Application** certificate
  from the paid Apple Developer Program plus notarization credentials.

The GitHub Actions workflow chooses the mode automatically: if the
`APPLE_CERTIFICATE` secret is present it signs and notarizes, otherwise it
uploads an unsigned build. The updater key is required either way.

```bash
# Local development build (no updater key required)
cargo tauri build

# Local release build (updater artifacts; ad-hoc signed without Apple vars)
cargo tauri build \
  --target universal-apple-darwin \
  --config src-tauri/tauri.release.conf.json
```

See [`docs/release.md`](docs/release.md) for the updater key, optional Apple
certificate, notarization, GitHub Actions secrets, and verification steps.

The release workflow is in `.github/workflows/release.yml`. The updater
endpoint targets
`https://github.com/frankt2012/Kestrel/releases/latest/download/latest.json`;
change it in `src-tauri/tauri.conf.json` if the repository name differs.

---

## Packaging a DMG

```bash
# Apple Silicon or Intel, whichever host
cargo tauri build

# Universal binary (Apple Silicon + Intel)
cargo tauri build --target universal-apple-darwin

# DMG only
cargo tauri build --bundles dmg
```

Outputs are under `target/release/bundle/`:
`macos/Kestrel.app` and `dmg/Kestrel_<version>_<arch>.dmg`. Universal builds
use `target/universal-apple-darwin/release/bundle/`. `beforeBuildCommand`
runs `npm run build` automatically, so the Vite bundle in `dist/` is rebuilt
first.

Without a Developer ID, `cargo tauri build` produces an **ad-hoc signed** app
that runs on this machine. A DMG copied to another Mac is quarantined by
Gatekeeper. For distribution:

1. Sign with a **Developer ID Application** certificate. Tauri reads
   `APPLE_SIGNING_IDENTITY` (or `bundle.macOS.signingIdentity`) and an
   `entitlements` plist if configured.
2. Notarize with `xcrun notarytool submit <dmg> --apple-id … --team-id …
   --password … --wait`, or let Tauri notarize using `APPLE_ID`,
   `APPLE_PASSWORD`/`APPLE_API_KEY`, and `APPLE_TEAM_ID`.
3. Staple and verify:
   `xcrun stapler staple <dmg>` and
   `spctl --assess --type open --context context:primary-signature -v <dmg>`.

For local testing of a quarantined build:
`xattr -dr com.apple.quarantine /Applications/Kestrel.app`.

### macOS / WKWebView caveats

- **macOS 14+** is required by the per-service WebKit data stores and the tested
  Tauri/wry APIs. WebKit comes from the OS; there is no bundled Chromium and no
  Widevine, so some DRM video will not play.
- **Google account services** need the **Safari macOS** User-Agent. Chrome and
  Default are rejected by Google's embedded-browser check.
- Each loaded service is a separate WebKit content process. Hibernation, the
  LRU cap, and workspaces are the memory controls; a Live service is still a
  live process.
- **Camera/microphone** permissions use the generated `Info.plist` usage
  strings, and macOS may ask again after a rebuild. Kestrel is not
  App-Sandboxed; a Mac App Store build would need different entitlements and a
  download strategy.
- **Custom CSS/JS** runs with the page's privileges but without Tauri IPC. Treat
  pasted service scripts like browser userscripts.
- **Clearing service data** destroys that profile's cookies, storage, and
  cache; the user must sign in again. Config and caches live under
  `~/Library/Application Support/com.kestrel.desktop/`.
- The shell CSP is still `null` for Vite development convenience; a strict
  production CSP remains a Stage 3.4 item.
- Kestrel uses the bundle identifier `com.kestrel.desktop`. On first launch
  after the rename it copies the legacy `com.webdeck.app` config, icons, window
  state, WebKit stores, cookies, and HTTP storage into the new identifier, so
  existing service sign-ins survive. The old folder is left in place as a
  backup.

---

## Project layout

```
.
├── index.html                 # Shell chrome (sidebar, top bar, dialogs)
├── src/
│   ├── main.ts                # Shell behaviour + Tauri IPC
│   ├── styles.css             # Dark, compact UI (no UI framework)
│   ├── ferdiumTemplates.ts    # Generated 436-service quick-add catalog
│   └── types.ts
├── src-tauri/
│   ├── src/
│   │   ├── lib.rs             # Tauri builder, state, command registration
│   │   ├── config.rs          # JSON config, validation, UA presets
│   │   ├── webviews.rs        # WKWebView lifecycle, bounds, navigation
│   │   ├── commands.rs        # IPC commands + snapshots
│   │   ├── icons.rs           # favicon/custom icon download + cache
│   │   ├── unread.rs          # title polling + Dock/tray badge aggregation
│   │   ├── menu.rs            # Native macOS menu + accelerators
│   │   └── tray.rs            # Menu-bar icon, unread summary, tray actions
│   ├── capabilities/default.json
│   ├── tauri.conf.json
│   ├── Info.plist             # Camera/microphone usage strings
│   └── icons/
├── Cargo.toml                 # Rust workspace (member: src-tauri)
└── package.json               # Vite + TypeScript + Tauri CLI
```

The Rust crate lives in a small Cargo workspace at the project root so that
`cargo check`, `cargo clippy`, and `cargo fmt` work from the repository root as
well as from `src-tauri/`.

---

## How the multi-webview shell works

Tauri v2's multi-webview support is behind the **`unstable`** Cargo feature
(already enabled in `src-tauri/Cargo.toml`):

```toml
tauri = { version = "2.13", features = ["unstable"] }
```

The window declared in `tauri.conf.json` contains the normal shell webview
(`main`). When a service is activated, Rust creates a second webview and parents
it to the same window:

```rust
let webview = window.add_child(
    WebviewBuilder::new(format!("svc-{}", service.id), WebviewUrl::External(url))
        .user_agent(ua)
        .profile_identifier(profile_uuid_bytes),
    LogicalPosition::new(bounds.x, bounds.y),
    LogicalSize::new(bounds.width, bounds.height),
)?;
```

A few consequences are worth knowing:

1. **The service view is a native sibling of the shell, not an iframe.** It is
   always drawn *above* the shell's HTML. That is why the shell sends its
   content rectangle to Rust (`set_bounds`) and Rust positions the native view
   there. The sidebar and top bar stay visible because the child view starts
   below/right of them.
2. **HTML dialogs cannot cover a native child view.** Opening Add/Edit, Remove,
   or an error dialog calls `set_overlay_hidden(true)`, which hides the active
   service webview until every dialog is closed. The page keeps its state.
3. **Child views do not resize themselves.** The shell watches its content
   rectangle with a `ResizeObserver` and calls `set_bounds`; Rust applies the
   new position and size. This also handles sidebar drags and collapses.
4. **Services can be unloaded on demand.** Switching normally calls `hide()` /
   `show()`, which preserves chat state and scroll position. Stage 2 adds
   explicit hibernation: destroying the child WKWebView releases its WebKit
   memory, and clicking the sleeping service recreates it and reloads the
   configured home URL. Cookies and profile data are kept.
5. **Shortcuts come from the native menu.** A `keydown` listener in the shell
   would not fire when a service webview has focus. `menu.rs` builds a real
   macOS menu with `Cmd+1…9`, `Cmd+R`, `Cmd+[`, `Cmd+]`, `Cmd+Shift+H`, and
   `Cmd+B` accelerators. The menu is rebuilt when services are added, renamed,
   reordered, or removed.
6. **Service webviews get no Tauri capability.** Capabilities target
   `windows: ["main"]` and `webviews: ["main"]` only. Pages loaded in `svc-*`
   webviews cannot invoke Tauri commands. Navigation is restricted to
   `http`, `https`, and `about`; `target="_blank"`/popup links are opened in the
   user's default browser.

### Why a WebviewWindow plus child views?

`tauri.conf.json` creates the window as a `WebviewWindow` (window + shell
webview). With the `unstable` feature, that window can still host additional
child webviews. This keeps the shell's IPC/capability setup conventional while
allowing per-service views.

---

## Hibernation and the memory governor (Stages 2–3.1)

### Service lifecycle

| State | Meaning |
| --- | --- |
| **Idle** | Never opened in this session. No child WKWebView exists. No service RAM. |
| **Awake** | A child WKWebView exists (visible if active, hidden otherwise). |
| **Sleeping** | The child WKWebView was deliberately destroyed. Cookies/profile stay on disk. Sleep reasons are shown in the Memory view. |

- **Manual hibernate/wake**: use the moon button on the sidebar row, or
  right-click → Hibernate/Wake. Clicking a sleeping service, or the
  **Wake service** button on the sleeping screen, reloads it.
- **Auto-hibernate**: inactive services are unloaded after the **idle
  timeout** (presets from 10 seconds to 1 hour; default 30 minutes). The active
  service is never idle-hibernated, and Live services are exempt. A maintenance
  thread checks every 10 seconds.
- **Last URL**: each service remembers the last `http(s)` page it finished
  loading (debounced). Waking resumes there when it still parses as a valid
  URL; otherwise it opens the configured home URL.
- **What wake reloads**: the last URL or configured URL. WebKit cookies, local
  storage, IndexedDB, and the profile are preserved, so logins and chat history
  remain. Scroll position, in-page form drafts, and unsaved composer text do
  not survive a reload. WebKit may share content processes between views, so
  the loaded-view count is the reliable memory metric, not the process count.
- **Background suspension** (optional, off by default): after 30 seconds
  without window focus, unload services. Pins and Live services are exempt
  unless memory is pressured. When Kestrel regains focus, the active service is
  reloaded; other services stay asleep until clicked. This covers minimized
  windows, app hiding, and display sleep.
- **Memory behavior**: a hibernated WKWebView is destroyed, so its WebKit
  content process can exit. Unread badges freeze at their last known value
  while a service sleeps.

### Wake and notification policies

| Policy | Hidden behavior | Memory | Badge freshness |
| --- | --- | --- | --- |
| **Manual** (default) | Stays asleep until you open it. | Lowest | Frozen while asleep. |
| **Periodic** | Wakes one service at a time for a short hidden poll window on a staggered interval. | Low | Up to one interval old. |
| **Live** | Keeps WebKit running while hidden (`background_throttling` disabled). | Highest | Continuous. |

- Periodic is opt-in per service. It uses the global interval (1–60 minutes,
  default 10) and window (10–120 seconds, default 45). A stable per-service
  jitter spreads checks; only one periodic poll runs at a time.
- Live is also opt-in. The active service behaves as Live while it is active.
  Live views are exempt from idle and LRU eviction; only the emergency memory
  guard can unload them.
- Periodic and Manual views use WebKit's `Suspend` background policy. Temporary
  periodic poll views use `Disabled` for their short window so the page can
  actually receive updates.
- Pinning a service (**Keep loaded**) prevents idle, LRU, periodic, and memory
  hibernation. Pins are a strong user override and are kept even at emergency
  pressure; media is likewise protected while it is playing.

### LRU and the memory guard

- **Maximum inactive views** caps loaded hidden views (0–8, default 2). Before a
  new view is created, the least-recently-used unprotected view is hibernated.
  Pinned, media-playing, and Live views are protected.
- **macOS memory guard** (on by default) reads available system memory every
  10 seconds:
  - **Warning** (< 12% available): unload one inactive LRU view.
  - **Critical** (< 7%): unload all inactive views except pins, media, and Live.
  - **Emergency** (< 4%): unload Live views and, if **Hibernate active under
    critical pressure** is enabled, the active view too. Pins and media stay.
- Actions have a 60-second cooldown, and periodic checks pause while memory is
  pressured or the Mac is asleep/locked.
- The **Memory** button at the bottom of the sidebar opens the governor view:
  available memory and guard level, loaded/sleeping counts, LRU rank, policy,
  media state, and the reason each service is sleeping. It refreshes every two
  seconds while open.

### Media and calls

An initialization script watches `<audio>` and `<video>` elements and sets
`window.__WEBDECK_MEDIA_PLAYING__`. Rust polls it alongside unread state. While
media is playing, idle and LRU hibernation skip the service so calls, music, and
video keep running. The Memory view shows **playing** for those services.


### Mute

Each service has a **muted** flag (right-click → Mute/Unmute notifications).
Muted services keep updating their sidebar badge, but are excluded from the
aggregated Dock count and show a small speaker-off icon. Native notification
delivery is a Stage 3 item; this flag is already the hook for it.

### Icons

- **Automatic** (default): Kestrel reads the page's declared
  `<link rel="icon">`, `shortcut icon`, and `apple-touch-icon` URLs first
  (resolving asset paths such as Discord's `/assets/favicon.ico`), then falls
  back to `/favicon.ico`, `/assets/favicon.ico`, `/apple-touch-icon.png`,
  `/favicon.png`, `/favicon.svg`, and the common 16/32 px PNG names.
  ICO/ICNS files are converted to PNG with macOS `sips`.
- **Custom image URL**: downloaded and cached locally.
- **Local file**: choose a PNG, SVG, or ICNS file from the icon dialog. PNG/SVG
  are copied; ICNS is converted to PNG. The original file is not needed after
  caching.
- Icons are stored under
  `~/Library/Application Support/com.kestrel.desktop/icons/<service-id>.<ext>` and
  delivered to the shell as data URLs. No asset-protocol or CSP changes are
  required.
- If a site declares no icon and has none at the conventional paths, the
  sidebar falls back to its colored initial. Right-click → **Refresh favicon**
  retries. Custom image URLs and local files are always available as an
  override.

### Unread badges and the Dock

Each service webview receives an initialization script that watches
`document.title` and keeps a normalized value in
`window.__WEBDECK_UNREAD__`. Rust polls that value every four seconds with
`eval_with_callback`; remote pages never receive Tauri IPC.

Recognized title shapes include:

| Title | Result |
| --- | --- |
| `(3) Gmail` | count 3 |
| `[5] Slack` | count 5 |
| `Inbox (12) - Gmail` | count 12 |
| `(99+) Gmail` | count 99 |
| `* Slack` / `• Discord` | dot badge |
| `Kestrel Probe` | no badge |

The badge is drawn on the service icon, including the **active** service.
Counts over 99 render as `99+`. All non-muted services contribute to the Dock
and tray badges even while Kestrel is focused; native notification banners
still stay quiet for the active service while focused. Muted services are
excluded from the Dock total; if the total is zero but a non-muted service has
a dot, the Dock shows a bullet. Turn Dock aggregation off in Settings.

Badges depend on the site putting unread state in the title. For sites that
don't, open the service editor and expand **Custom unread badge**:

- **CSS selector** points at the element whose text or `data-count` attribute
  holds the count; a non-numeric value becomes a dot.
- **Script** is an optional page-context function body. It receives
  `document`/`window` and should `return { count, dot }`. It runs only inside
  that service page and has no Tauri IPC or app-state access.

Changing either field reloads the service so the new initializer applies.
Dot-only title badges are **off by default** for most services because some
services can leave a leading `•` in the title indefinitely. They are enabled
automatically for new Discord services (and once for existing Discord services
when upgrading to 0.2.2); toggle **Show a dot for dot-only title activity** in
the badge section per service. Numeric counts are always shown. Sleeping services keep their last badge until
they are woken. Loaded Live and Periodic services update badges in the
background; notifications use the same poll so no extra wake-ups are introduced.

### Settings

Open **Settings** at the bottom of the sidebar:

- Auto-hibernate inactive services and the idle timeout preset.
- Hibernate on startup (non-active, non-Live services start asleep).
- Expand webview into title bar (full-bleed under the traffic lights).
- Maximum inactive views (LRU cap, 0–8).
- macOS memory guard and whether the active service may be hibernated at
  emergency pressure.
- Suspend in the background (30-second grace).
- Periodic check interval and poll window.
- Show unread count on Dock.
- Scheduled Do Not Disturb and its daily start/end times.
- **Hibernate inactive services now** for an immediate memory check.

Per-service controls live in the service editor: **Hibernate automatically**,
**Keep loaded (pin)**, and **Wake / notification policy**.

Settings are persisted in `config.json` under `settings`.

### Testing in Activity Monitor

1. Add two services and open both once (so both are **awake**).
2. Switch to service B. Service A is now inactive.
3. Open Settings, set the idle timeout to **10 seconds**, save, and wait ~20
   seconds. Service A becomes sleeping; its WebKit content process should exit.
4. Or use **Hibernate inactive services now** for an immediate check.
5. Click the sleeping service to wake it; it reloads with the same profile and
   resumes its last URL when possible.
6. Restart Kestrel to test hibernate-on-startup: only the active service, Live
   services, and pinned services load at launch.

To test the LRU cap, set **Maximum inactive views** to 1, then switch through
three Manual services. The oldest hidden view should sleep before the next one
loads.

To test policies, set one service to **Live** and another to **Periodic**. The
Live service should stay loaded while hidden. The Periodic service should wake
briefly (it appears as **checking** in the Memory view), refresh its badge, and
hibernate again; only one periodic wake runs at a time.

To test the media guard, play audio or join a call in a service, switch away,
and wait past the idle timeout. The Memory view should show it **awake** with
**playing** in the media column while playback continues.

To test Quick Switch, press **⌘K** (or **View → Quick Switch…**). Recents appear
first followed by actions; type a few letters of a service, host, or action
(such as `dnd`, `settings`, or `sleep`), use the arrow keys, and press Enter. A
sleeping result should wake through the normal LRU path. Escape closes.

To test notifications, mark a service **Live** (or leave it active), switch
away, and let its unread count rise. The first notification may require
enabling Kestrel in **System Settings → Notifications**. Clicking a banner
should bring Kestrel forward and switch services. Mute the service from its
right-click menu or the editor to verify suppression, then enable DND in
Settings with a window covering the current time.

To test background suspension, enable it, switch to another app for 35
seconds, then return. The active service reloads on focus. Watch the WebKit
process count in Activity Monitor before and after.

---

The quick-add catalog is generated from Ferdium's MIT-licensed recipe
metadata (name, service URL, and URL hints); it does not bundle Ferdium recipe
code. Services marked **URL** need a team or self-hosted server address, which
you enter in the normal URL field.

## Configuration

The config file is created on first launch at:

```
~/Library/Application Support/com.kestrel.desktop/config.json
```

(The exact directory is Tauri's `app_config_dir()`; the bundle identifier is
`com.kestrel.desktop`.)

```json
{
  "version": 5,
  "services": [
    {
      "id": "1b0f0c3e-6d6a-4a8d-9b0a-2f2a3c4d5e6f",
      "name": "WhatsApp Web",
      "url": "https://web.whatsapp.com/",
      "uaPreset": "chrome",
      "customUserAgent": "",
      "profileId": "9a6c1d20-4b6e-4d9c-8a37-0f2f4f8b7c11",
      "muted": false,
      "showDotBadge": false,
      "iconMode": "auto",
      "iconValue": "",
      "hibernateEnabled": true,
      "keepLoaded": false,
      "lastUrl": "",
      "notificationPolicy": "manual",
      "hideToolbar": false,
      "openLinksExternally": true,
      "badgeSelector": "",
      "badgeScript": ""
    }
  ],
  "activeServiceId": "1b0f0c3e-6d6a-4a8d-9b0a-2f2a3c4d5e6f",
  "ui": {
    "sidebarWidth": 260,
    "sidebarCollapsed": false,
    "recentServiceIds": []
  },
  "settings": {
    "autoHibernate": true,
    "idleSeconds": 1800,
    "hibernateOnStartup": true,
    "fullBleed": false,
    "suspendInBackground": false,
    "showDockBadge": true,
    "maxLoadedInactive": 2,
    "memoryGuardEnabled": true,
    "hibernateActiveUnderPressure": false,
    "periodicIntervalSeconds": 600,
    "periodicWindowSeconds": 45,
    "periodicJitterSeconds": 120,
    "dndEnabled": false,
    "dndStartMinutes": 1320,
    "dndEndMinutes": 420
  }
}
```

- `notificationPolicy` is `manual`, `periodic`, or `live`.
- `hideToolbar` hides the shell navigation/address bar while that service is
  active; it is a per-service display preference and does not reload the view.
- `fullBleed` hides Kestrel's own top bar and lets the active service view fill
  the title-bar area. It does not hide the macOS system menu bar.
- `showDotBadge` enables a dot-only badge when the page title reports activity
  without a count. It is off by default except for new Discord services, where
  it is enabled automatically; existing Discord services are migrated once
  when upgrading from config version 4. Some other services leave a dot in the
  title after the user has read everything, so enable it only where meaningful.
- `openLinksExternally` sends off-origin navigations to the default browser and
  unwraps Google/Gmail redirect URLs. Changing it reloads the service so the new
  navigation policy applies.
- `badgeSelector` / `badgeScript` override title parsing; changing either
  reloads that service so the new page initializer is installed.
- `ui.recentServiceIds` powers Quick Switch and is updated on every activation.
- `dndStartMinutes` / `dndEndMinutes` are minutes since local midnight. An end
  earlier than the start means an overnight window.
- `lastUrl` is updated from page-load events and persisted at most every few
  seconds by the governor.
- Existing configs load with defaults for newly added fields (`muted: false`,
  `iconMode: "auto"`, `notificationPolicy: "manual"`, `hibernateEnabled: true`,
  `keepLoaded: false`, `hideToolbar: false`, empty badge fields, empty recents,
  DND off, and default settings). Legacy `idleMinutes` migrates to
  `idleSeconds`, and upgrading to version 5 enables `showDotBadge` once for
  existing Discord services.
- Values are clamped on load: idle 10–3600 s, cap 0–8, periodic interval
  60–3600 s, periodic window 10–120 s.
- Writes are atomic (`config.json.tmp` → rename).
- A malformed file is moved aside as `config.corrupt-<unix-seconds>.json` and a
  fresh config starts, instead of crashing.
- `id` and `profileId` are stable UUIDs. Do not copy `profileId` between
  services unless you intentionally want them to share cookies.
- Deleting a service removes it from this file, but its WebKit profile (cookies,
  local storage) is left on disk. Remove it manually from the app's WebKit data
  directory if you want a clean slate.

---

## User-Agent presets and caveats

Presets are resolved in Rust (`src-tauri/src/config.rs`) and passed to
`WebviewBuilder::user_agent`. On macOS wry applies it with
`WKWebView.setCustomUserAgent`, which replaces the value used by
`navigator.userAgent` and in HTTP request headers.

| Preset | Value |
| --- | --- |
| Default WebKit | No override. WKWebView's stock agent, which lacks the `Version/... Safari/...` tokens. |
| Safari macOS | `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15` — required for Google account sign-in |
| Chrome macOS | `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36` — best for WhatsApp, Telegram, Slack, Discord |
| Custom | Your string, with control characters stripped. Max 1024 characters. |

### Practical caveats

- **A User-Agent is not an engine.** WKWebView still reports WebKit-specific
  feature support and Apple's tracking-prevention behaviour. For Google
  account services, however, the UA *is* the deciding signal: use **Safari
  macOS**, not Chrome or Default.
- **WhatsApp Web**, **Telegram**, **Slack**, **Discord** and **Google
  Messages** generally work with the **Chrome macOS** preset. Google Messages
  uses QR pairing rather than a Google password login.
- **Google account services** (Gmail, Drive, Docs, Calendar) require the
  **Safari macOS** preset. Chrome/Default are rejected by Google as an
  embedded browser.
- **Changing a preset or custom string requires recreating the WKWebView.**
  `setCustomUserAgent` is set at construction time. Kestrel does this
  automatically when you save an edited service; cookies are kept because the
  profile ID is unchanged.
- **Clearing cookies for a service is not exposed in the UI yet.** Quit Kestrel
  and remove that service's profile directory under the app's WebKit data
  folder (or edit `profileId` in the config for a brand-new isolated store).
- **UA strings go stale.** If a site starts rejecting the Chrome preset, choose
  **Custom** and paste a current desktop Chrome string.

### Google account sign-in (Gmail, Drive, Calendar)

Google rejects **Chrome** and **Default WKWebView** User-Agents for account
sign-in with the “This browser or app may not be secure” page. In a native
WKWebView, those agents are internally inconsistent: the engine is WebKit, so a
Chrome UA looks like a disguised embedded browser. A **Safari macOS** UA is
consistent with WKWebView and passes Google's browser check.

Kestrel therefore:

- Uses the **Safari macOS** preset for the Gmail quick-add template, and
  automatically upgrades Default to Safari when a Google account URL is
  entered.
- Shows a Google-specific warning in Add/Edit for Gmail, Drive, Docs, Calendar,
  Photos, and Accounts URLs, with a **Use Safari macOS** shortcut.
- Detects navigation to `accounts.google.com` when the service still uses
  Chrome or Default and offers a one-click **Switch to Safari macOS**. That
  recreates the view with Safari and keeps the same cookie/profile store.
- Keeps **Open in browser** as a fallback, but it is no longer the primary
  recommendation.

I verified the Safari path through Google's email/identifier step with a
disposable, non-existent address: Google returned “Couldn't find this account”
rather than the embedded-browser security block. A full login cannot be tested
without real credentials, and Google can change its detection at any time. If
Safari is ever rejected, switch back to the browser fallback.

Why Ferdium works with a Chrome UA: Ferdium is Electron/Chromium, so a Chrome
UA is truthful there. Kestrel is WKWebView on purpose for RAM and native macOS
integration, so it needs the Safari agent instead. QR-paired services
(WhatsApp Web, Google Messages) are unaffected and work with Chrome.

---

## Keyboard shortcuts

Shortcuts are implemented as native menu accelerators, so they work no matter
which webview has focus.

| Shortcut | Action |
| --- | --- |
| `⌘1` … `⌘9` | Switch to service 1–9 |
| `⌘R` | Reload the active service |
| `⌘[` / `⌘]` | Back / Forward |
| `⌘⇧H` | Go to the service's configured home URL |
| `⌘B` | Collapse / expand the sidebar |
| `⌘N` | Add a service |
| `⌘W` | Close the window |

`⌘1…⌘9` always follows the current sidebar order, not the order in which
services were added — reordering rebuilds the menu.

---

## Development notes

```bash
# Type-check and bundle the shell
npm run build

# Rust checks
cargo check -p kestrel
cargo clippy -p kestrel --all-targets
cargo fmt --all
```

Useful places to change things:

- Shell visual design: `src/styles.css`
- Shell interactions: `src/main.ts`
- IPC surface: `src-tauri/src/commands.rs`
- WebView creation, UA, profile, popup handling: `src-tauri/src/webviews.rs`
- Menu labels/accelerators: `src-tauri/src/menu.rs`
- Window/titlebar/bundle settings: `src-tauri/tauri.conf.json`

During development, right-clicking a service page does not open devtools by
default. On macOS, enable **Safari → Develop → Allow JavaScript from Apple
Events** if needed, then inspect Kestrel's webviews from Safari's **Develop**
menu. Tauri also exposes `webview.open_devtools()` in debug builds if you want
to add a temporary shortcut.

### Security posture (Stages 2–3.2)

- The shell capability only applies to the `main` window/webview.
- Service views are restricted to `http(s)` and cannot call Tauri IPC.
- Unread detection is push-free: an injected script writes
  `window.__WEBDECK_UNREAD__`; Rust reads it with `eval_with_callback`. Service
  pages cannot invoke commands.
- Native notifications are emitted by Rust only. No page-facing notification
  command exists; the notification payload carries a service id and is consumed
  by the Rust click handler.
- Custom badge selectors/scripts run inside the service page only. They cannot
  call Tauri because service webviews have no capability, and they receive no
  app state.
- Icon downloads use a Rust HTTP client and only target the service origin for
  automatic favicons, or an explicit URL chosen by the user.
- Popups open in the default browser.
- The shell's CSP is currently `null` (Vite dev convenience). Stage 3 should add
  a strict production CSP and a dev-specific exception.
- Camera/microphone requests from configured services are allowed; the matching
  `Info.plist` usage strings are included so macOS can prompt properly.
- Workspaces, the tray/menu-bar icon, custom CSS/JS, downloads, zoom,
  spellcheck, and per-service data clearing are implemented in Stage 3.3.
  Launch at login, global DND, config export/import, diagnostics, and the
  auto-update client are implemented as launch prep. A strict production CSP,
  app lock, and a signed/notarized distribution remain; auto-update requires a
  published Kestrel release repository and Developer ID release credentials.
  Native notifications are implemented; the first notification may require
  enabling Kestrel in **System Settings → Notifications**.

---

## Troubleshooting

**`cargo tauri: no such command`**
Install the CLI: `cargo install tauri-cli --version "^2" --locked`. Make sure
`~/.cargo/bin` is on `PATH`.

**`cargo tauri dev` fails on port 1420**
Another Vite instance is running: `lsof -nP -iTCP:1420 -sTCP:LISTEN`. Kill it, or
stop the other `cargo tauri dev` session.

**The window opens but a service is blank**
Check the URL in Edit. Try the Chrome preset. Use Safari's Develop menu to
inspect the service webview. Some corporate networks block WebSocket-based chat
apps.

**A dialog is open and the service disappeared**
That is intentional: native child webviews always paint above HTML, so the
active view is hidden while a shell dialog is open. Closing all dialogs restores
it.

**The app remembers a broken window state**
Window geometry is not persisted in Stage 2; quit and relaunch. Service/UI
state lives in the JSON config above.

**The window won't move**
Drag the top bar itself — including the Kestrel wordmark and the empty area of
the URL pill. Buttons and the URL text/copy control intentionally do not start
a drag. If a full-bleed service hides the top bar, the page still fills to the
top; drag the transparent strip across the top 28 px of the window. The first
click on an inactive window is accepted (`acceptFirstMouse`), so you do not
need to click twice.

**Back / Forward / Home seem to do nothing**
Back and Forward need page history; opening a service directly may leave none.
Home navigates to the service's configured URL, so it is a no-op if you are
already there. Reload spins its icon and shows the thin loading bar while the
page reloads.

**Hibernation doesn't happen automatically**
Auto-hibernation only applies to **inactive** services; the active service is
never auto-unloaded. Switch away from the service, set the idle timeout to
1 minute in Settings, and allow up to ~70 seconds (the maintenance loop checks
every 10 seconds). Use **Hibernate inactive services now** for an immediate
test.

**Background suspension doesn't trigger**
It is off by default and requires a full 30 seconds without window focus. Plain
app-switching counts as background, as do minimizing, hiding Kestrel, and
display sleep. Enable it in Settings and watch the WebKit content processes.

**An icon is missing or stale**
Automatic icons read the page's declared icon links, then try common root and
asset paths. If a site has no discoverable favicon, right-click →
**Change icon…** to use a custom image URL or local PNG/SVG/ICNS, or
**Refresh favicon** to retry after the site changes.

**Unread badges don't appear**
Badges depend on the site writing unread state into `document.title` (e.g.
`(3) Gmail`, `[5] Slack`, `* Slack`). If a site keeps unread state elsewhere,
open the service editor, expand **Custom unread badge**, and set a CSS selector
or a small script returning `{count, dot}`. Sleeping services keep their last
badge but do not update until woken.

**Closing the window didn't quit**
That is intentional. The red close button hides Kestrel so background services
and notifications continue. Click the Dock icon or reopen the app to show it;
use **⌘Q** or the app menu to actually quit.

**Quick Switch doesn't open**
Use **View → Quick Switch…** or **⌘K**. It will not open on top of another
modal dialog; close that dialog first. Escape closes the palette.

**Email links open inside Kestrel**
Check **Open external links in the default browser** in the service editor.
Link clicks are turned into a scoped sentinel and opened in the system browser;
Gmail's Google redirect wrappers are unwrapped. Arbitrary off-origin
navigations such as reCAPTCHA or Cloudflare challenge iframes stay inside the
service. Auth popups open as native WebKit windows that share the service
profile, so Google/Microsoft/Apple/Reddit sign-in can complete without leaving
Kestrel, and close themselves when the callback returns. Disable the option if
a sign-in flow needs to stay embedded.

**Notifications don't appear**
Native notifications only come from a **loaded** service whose unread count
actually rises. Check that the service is not muted, that scheduled DND is off
(or the current time is outside its window), and that Kestrel is allowed in
**System Settings → Notifications**. Live and Periodic services notify while
hidden; Manual services only while loaded/active. The first banner may prompt
for notification permission.

**The Dock badge is wrong or missing**
Check **Show unread count on Dock** in Settings. All non-muted services
contribute while Kestrel is focused too; muted services are excluded from the
Dock total, so unmute them from the right-click menu. Dot-only activity uses a
bullet rather than a number, and requires **Show a dot for dot-only title
activity** for that service (enabled by default for Discord).

**Where is my data?**
Config: `~/Library/Application Support/com.kestrel.desktop/config.json`.
Icons: `~/Library/Application Support/com.kestrel.desktop/icons/`.
WebKit profiles: under the app's WebKit data store (`~/Library/WebKit/` for
non-sandboxed builds; the exact folder varies by macOS version). Deleting it
signs you out of every service.

**First launch feels slow**
The first `cargo tauri dev` compiles the full Tauri/wry dependency graph. Later
launches are incremental. The shell bundle itself is tiny (`dist/` is ~9 KB
gzipped JS + ~5 KB gzipped CSS).

**A service says "Needs reload"**
WebKit's content process for that service stopped unexpectedly, usually
because of a page crash or macOS memory pressure. Kestrel keeps the shell and
other services running and destroys the dead view. Click **Reload service**,
select the service again, or press `⌘R` to recreate it with the same profile
and cookies. Use **Open in Browser** if that page keeps crashing.

**Google says the browser is not secure**
This happens when a Google account service uses the Chrome or Default preset.
Open the service’s Edit dialog, choose **Safari macOS**, and save. If Kestrel
detected the block, the notice also offers a one-click switch. Use the browser
fallback only if Safari is also rejected. See the Google section above.

---

## Roadmap

- **Stage 2:** per-service hibernation and idle/background suspension, mute
  controls, automatic/custom icons, unread title detection, sidebar badges, Dock
  aggregation, and a settings UI.
- **Stage 3.1:** per-service Live/Periodic/Manual wake policies, last-URL
  restore, LRU cap, media guard, macOS memory-pressure guard, sleep/lock
  handling, and the Memory governor view.
- **Stage 3.2:** `⌘K` Quick Switch with recents/unread/sleeping state, native
  macOS notifications with click-to-focus, per-service mute, scheduled DND, and
  custom badge selectors/scripts.
- **Stage 3.3:** workspaces with previous-workspace hibernation, recipes-lite
  custom CSS/JS, zoom, spellcheck, proxy field, downloads, per-service data
  clear, an offline/retry overlay, a menu-bar tray, and packaging docs.
- **Current build (0.2.2):** Stages 1, 2, 3.1, 3.2, and 3.3 are implemented,
  plus launch-at-login, global DND, config export/import, diagnostics, signed
  auto-updates, and the 0.2.0 polish: navigation gestures, the Downloads panel,
  right-click downloads, service crash recovery, drag-reordered workspaces and
  sidebar rows, command-palette actions, and rolling config backups, plus the
  0.2.1 remote-service hardening and Proton sign-in fix, and the 0.2.2 badge
  consistency changes (active-service totals, persisted sidebar badges, and
  default Discord dot badges).
- **Next:** Developer ID notarization, a strict production CSP, app lock /
  Touch ID, and **Windows and Linux ports**. The cross-platform work will
  replace WKWebView with a portable webview layer while keeping the same shell,
  service model, memory governor, and workspaces.
- **Cross-platform graphics and energy pass:** validate GPU acceleration,
  hardware video decode, high-refresh rendering, and software-rendering
  fallbacks on WebView2 and WebKitGTK. This is platform tuning, not a separate
  GPU feature.

---

## License

MIT — see [LICENSE](LICENSE).
