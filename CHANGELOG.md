# Changelog

All notable changes to Kestrel are documented here. Kestrel follows semantic
versioning.

## 0.2.2 — 2026-12-28

- **Unread badges now count the active service consistently.** The focused
  service's contribution is no longer dropped from the Dock and tray badges,
  and its sidebar icon keeps showing its unread count or dot. Native
  notification banners still stay quiet for the already-visible active
  service.
- **Discord dot-only badges work out of the box.** New Discord services enable
  `showDotBadge` automatically, and existing Discord services are migrated
  once (config version 5) so titles such as `• Discord` surface in the Dock,
  tray, sidebar, and Quick Switch. The per-service toggle still turns this off.
- Added unit tests for unread aggregation (including active, muted, dot-only,
  and all-read cases) and the Discord config migration.

## 0.2.1 — 2026-12-25

- **Proton Mail sign-in fix and remote-service hardening.** Service webviews
  and auth popups no longer expose Tauri's injected globals or IPC bridge, so
  remote pages cannot see `window.isTauri`, `window.__TAURI_INTERNALS__`, or
  `window.ipc`. This prevents services from mistaking Kestrel for another
  desktop app: Proton Mail's free-account login previously failed after a
  session expiry with error `9200` ("Unlock access by upgrading to any paid
  Proton Mail plan") because Proton detected Tauri and chose its desktop
  client ID. The main Kestrel shell keeps its Tauri APIs unchanged.
- Proton Mail can now use the normal **Safari macOS** or **Default WebKit**
  User-Agent preset again. An existing custom ChromeOS User-Agent workaround
  continues to work and is no longer required.
- Adds a narrow local patch to `tauri-runtime-wry` (`vendor/README.md`) that
  strips Tauri/plugin bootstrap scripts and skips the IPC handler for marked
  remote-content views only.

## 0.2.0 — 2026-12-20

- Right-click **Download Image**, **Download Linked File**, and **Download
  Media** now work in service views. WebKit's context-menu downloads use a
  private navigation-delegate callback that Tauri/Wry did not forward, so
  they previously had no destination delegate and silently did nothing. They
  now save to `~/Downloads`, keep collision-safe extensions, and appear in the
  **Downloads** panel with size, status, completion notifications, and **Show
  in Finder**. Navigation downloads also preserve WebKit's suggested filename
  (including `Content-Disposition` names).
- Service WebKit crashes are recovered in place: when a service's content
  process terminates, Kestrel destroys the dead view, marks the service
  **Needs reload** in the sidebar, Quick Switch, and Memory governor, and shows
  a recovery screen with **Reload service** and **Open in Browser**. Selecting
  the service, clicking its reload action, or pressing `⌘R` recreates the view
  with the same profile and cookies. The shell and sign-in windows recover
  quietly if their content process terminates.
- Trackpad back/forward swipe gestures are enabled on service views, and mouse
  back/forward side buttons navigate service history.
- Downloads are now tracked in a sidebar **Downloads** panel with live size and
  status, an activity/unseen badge, native completion notifications, and
  **Show in Finder**. Download filenames keep their extension when deduplicated.
- The `⌘K` palette now includes app actions alongside services: Do Not
  Disturb, hibernate inactive services, workspace switches, Manage Workspaces,
  Settings, Add Service, Memory Governor, toggle sidebar, and Check for
  Updates.
- Rolling automatic config backups keep the last 5 structural states in a
  `backups/` folder inside the config directory; layout-only saves such as
  switching services do not churn backups.
- Catalog cleanup: removed defunct Flowdock, Microsoft Kaizala, Stride,
  Sendtask, and Magic Level entries (436 presets remain); changed
  BigBlueButton to request a team/server URL instead of pointing at a
  placeholder domain; updated stale URLs for JSON Crack, Scrumpy, and Toggl
  Plan (formerly Teamweek); and added known-host artwork so Postman, Superlist,
  Shad, and Toggl Plan resolve real favicons.
- Workspaces can be reordered by dragging the grip (or with Option+↑/↓ on a
  focused grip), and the Workspaces dialog now shows each workspace's services
  as chips so they can be dragged between workspaces. The service context menu
  also has a **Move to workspace** section.
- Sidebar services keep the standard arrow cursor (instead of the grab-hand
  cursor) while remaining drag-reorderable.
- Sidebar services can be drag-reordered in both the compact icon rail and the
  expanded sidebar, with a lifted row preview, drop markers, auto-scroll, and
  no interference from the native window drag region.
- **Move up** / **Move down** added to the service context menu.
- The top bar is draggable across the empty area of the URL pill, with a
  manual native drag path so window dragging stays reliable.
- Full-bleed views that hide the top bar keep filling the window to the top
  edge while a native transparent drag strip over the top 28 px still moves the
  window and double-click-zooms it.

## 0.1.0 — 2026-12-08

First public macOS build.

### Highlights

- Native Tauri v2 shell with one WKWebView per service, isolated cookie stores,
  and per-service User-Agent overrides.
- Service CRUD with 440+ presets, automatic favicons, custom icons, and drag
  reordering.
- Live / Periodic / Manual wake policies, idle hibernation, startup
  hibernation, LRU limits, media-aware guards, and a memory-pressure governor.
- Workspaces with previous-workspace hibernation.
- `⌘K` Quick Switch, `⌘1`–`⌘9` service jumps, and full keyboard navigation.
- Native notifications, unread title detection, sidebar/Dock badges,
  per-service mute, scheduled Do Not Disturb, and a global DND toggle.
- Menu-bar tray, launch at login, close-to-tray, and persistent window state.
- Custom CSS/JavaScript per service, zoom, spellcheck, downloads,
  external-link handling, and per-service data clearing.
- JSON backup/restore, diagnostics, and config-folder shortcuts.
- Signed auto-updates from GitHub Releases.

### Known limitations

- macOS 14 Sonoma or newer only.
- The build is ad-hoc signed and not notarized; see the release notes for the
  first-launch workaround.
- Windows and Linux ports are planned but not started.

### Distribution

- Universal DMG for Apple Silicon and Intel.
- Updater artifacts (`Kestrel.app.tar.gz`, `.sig`, `latest.json`) are published
  with each release.
