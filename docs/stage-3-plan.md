# Stage 3 planning: what to borrow from Ferdium

Reviewed source: `ferdium/ferdium-app` at `7.2.4-nightly.5` (shallow clone).
The goal is not to copy Ferdium's Electron architecture — it is exactly what
makes it a memory hog. The goal is to borrow its **product ideas** and go
further on memory, using Kestrel's native WKWebView lifecycle.

## TL;DR

Ferdium's best memory idea is **service hibernation**. Its weakness is that
hibernation is opt-in per service, it keeps every non-hibernated Electron
renderer alive, and it auto-wakes sleeping services on a timer, causing repeat
memory spikes.

Kestrel already unloads services more aggressively than Ferdium. Stage 3 should
turn that into a **memory governor**:

1. Per-service hibernation policy (hibernate enabled, keep loaded, media guard).
2. A loaded-service cap with LRU eviction.
3. Native macOS memory-pressure awareness.
4. Faster/simpler hibernation presets and hibernate-on-startup.
5. Optional periodic unread refresh (short awake windows, jittered, off by default).
6. Restore the last URL on wake, not just the home URL.

Then add the highest-value Ferdium parity features:

- Quick switch (`⌘K`) and workspaces.
- Native notifications, per-service notification mute, and Do Not Disturb.
- Service-level custom CSS/JS, zoom, spellcheck, proxy, downloads, session clear.
- Tray/menu-bar menu, launch at login, window-state persistence, auto-update.

A written plan is below; no application code was changed for this review.

---

## What Ferdium actually does

### Hibernation

From `src/stores/ServicesStore.ts`, `src/models/Service.ts`, and
`src/config.ts`:

| Setting | Ferdium behavior |
| --- | --- |
| Hibernate on startup | Default **true**; every service except the active one starts hibernated. |
| Hibernation strategy | Inactive services unload after a delay. Presets: 10 s, 30 s, 1 min, 5 min, 10 min, 30 min, 1 h. Global default: 5 min. |
| Per-service opt-in | `isHibernationEnabled` defaults to **false**, so services are kept loaded unless individually enabled. |
| Media guard | `canHibernate` is false while the service is playing media. |
| Maintenance tick | Every 10 seconds, scan services and hibernate inactive ones past their timeout. |
| Automatic wake | `wakeUpStrategy` (default 5 min) wakes hibernated services again, then they hibernate again after a window. `wakeUpHibernationSplay` adds random jitter. |
| Hibernation UI | A sleeping screen with an emoji and a wake action; tab/sidebar context-menu actions. |
| Hibernate on startup | Marks all non-active services as hibernation-requested during model construction. |

The **auto-wake cycle** is important: Ferdium periodically reloads sleeping
services to check for messages, then sleeps them again. That keeps badges and
notifications fresher, but each wake is a fresh renderer/SPA load and a memory
spike. It is one reason the app feels heavy even with hibernation enabled.

### Other features worth studying

- **Workspaces** (`src/features/workspaces`): group services into separate
  workspaces, show one workspace at a time. `keepAllWorkspacesLoaded` can keep
  every workspace's services alive (off by default, but a memory trap when on).
- **QuickSwitch** (`src/features/quickSwitch`): a modal service picker with
  search, Tab/arrow selection, Enter to open, and a recent-services list.
- **Notifications** (`src/webview/notifications.ts`): wraps
  `window.Notification` inside each service, sends notifications to the host,
  and supports click-to-focus. Service workers are monkey-patched too.
- **Badges** (`src/webview/badge.ts` + recipes): service recipes call
  `setBadge(direct, indirect)`, so badges can distinguish direct messages from
  channel/group activity. This is more accurate than parsing the title.
- **Recipes**: per-service `webview.js` can add CSS, dark mode, badges,
  notification handling, and service-specific behavior. This is the main reason
  Ferdium supports so many services correctly.
- **Service settings**: notification enabled, badge enabled, media badge,
  dark mode, spellcheck language, custom icon, proxy, audio mute, zoom.
- **App features**: scheduled Do Not Disturb, app lock/password/Touch ID,
  todos, tray menu, launch at login, auto-update, export/import, session clear.

