# Kestrel 0.2.2 — consistent unread badges

Kestrel is a native macOS workspace that puts Gmail, Discord, Slack, WhatsApp,
Notion — any web app — into one quiet window.

This is a small polish release focused on unread badges and Dock consistency.

## Download

- **Kestrel_0.2.2_universal.dmg** — Apple Silicon + Intel
- Requires **macOS 14 Sonoma or newer**
- See **SHA256SUMS.txt** for checksums
- Already on 0.2.1? Use **Kestrel → Check for Updates…** or **Settings →
  Updates** to install 0.2.2 automatically.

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

## What's new in 0.2.2

### Consistent Dock, tray, and sidebar badges

- The active service now contributes to the Dock and tray unread totals while
  the window is focused, instead of disappearing until you switch away.
- Active sidebar icons keep showing their unread count or dot, matching the
  Dock, tray, and Quick Switch.
- Native notification banners remain suppressed for the active service while
  it is focused; badges still update normally.

### Discord dot-only badges by default

- New Discord services automatically enable **Show a dot for dot-only title
  activity**, so titles like `• Discord` show up in badges.
- Existing Discord services are migrated once when upgrading to config version
  5; you can still turn the option off per service in the service editor.
- Other services keep the option off by default to avoid stale title dots.

### Compatibility

- No profiles, cookies, workspaces, or existing settings are reset. The only
  config change is the one-time Discord dot-badge default.

## Verification

- `SHA256SUMS.txt` contains checksums for the DMG and updater archive.
- Updater artifacts: `Kestrel_universal.app.tar.gz`,
  `Kestrel_universal.app.tar.gz.sig`, and `latest.json`. Updates are verified
  with the minisign public key embedded in the app before installation.

## License

MIT. See `LICENSE` in the repository.
