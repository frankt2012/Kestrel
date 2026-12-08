# Releasing Kestrel

## Repository assumption

The updater endpoint in `src-tauri/tauri.conf.json` currently points at:

```
https://github.com/frankt2012/kestrel/releases/latest/download/latest.json
```

If the repository is renamed, change that URL too. The release workflow lives at
`.github/workflows/release.yml` and assumes the Kestrel repository root.

## Required Apple credentials

Signing a public build needs a **Developer ID Application** certificate, not an
Apple Development certificate. This machine currently has only an Apple
Development identity, which can run locally but cannot produce a
Gatekeeper-accepted distribution.

1. In the Apple Developer portal, create **Developer ID Application**.
2. Install the certificate and its private key in the login keychain.
3. Create an app-specific password for notarization.
4. Note the Apple Team ID.

## Updater signing key

A minisign keypair was generated for this build:

- Private key: `~/.tauri/kestrel-updater.key`
- Password: `~/.tauri/kestrel-updater-password`
- Public key: committed in `src-tauri/tauri.conf.json` under
  `plugins.updater.pubkey`

Back up the private key and password somewhere safe. If either is lost,
existing installs cannot verify future updates. Never commit the private key.

Generate a replacement with:

```bash
cargo tauri signer generate \
  -w ~/.tauri/kestrel-updater.key \
  -p 'your-strong-password' \
  --ci
```

Then copy the new `.key.pub` contents into `plugins.updater.pubkey`.

## GitHub Actions secrets

The workflow can also be started manually from **Actions → release →
Run workflow**. Until the secrets below exist, a real release will fail; the
current 0.1.0 release was built locally with an ad-hoc signature and the updater
key.

Add these repository secrets:

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | base64 of the exported `.p12` Developer ID certificate |
| `APPLE_CERTIFICATE_PASSWORD` | `.p12` export password |
| `APPLE_SIGNING_IDENTITY` | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID` | Apple account email |
| `APPLE_PASSWORD` | App-specific password for notarization |
| `APPLE_TEAM_ID` | Apple Developer Team ID |
| `KEYCHAIN_PASSWORD` | arbitrary password for the CI build keychain |
| `TAURI_SIGNING_PRIVATE_KEY` | contents of `~/.tauri/kestrel-updater.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | contents of `~/.tauri/kestrel-updater-password` |

The workflow imports the certificate into a temporary keychain, builds a
universal macOS app, signs it, notarizes it, generates updater artifacts, and
attaches them to a draft GitHub release. `latest.json` is uploaded by
`tauri-action` so the updater endpoint can resolve it. The workflow creates a
**draft** release first; publish it after verifying the assets and signatures,
otherwise `/releases/latest/download/latest.json` stays unavailable.

## Local signed test build

Set the same Apple and updater environment variables locally, then run:

```bash
export APPLE_SIGNING_IDENTITY='Developer ID Application: Your Name (TEAMID)'
export APPLE_ID='you@example.com'
export APPLE_PASSWORD='app-specific-password'
export APPLE_TEAM_ID='TEAMID'
export TAURI_SIGNING_PRIVATE_KEY="$HOME/.tauri/kestrel-updater.key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$(cat "$HOME/.tauri/kestrel-updater-password")"

cargo tauri build \
  --target universal-apple-darwin \
  --config src-tauri/tauri.release.conf.json
```

The release overlay (`tauri.release.conf.json`) enables
`bundle.createUpdaterArtifacts`. A normal `cargo tauri build` deliberately does
not require the updater key, so local development remains frictionless.

Verify a signed build:

```bash
codesign --verify --deep --strict --verbose=2 /Applications/Kestrel.app
spctl --assess --type execute --verbose=4 /Applications/Kestrel.app
xcrun stapler validate /path/to/Kestrel.dmg
```

## Versioning

The app version lives in:

- `package.json`
- the root `Cargo.toml` workspace package
- `src-tauri/tauri.conf.json`

Bump all three together, commit, and push a `v*` tag. The workflow uses that tag
for the GitHub release; the updater compares the version in `latest.json` with
the installed app version.

## Auto-update flow

- The shell checks for updates silently 12 seconds after launch.
- **Settings → Updates**, **Kestrel → Check for Updates…**, and the tray menu
  can check manually.
- When an update exists, a dialog shows the version and release notes.
- **Install update** downloads the signed updater bundle, emits progress, installs
  it, and relaunches.
- A missing/unpublished repo or offline network is ignored during the silent
  startup check; manual checks show an error.