### Why Ferdium is a memory hog

1. **Electron/Chromium baseline**: a browser process, GPU process, utility
   processes, plus one renderer per service webview.
2. **Services stay loaded by default**: per-service hibernation is off by
   default; the global timeout only applies to services that opted in.
3. **Auto-wake reloads**: sleeping services are periodically woken to poll,
   then re-hibernated. Each cycle re-parses the SPA and spikes memory.
4. **Workspaces can keep everything loaded**: `keepAllWorkspacesLoaded` is an
   explicit footgun.
5. **No memory-pressure response**: no LRU cap, no "free memory is low, unload
   something" policy. Hibernation is purely time-based.
6. **Electron webview overhead**: the host gives each service scripting,
   notifications, badges, and recipe hooks. That flexibility costs memory.

---

## What Kestrel already does better

- Native **WKWebView** instead of Chromium; lower baseline and better macOS
  integration.
- Only the active service is created on first launch; idle services are never
  loaded.
- Hibernation **destroys** the native view, releasing its WebKit content
  process rather than merely hiding a renderer.
- Background suspension unloads everything after 30 seconds without focus.
- Per-service cookie/profile isolation, cached icons, title-based unread
  detection, and Dock aggregation exist without Electron's runtime.

Stage 3 should preserve these advantages and remove the remaining reasons a
user would keep too many services loaded.

---

## Ideas to borrow, in priority order

### 1. A real memory governor (highest impact)

This is the core differentiator. Make memory a first-class policy, not just a
timer.

**Per-service policy**

Add fields to each service:

