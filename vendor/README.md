# Vendored crates

## `tauri-runtime-wry` 2.13.0

This is an unmodified copy of the crates.io `tauri-runtime-wry` 2.13.0 source
except for one local change in `src/lib.rs`:

- If a webview's initialization scripts contain the marker
  `/* kestrel:remote-webview-no-tauri-globals */` (Kestrel inserts it as its
  first custom script on remote-content service views and auth popups), the
  runtime:
  1. removes Tauri's built-in/plugin bootstrap scripts up to and including the
     marker, and
  2. skips installing Wry's IPC handler for that webview.

  This keeps remote pages from seeing `window.isTauri`,
  `window.__TAURI_INTERNALS__`, or `window.ipc`. It also prevents sites such as
  Proton Mail from mistaking Kestrel for Proton's own Tauri desktop app.

Everything else in the crate matches the published version. The root
`Cargo.toml` redirects the dependency with `[patch.crates-io]`.

When upgrading Tauri/Wry, bump this copy and re-apply the marker handling in
`src/lib.rs` (`KESTREL_REMOTE_WEBVIEW_MARKER`, `hide_tauri_globals`). Prefer
upstreaming a supported `WebviewBuilder` option and dropping this patch once
available.
