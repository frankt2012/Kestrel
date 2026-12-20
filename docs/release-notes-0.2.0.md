# Kestrel 0.2.0 — navigation, downloads, and recovery

![Kestrel](https://raw.githubusercontent.com/frankt2012/Kestrel/main/docs/screenshots/04-services.png)

Kestrel is a native macOS workspace that puts Gmail, Discord, Slack, WhatsApp,
Notion — any web app — into one quiet window. Each service runs in its own
isolated WKWebView with a Safari-class User-Agent, so sites behave normally
without the memory cost of a separate Chromium per app.

This is the 0.2.0 polish release: faster navigation, visible downloads, service
crash recovery, and refinements across the sidebar, workspaces, and command
palette, while keeping the memory governor and local-only data model unchanged.

## Download

- **Kestrel_0.2.0_universal.dmg** — Apple Silicon + Intel
- Requires **macOS 14 Sonoma or newer**
- See **SHA256SUMS.txt** for checksums
- Already on 0.1.0? Use **Kestrel → Check for Updates…** or **Settings →
  Updates** to install 0.2.0 automatically.

### First launch

This build is **ad-hoc signed and not notarized yet**. macOS may block the first
launch with “Apple cannot check it for malicious software” or “Kestrel is
damaged.”

1. Open the DMG and drag **Kestrel** into **Applications**.
2. In Applications, **right-click Kestrel → Open**, then confirm.
3. If macOS still blocks it, run:

   ```bash
   xattr -dr com.apple.quarantine /Applications/Kestrel.app
   ```

A Developer ID-signed and notarized build is planned.

## What's new in 0.2.0

### Navigation and downloads

- **Natural navigation:** two-finger trackpad back/forward swipes and mouse
  back/forward side buttons navigate each service's history.
- **Downloads panel:** the sidebar **Downloads** button shows active and unseen
  transfers, live file size, status, completion notifications, and **Show in
  Finder**, plus **Open Downloads Folder**.
- **Right-click downloads:** **Download Image**, **Download Linked File**, and
  **Download Media** from the native WKWebView context menu now save to
  `~/Downloads` and appear in the panel.
- **Collision-safe filenames** preserve extensions (`photo (1).jpg`) and keep
  WebKit's suggested filename / `Content-Disposition` name for navigation
  downloads.

### Recovery

- **Service crash recovery:** if WebKit terminates a service's content process,
  Kestrel destroys the dead view, marks the service **Needs reload** in the
  sidebar, Quick Switch, and Memory governor, and shows **Reload service** and
  **Open in Browser**. Selecting the service or pressing `⌘R` recreates it
  with the same profile and cookies.
- The shell and sign-in windows recover quietly if their content process
  terminates.

### Sidebar, workspaces, and palette

- Drag-reorder services in both the compact rail and expanded sidebar, with a
  lifted preview, drop markers, auto-scroll, and **Move up** / **Move down** in
  the context menu and Option+↑/↓ shortcuts.
- Organize workspaces from the Workspaces dialog: drag service chips between
  workspaces, reorder workspaces with the grip (or Option+↑/↓), rename, create,
  and delete workspaces, or use **Move to workspace** in the service menu.
- Refined top-bar window dragging — drag the empty URL-pill area — and a
  full-bleed mode that keeps hidden-toolbar services edge-to-edge while a
  native transparent top strip still moves the window. Double-click zooms.
- The `⌘K` palette now runs app actions alongside services: Do Not Disturb,
  hibernate inactive services, workspace switch, Manage Workspaces, Settings,
  Add Service, Memory Governor, toggle sidebar, Check for Updates, and Open
  Downloads.
- Sidebar service icons use the standard arrow cursor while remaining
  drag-reorderable.

### Reliability and data

- Rolling automatic config backups keep the last 5 structural snapshots in
  `backups/` inside the config folder; layout-only saves such as switching
  services do not churn backups.
- Catalog cleanup: removed five defunct services (436 presets remain), fixed
  stale URLs, made BigBlueButton request a team/server URL, and added known-host
  favicon overrides for Postman, Superlist, Shad, and Toggl Plan.

## Built with AI

Kestrel was built with substantial AI assistance. Its architecture, Rust
backend, TypeScript shell, tests, documentation, and product design were
developed in collaboration with AI coding agents under human direction and
review.

## Platforms

macOS is the current target. **Windows and Linux versions are planned for the
future**; the shell, service model, memory governor, and workspaces are designed
to carry over, but a portable webview layer will replace WKWebView.

## Verification

- `SHA256SUMS.txt` contains checksums for the DMG and updater archive.
- Updater artifacts: `Kestrel.app.tar.gz`, `Kestrel.app.tar.gz.sig`, and
  `latest.json`. Updates are verified with the minisign public key embedded in
  the app before installation.

## License

MIT. See `LICENSE` in the repository.