- `keepLoaded` (never auto-hibernate; useful for the active/always-on chat).
- `hibernateEnabled` (per-service opt-out, like Ferdium's toggle).
- `refreshUnreadWhileAsleep` (optional periodic wake; see below).
- `lastUrl` (persisted; optional).
- `muted` already exists.

**Loaded-service cap with LRU**

- Setting: max loaded service views (e.g. 1 active + 2–3 inactive).
- When activating a service would exceed the cap, hibernate the
  least-recently-used inactive service immediately, even before its idle
  timeout.
- Exempt: active service, `keepLoaded` services, services playing media.
- This prevents "I clicked 8 services and now everything is loaded" without
  making the user wait for the idle timer.

**Native memory-pressure guard**

- Read macOS memory pressure / free memory from Rust (e.g. `sysinfo` or
  `host_statistics64`).
- If free memory drops below a threshold:
  - Hibernate all inactive services first.
  - If pressure remains critical, hibernate all but the active service.
  - As a last resort, hibernate the active service and show the sleeping screen.
- Use hysteresis and a cooldown (e.g. act at 10% free, re-check after 60 s) to
  avoid thrashing.
- This is something Ferdium does not do at all and is a strong native feature.

**Media guard**

- Inject a tiny script that tracks `HTMLMediaElement` play/pause/ended and sets
  `window.__WEBDECK_MEDIA_PLAYING__`.
- Rust's existing poller can read it; skip hibernation while media is playing.
- Optional: treat active microphone/camera use the same way (harder to detect,
  but `getUserMedia` can be wrapped).

**Hibernate on startup**

- Effectively already true: only the active service is loaded on launch.
- Surface it in Settings as "Load only the active service on launch" and make
  it explicit.

**Hibernate all but active**

- Add a tray/menu action and Settings button: "Sleep all inactive services".
- We already have "Hibernate inactive services now"; extend it with an
  explanatory count and optionally a global shortcut.

**Last-URL restore**

- Persist each service's last committed URL (debounced) to config.
- On wake, try the last URL; if it fails, fall back to the configured home URL.
- This fixes the current Stage 2 behavior where waking reloads the home route
  and loses a deep conversation/workspace page.
- Guard against auth redirects and error pages; only persist successful
  top-level navigations.

**Optional periodic unread refresh**

Ferdium wakes sleeping services on a timer so badges update. That is useful but
memory-expensive. Offer it as an opt-in per-service mode:

- Wake one service at a time for 20–30 seconds.
- Read the unread title, then hibernate again.
- Stagger with jitter across services.
- Never wake more than one or two at a time; pause when on battery or under
  memory pressure.
- Default off. Document that it trades memory spikes for fresher badges.
- Alternative: freeze badges while asleep (current behavior) and let the user
  decide.

**Memory dashboard**

In Settings, show:

- Number of loaded vs sleeping services.
- Approximate WebKit memory (best effort; process totals from `ps`/`sysinfo`).
- Last hibernation reason (`idle`, `background`, `manual`, `pressure`, `lru`).
- A "Sleep all inactive" action.

Exact per-service attribution is hard because WebKit uses shared content
processes. A total + loaded count is honest and useful.

### 2. Hibernation UX parity

Borrow Ferdium's presets and make them easy:

- Strategy presets: 10 s, 30 s, 1 min, 5 min, 10 min, 30 min, 1 h.
- Per-service "Hibernate automatically" toggle.
- "Keep loaded" pin.
- "Hibernate on startup" toggle.
- Sleeping message with a clear wake action (we have this).
- Context-menu actions on every service (we have).
- Optional "Hibernate after system idle" (even the active service). This is
  more aggressive than Ferdium; default off, because it reloads when the user
  returns.

---

## Notification freshness vs hibernation

A destroyed WKWebView cannot receive **anything**: no WebSocket message, no
`Notification`, no title change. This is unavoidable. These web apps
(WhatsApp, Slack, Discord, Gmail, Google Messages) use live WebSockets or
page JavaScript, not OS push that Kestrel can subscribe to. There is no generic
"notification endpoint" to poll outside the page.

So each service needs a **notification policy**, chosen per service:

| Policy | Behavior | Notification latency | Memory |
| --- | --- | --- | --- |
| **Live** | Keep the webview loaded (hidden when inactive) and disable WebKit background suspension for it. | Immediate (network/JS permitting) | Highest, but bounded by the number of live services |
| **Periodic** | Hibernate, then wake one service at a time for a 30–60 s poll window every N minutes. Read badges/notifications, then hibernate again. | Delayed by up to the interval | Low average; short spikes during the poll window |
| **Manual** | Hibernate until clicked. No checks while asleep. | None while asleep | Lowest |

This is more precise than Ferdium's global auto-wake. Ferdium effectively runs
the **Periodic** policy for every hibernated service with `isWakeUpEnabled`;
Kestrel should let the user choose it per service and stagger it so only one
service wakes at a time.

### Hidden webviews are not automatically "awake"

WebKit applies an **inactive scheduling policy** to webviews that are not
visible. Tauri/wry exposes this as `WebviewBuilder::background_throttling`:

- `Suspend` (typically the default) — hidden view stops running tasks.
- `Throttle` — limits processing but does not fully suspend.
- `Disabled` — keeps timers/network callbacks running.

That means "keep loaded" alone is not enough for Live notifications; a hidden
service may be suspended. Stage 3 should set `Disabled` (or test `Throttle`)
for services marked **Live**, and leave `Suspend` for Periodic/Manual services.
This also means our current Stage 2 hidden-service unread updates may be stale
until the service is activated; Stage 3 fixes that explicitly.

### Background suspension and memory pressure

- The app-level "suspend in the background" option should **exempt Live
  services**, or it will defeat their purpose. Make that explicit in Settings.
- LRU eviction and memory-pressure eviction should never evict Live or pinned
  services until everything else is gone; under critical pressure, ask the user
  or degrade Live last.
- Periodic checks should pause when memory pressure is high, on battery (if
  detectable), or when the Mac is asleep.

### Platform limits

- If the Mac sleeps or Kestrel is quit, no embedded webview can run. True
  background delivery while the app is closed would require a server + APNs
  (or per-service native API integrations), which is out of scope for a local
  wrapper. Ferdium has the same limit.
- macOS App Nap can throttle a background app even with loaded webviews. A
  Live service may need `NSProcessInfo.beginActivity` to resist App Nap while
  it is supposed to receive notifications; this is a native option we can add
  later.
- Even a Live webview depends on the service's own notification code. Some
  services only notify when their tab is visible or focused; Kestrel can try
  to keep the page visible in the WebKit sense, but the service may still
  suppress notifications. That is service-specific.

### Recommended defaults

- The **active** service is always Live.
- The user can mark 1–3 services as **Live** (the ones whose notifications
  matter most).
- All other services default to **Periodic** (e.g., every 10–15 minutes for
  45 seconds) or **Manual**, depending on the user's patience.
- No global "wake every service" default. This directly addresses the memory
  churn that makes Ferdium heavy.

### Acceptance test

1. Mark a test service **Live**, switch away, change its title in the page, and
   confirm the badge updates while it is hidden.
2. Mark another service **Periodic** with a 1-minute interval, hibernate it,
   and confirm it wakes, updates its badge, and re-hibernates.
3. Mark a third **Manual** and confirm its badge stays frozen while asleep.
4. Confirm only one Periodic service is awake at a time and Live services are
   never evicted by the LRU cap.

---

### 3. Quick switch and workspaces

**Quick switch** (`⌘K`) is high value and low complexity:

- Fuzzy search over service names and hosts.
- Recent services first.
- Show unread badges and sleeping state.
- Enter opens/wakes; arrows/Tab navigate.
- `⌘1…9` stays for muscle memory.

**Workspaces** are a natural memory boundary:

- Each service belongs to a workspace.
- Switching workspaces unloads the previous workspace's services (unless
  `keepLoaded` or a per-workspace "keep loaded" flag).
