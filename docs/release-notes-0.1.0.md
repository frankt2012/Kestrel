# Kestrel 0.1.0 — first public build

![Kestrel](https://raw.githubusercontent.com/frankt2012/Kestrel/main/docs/screenshots/04-services.png)

Kestrel is a native macOS workspace that puts Gmail, Discord, Slack, WhatsApp,
Notion — any web app — into one quiet window. Each service runs in its own
isolated WKWebView with a Safari-class User-Agent, so sites behave normally
without the memory cost of a separate Chromium per app.

## Download

- **Kestrel_0.1.0_universal.dmg** — Apple Silicon + Intel
- Requires **macOS 14 Sonoma or newer**
- See **SHA256SUMS.txt** for checksums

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

## Highlights

- Per-service native WebKit views with isolated cookies and User-Agent presets.
- Memory governor: idle hibernation, media guards, macOS memory-pressure
  handling, and LRU limits.
- Workspaces, `⌘K` Quick Switch, `⌘1`–`⌘9` service jumps.
- Native notifications, unread badges, per-service mute, and global/scheduled
  Do Not Disturb.
- Menu-bar tray, launch at login, close-to-tray, and window-state restore.
- Custom CSS/JavaScript, zoom, spellcheck, downloads, and per-service data
  clearing.
- JSON backup/restore, diagnostics, and config-folder shortcuts.
- Signed auto-updates from GitHub Releases.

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
