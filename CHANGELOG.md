# Changelog

All notable changes to Kestrel are documented here. Kestrel follows semantic
versioning.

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