- Workspace switcher in the sidebar/ribbon.
- Workspaces should be optional; users with 2–3 services do not need them.

This lets a user keep "Work" and "Personal" services separated and only pay
for the active context.

### 4. Notifications, badges, and Do Not Disturb

Ferdium's notification/badge handling is more accurate than title parsing
because recipes inject service-specific hooks.

**Native notifications**

- Use `tauri-plugin-notification` / macOS `UNUserNotificationCenter`.
- Intercept `window.Notification` in service pages and route to Rust.
- Clicking a notification should focus Kestrel and activate the service.
- This requires a carefully scoped bridge. Options:
  - A custom `WKScriptMessageHandler` (native, no Tauri IPC exposure).
  - A narrow Tauri command allowed only for `svc-*` webviews, with a strict
    payload schema and no other permissions.
  - Do **not** grant service pages the general Tauri IPC surface.
- Per-service notification toggle and mute; global/scheduled DND.
- Native notifications are the main missing parity feature for a messaging
  wrapper.

**Badge source API**

- Keep the title observer as a generic fallback.
- Add an optional per-service badge script/selector (recipe-lite) that can read
  a DOM element or call a small `setBadge(count, dot)` hook.
- Distinguish direct vs indirect unread counts, like Ferdium recipes
  (`setBadge(direct, indirect)`), for services like Slack/Discord.
- Optional media badge (now playing) is lower priority.

### 5. Service parity (recipes-lite)

Do not clone Ferdium's recipe marketplace. Add a small set of user-controlled
service capabilities:

- Custom CSS per service (injected after load).
- Custom JS per service (advanced; opt-in, with a warning).
- Per-service zoom.
- Spellcheck language.
- Per-service proxy (Tauri `proxy_url` supports macOS 14+).
- Downloads: hook WebKit downloads to a save dialog; WhatsApp/Telegram file
  downloads currently fall through the cracks.
- Session clear: cookies/cache/local storage per service.
- Reload/retry/offline overlay: retry failed loads, show a clean error instead
  of a blank view.

A single "Advanced" section in the Edit dialog can hold CSS/JS/zoom/spellcheck;
a separate "Danger zone" can clear sessions.

### 6. Platform and packaging

Ferdium has these; they are not memory features but are expected for daily use:

- Tray/menu-bar menu with unread, quick switch, hibernate all, show/hide.
- Launch at login.
- Window-state persistence (size/position).
- Auto-update.
- Strict production CSP (Stage 1 left it `null` for Vite).
- Signed/notarized DMG and app icon.
- Export/import config and an optional local backup.
- App lock / Touch ID (Ferdium has this; useful on shared Macs).

---

## What not to copy

- **Electron/Chromium**: defeats the native-WebKit memory goal.
- **Always-loaded service webviews**: the core reason Ferdium is heavy.
- **Auto-wake every service by default**: reload storms and memory spikes.
  Make periodic unread refresh opt-in and staggered.
