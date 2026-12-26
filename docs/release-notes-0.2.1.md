# Kestrel 0.2.1 — Proton sign-in fix and remote-view hardening

Kestrel is a native macOS workspace that puts Gmail, Discord, Slack, WhatsApp,
Notion — any web app — into one quiet window.

This is a focused hardening release for service compatibility and privacy.

## Download

- **Kestrel_0.2.1_universal.dmg** — Apple Silicon + Intel
- Requires **macOS 14 Sonoma or newer**
- See **SHA256SUMS.txt** for checksums
- Already on 0.2.0? Use **Kestrel → Check for Updates…** or **Settings →
  Updates** to install 0.2.1 automatically.

### First launch

This build is **ad-hoc signed and not built with a Developer ID**. macOS may
block the first launch with “Apple cannot check it for malicious software” or
“Kestrel is damaged.”

1. Open the DMG and drag **Kestrel** into **Applications**.
2. In Applications, **right-click Kestrel → Open**, then confirm.
3. If macOS still blocks it, run:

   ```bash
   xattr -dr com.apple.quarantine /Applications/Kestrel.app
   ```

## What's new in 0.2.1

### Proton Mail sign-in fixed

- Proton Mail free accounts no longer hit the misleading *“Unlock access by
  upgrading to any paid Proton Mail plan”* error after a session expires.
- Proton's web client detects Tauri through `window.isTauri` and was mistaking
  Kestrel for Proton's own desktop app, which requires a paid plan for new
  sign-ins. Kestrel now hides Tauri's bootstrap globals from every service
  view.

### Hardened remote service views

- Service webviews and managed sign-in popups no longer expose any Tauri
  globals or IPC bridge (`window.isTauri`, `window.__TAURI_INTERNALS__`,
  `window.ipc`).
- Remote pages keep only Kestrel's own scoped observers and per-service
  custom CSS/JavaScript.
- The trusted Kestrel shell keeps its Tauri APIs unchanged.
- No config migration or profile reset is needed; existing services, cookies,
  workspaces, and settings are preserved.

### If you added a workaround UA for Proton

You can reset Proton Mail's User-Agent to **Safari macOS** or **Default
WebKit** after updating. Keeping the custom ChromeOS User-Agent also continues
to work.

## Verification

- `SHA256SUMS.txt` contains checksums for the DMG and updater archive.
- Updater artifacts: `Kestrel_universal.app.tar.gz`,
  `Kestrel_universal.app.tar.gz.sig`, and `latest.json`. Updates are verified with the minisign public key embedded in
  the app before installation.

## License

MIT. See `LICENSE` in the repository.