- **Recipe marketplace/remote account sync**: complexity and a network
  dependency; start with local per-service scripts.
- **Broad IPC exposure to remote pages**: notifications/badges must use a
  narrow, audited bridge.
- **`keepAllWorkspacesLoaded` as a default**: a memory footgun; offer it only
  as an explicit per-workspace pin.

---

## Recommended Stage 3 scope

I suggest splitting Stage 3 into a memory core and a parity layer, rather than
trying to match all of Ferdium at once.

### Stage 3.1 — Memory governor (the reason to build this app)

- Per-service `hibernateEnabled`, `keepLoaded`, `lastUrl`.
- Per-service **notification policy**: Live / Periodic / Manual, with
  `background_throttling` (`Disabled`, `Throttle`, `Suspend`) applied to match.
- Loaded-service cap + LRU eviction (never evicts Live/pinned until last).
- Memory-pressure guard with hysteresis.
- Media-playing guard.
- Strategy presets (10 s…1 h), hibernate-on-startup, "sleep all inactive".
- Memory dashboard (loaded/sleeping count, best-effort WebKit memory).
- Periodic checks wake at most one service at a time for a short window, with
  jitter; disabled under memory pressure/battery.

**Acceptance:** with 10 services and a cap of 3, switching through all of them
never leaves more than 3 WebKit views alive; Live services still update badges
while hidden; Periodic services wake/refresh/re-hibernate one at a time; waking
restores the last URL when possible.

**Implemented (backend + shell):**

- `config.rs` schema v3: `NotificationPolicy`, `hibernateEnabled`,
  `keepLoaded`, `lastUrl`, `idleSeconds`, `hibernateOnStartup`,
  `maxLoadedInactive`, `memoryGuardEnabled`, `hibernateActiveUnderPressure`,
  `periodic*`. Legacy `idleMinutes` migrates automatically; numeric values are
  clamped on load.
- `webviews.rs`: policy-aware throttling, LRU eviction before `add_child`,
  media state, debounced last-URL capture, periodic poll windows, sleep reasons.
- `governor.rs`: 10-second maintenance cycle, idle/periodic actions, memory
  guard with a 60-second cooldown and 12/7/4% levels, governor status command.
- `power.rs`: `NSWorkspace` sleep, display sleep, and fast-user-switch observers
  hibernate services and pause periodic checks.
- Shell: per-service policy controls, expanded settings, live Memory governor
  dialog (memory level, loaded/sleeping counts, LRU rank, media, sleep reasons).

**Deviations from the original sketch:** Live views are fully exempt from idle
and LRU eviction (not merely last in line), because unloading a Live service
defeats its purpose; only the <4% emergency guard can unload one. Periodic
intervals are clamped to at least 60 seconds. "Battery" pause is not
implemented yet; pressure and sleep/lock pauses are.

**Reload caveat:** wake restores `lastUrl` and the WebKit profile, but not
scroll position, in-page form drafts, or unsaved composer text. WebKit may
share WebContent processes between views, so view count is the reliable
metric.

### Stage 3.2 — Quick switch and workspaces

- `⌘K` fuzzy switcher with recent/unread/sleeping state.
- Optional workspaces; switching hibernates the previous workspace unless
  pinned.
- Tray/menu-bar menu with quick switch, unread, sleep-all, show/hide.

**Acceptance:** a 20-service setup can switch contexts without all services
loaded; quick switch opens/wakes in under a second (from cache/profile).

**Implemented in Stage 3.2 (quick switch + notification/badge bridge):**

- `⌘K` opens a modal palette from the native View menu or the shell. It ranks
  services by fuzzy match over name and host, starts with the persisted recents
  order list, and shows unread count/dot, active/awake/sleeping/idle state, and
  the service's notification policy. Enter activates; arrows navigate; Escape
  closes.
- Selection uses the existing `activate_service` path, so it wakes hibernated
  services through the Stage 3.1 LRU/capacity eviction instead of creating an
  unbounded second activation path.
- Native notifications are emitted from Rust when a **loaded** service's unread
  count increases or a new dot appears. The unread poller is the only source;
  remote pages never receive notification commands. The macOS notification
  click handler carries only a `serviceId` in the notification payload, brings
  Kestrel forward, and switches to that service.
- Per-service `muted` suppresses notifications (and the Dock aggregate), and a
  daily scheduled DND window suppresses native notifications while badges keep
  updating. DND supports overnight ranges.
- Badge sources: the existing title parser remains the fallback. A per-service
  CSS selector (text/`data-count`, non-numeric = dot) or a user-supplied
  page-context script returning `{count, dot}` can override it. Both run only
  inside the service page, with no Tauri IPC or app state; saving either
  reloads that service so the new initializer applies.
- Notifications require the service view to be loaded. Live views are polled
  continuously; Periodic views are polled during their existing single poll
  window; Manual views only while active/loaded. No service is woken just to
  produce a notification, avoiding mass wake storms.
- External links are handled by a per-frame click interceptor plus a scoped
  sentinel. The interceptor catches anchors in Gmail's email iframe and pages
  that use `target=_blank`/`window.open`, unwraps Google's
  `google.com/url?q=…`, and navigates to a sentinel. The native policy opens
  only sentinel targets in the system browser; arbitrary off-origin
  navigations remain embedded so challenge iframes such as reCAPTCHA and
  Cloudflare do not launch a browser. Internal/auth popups are allowed as
  managed Tauri WebKit windows using the caller's configuration, which shares
  the service profile and lets OAuth flows complete and post back. The popup
  closes itself after the callback returns to the service (or a blank callback
  page), so no white orphan window remains. Unrelated popups still go to the
  system browser. A per-service `openLinksExternally`
  toggle preserves embedded flows if needed.
- The active service keeps its sidebar badge, and all non-muted services
  (including the focused active service) contribute to the Dock and tray
  badges. Native notification banners remain suppressed for the active service
  while the window is focused.
- An optional full-bleed mode hides Kestrel's own top bar and expands the
  service view under the traffic lights; the macOS menu bar is unaffected and
  the window remains draggable from the sidebar's top strip.
- Dot-only title badges are opt-in per service (`showDotBadge`, default off),
  except new Discord services where they are enabled automatically; upgrading
  older configs enables it once for existing Discord services. Some other
  services keep a leading dot in the title after everything is read; numeric
  counts remain the reliable badge source, and native notifications do not
  depend on the dot-badge display setting.

**Additional catalog:** the Add Service dialog now exposes a searchable
quick-add catalog generated from Ferdium's 441 MIT-licensed recipes. Entries
with a concrete service URL prefill name/URL/UA; team- or server-specific
recipes prefill the name and a URL hint but leave the URL for the user. This is
metadata only, not a port of Ferdium's recipe runtime.

**Delivered in Stage 3.3:** workspaces and the tray/menu-bar menu. Quick switch
shipped in Stage 3.2.

### Stage 3.3 — Workspaces, recipes-lite, tray, and packaging docs

Implemented:

- **Workspaces.** Services carry a `workspaceId`; the config stores
  `workspaces` plus `activeWorkspaceId` (schema v4, migrated automatically).
  The sidebar, quick switch, native Services menu, and tray only show the
  active workspace. Switching workspaces updates the active service and
  **hibernates every view in the previous workspace** unless it is pinned
  (`keepLoaded`) or playing media. Live services preload only inside the active
  workspace. This deliberately avoids Ferdium's `keepAllWorkspacesLoaded`
  default and its memory cost. Workspaces can be created, renamed, and deleted
  from the sidebar footer; deleting one moves its services to a remaining
  workspace.
- **Recipes-lite service controls.** Per-service custom CSS and JavaScript with
  separate enable toggles, injected as WebKit initialization scripts so they
  survive every navigation. The script runs in page context only and has no
  Tauri IPC. Also: an editor zoom preset (`set_zoom`), a spellcheck toggle
  (HTML `spellcheck` attribute applied at document start), a stored proxy field
  (WKWebView uses the macOS system proxy in this build), Downloads routed to
  `~/Downloads` with collision-safe names via `on_download`, a session clear
  action using `clear_all_browsing_data`, and an offline/retry overlay driven by
  the `online`/`offline` events. Editing any of these reloads that service so
  the new initialization scripts take effect.
- **Menu-bar tray.** A template icon with the unread count (or a dot) as its
  title, plus Show/Hide Kestrel, Quick Switch, a workspace submenu, Sleep Other
  Services, and Quit. Unread, workspace, and window-visibility changes rebuild
  the menu. Closing the window still only hides it; quitting from the tray uses
  `app.exit(0)`.
- **Packaging documentation.** Build and signing/notarization caveats are in
  `README.md` ("Packaging a DMG") and below.

**Acceptance:** switching workspaces releases the previous workspace's views;
custom CSS/JS persists across navigation; the tray shows unread state and can
switch workspaces, sleep inactive services, and quit cleanly.

### Stage 3.4 — Packaging and hardening

Implemented in launch prep:

- Launch at login through a macOS login item.
- Global Do Not Disturb in Settings, the tray, and the View menu.
- Config export/import with a pre-import backup and restart.
- Diagnostics: copied report, app/config paths, and config-folder shortcut.
- Auto-update client with signed updater artifacts, a release workflow, and
  GitHub Releases `latest.json` plumbing.

Remaining:

- Strict production CSP, app lock/Touch ID, and a signed/notarized DMG for
  distribution. The update endpoint must point at a published Kestrel release
  repository, and a Developer ID Application certificate is required.

### macOS packaging notes

Local ad-hoc build:

```bash
cd webdeck
cargo tauri build
# Universal Apple Silicon + Intel:
cargo tauri build --target universal-apple-darwin
# DMG only:
cargo tauri build --bundles dmg
```

Outputs land in `src-tauri/target/release/bundle/` (`macos/Kestrel.app` and
`dmg/Kestrel_<version>_<arch>.dmg`; universal builds use
`target/universal-apple-darwin/release/bundle/`). The build runs
`npm run build` first, so `dist/` must be current and `cargo tauri` must be on
`PATH`.

Without a Developer ID the app is ad-hoc signed. It runs locally, but a DMG
copied to another Mac is quarantined by Gatekeeper. For a distributed build:

1. Sign with a **Developer ID Application** certificate. Tauri reads
   `APPLE_SIGNING_IDENTITY` (or `bundle.macOS.signingIdentity`) and the
   `entitlements` plist if one is configured.
2. Notarize with `xcrun notarytool submit <dmg> --apple-id … --team-id … --password … --wait`
   (or let Tauri do it with `APPLE_ID`, `APPLE_PASSWORD`/`APPLE_API_KEY`, and
   `APPLE_TEAM_ID`).
3. Staple the ticket: `xcrun stapler staple <dmg>` and verify with
   `spctl --assess --type open --context context:primary-signature -v <dmg>`.

macOS / WKWebView caveats:

- Kestrel targets macOS 14+ because per-service WebKit data stores and the
  tested Tauri/wry APIs assume it. WebKit is supplied by the OS; there is no
  bundled Chromium and no Widevine, so DRM video may not play.
- Each loaded service is a separate WebKit content process. Hibernation and the
  memory governor are the main controls; workspaces add another boundary.
- Some sites sniff the embedded browser. Google account services require the
  **Safari macOS** User-Agent; Widevine/DRM services may still refuse.
- Microphone/camera prompts use the `Info.plist` usage strings generated by
  Tauri. The app is not App-Sandboxed; it needs network and WebKit access, and
  a sandboxed Mac App Store build would need a different entitlement and
  download strategy.
- Custom service CSS/JS runs with the page's privileges but without Tauri IPC
  or app data. Treat pasted scripts as you would a browser userscript.
- Clearing a service's data destroys its WebKit data store for that profile;
  the user must sign in again. Config and caches live under
  `~/Library/Application Support/com.kestrel.desktop/`.
- Kestrel uses the bundle identifier `com.kestrel.desktop`. On first launch
  after the rename it copies the legacy `com.webdeck.app` config, icons, window
  state, WebKit stores, cookies, and HTTP storage into the new identifier, so
  existing service sign-ins survive. The old folder is left in place as a
  backup.

This is deliberately more than one release's worth. Stage 3.3 covers
workspaces, recipes-lite, the tray, and packaging documentation. Launch at
login, global DND, export/import, diagnostics, and the auto-update client are
complete; strict CSP, app lock, and distribution signing remain Stage 3.4.

---

## Technical notes for Kestrel

### Memory pressure

- `sysinfo` is the simplest cross-platform way to read free/available memory;
  macOS `host_statistics64` gives more precise VM stats.
- Poll every 30–60 s, not continuously.
- Act on thresholds with hysteresis:
  - available < 12% → hibernate inactive LRU.
  - available < 7% → hibernate all but `keepLoaded`/active.
  - available < 4% → hibernate active too; show sleeping screen.
- Cooldown at least 60 s; never evict the service the user is interacting with
  unless critical.

### Media detection

Injected script:

```js
window.__WEBDECK_MEDIA_PLAYING__ = false;
const update = () => {
  window.__WEBDECK_MEDIA_PLAYING__ = Array.from(document.querySelectorAll("audio,video"))
    .some((el) => !el.paused && !el.ended && el.readyState > 2);
};
["play","pause","ended","emptied","volumechange"].forEach((event) =>
  document.addEventListener(event, update, true)
);
setInterval(update, 3000);
```

Rust polls this alongside `__WEBDECK_UNREAD__`; `canHibernate` returns false
while true. WebRTC calls may not create `<audio>` elements; optional
`getUserMedia` wrapping can cover camera/mic use.

### LRU

- Track `last_used` per service (set on activation and on user input inside the
  view if detectable).
- When loading a new service, if loaded count > cap, choose the oldest
  inactive, non-pinned, non-media service and hibernate it.
- Do this **before** creating the new view, so peak memory stays bounded.

### Last URL

- On `on_page_load(Finished)`, persist the URL if it is `http(s)` and not an
  auth/error page.
- Debounce writes to config (e.g. 1 s).
- On wake, navigate to `lastUrl`; if the load fails, navigate to `homeUrl`.
- Privacy: URLs can contain tokens; keep them in the local config only and
  document it.

### Notifications bridge

Preferred: a native `WKScriptMessageHandler` for `notification` messages, with
a strict payload (`title`, `body`, `serviceId`, `tag`) and no access to Tauri
commands. Fallback: a single Tauri command exposed to `svc-*` with an explicit
capability and payload validation. Either way, do not expose general IPC to
service pages.

### Badges

- Keep the title observer as the generic source.
- Add `badgeScript` (per service) that runs at document start and sets
  `window.__WEBDECK_UNREAD__ = {count, dot, direct, indirect}`.
- For direct/indirect, use the same object shape; Dock aggregation can prefer
  direct counts if configured.

---

## Open decisions before implementation

1. **How aggressive should the default cap be?** e.g. 1 active + 2 inactive;
   or 1 active + 3 inactive?
2. **Should the active service be hibernated under critical memory pressure?**
   I would say yes only below ~4% free, with a clear sleeping screen.
3. **Notification policy defaults**: active + N Live services, everything else
   Periodic or Manual? My suggestion: active is Live; up to two more can be
   marked Live; all others default to Periodic at 10–15 minutes with a 45 s
   window, or Manual if the user does not care. This replaces the "periodic
   unread refresh" decision with an explicit per-service policy.
4. **Workspaces now or Stage 4?** They are a natural eviction boundary but add
   UI complexity.
5. **Notifications bridge**: native message handler (more work, cleaner
   security) vs. a narrowly scoped Tauri command (faster, must be audited).
6. **Recipes**: local custom CSS/JS only, or a small badge-script format? A
   badge-script format gives most of Ferdium's accuracy without a marketplace.

---

## Suggested next step

Start Stage 3 with **memory governor** work: per-service hibernate/keep-loaded
and notification policies, Live background throttling, LRU cap, memory-pressure
guard, media guard, last-URL restore, and the memory dashboard. That directly
addresses the reason for replacing Ferdium and is a genuine native advantage.
Quick switch and notifications can follow in the same stage or a 3.2 if you
prefer smaller releases.
