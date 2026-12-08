use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The app used this bundle identifier before it was renamed to Kestrel.
const LEGACY_ID: &str = "com.webdeck.app";
/// The current bundle identifier. Must match `tauri.conf.json`.
const KESTREL_ID: &str = "com.kestrel.desktop";

/// Copies the old identifier's config, icons, WebKit stores, cookies, and
/// window state into Kestrel's folders once. This runs before Tauri starts, so
/// WebKit has not opened either data store yet.
pub fn legacy_identifier() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return;
    };
    let library = home.join("Library");
    let support = library.join("Application Support");
    let old_support = support.join(LEGACY_ID);
    let new_support = support.join(KESTREL_ID);

    if new_support.join("config.json").exists() || !old_support.join("config.json").exists() {
        return;
    }

    if let Err(error) = copy_dir(&old_support, &new_support) {
        eprintln!("kestrel: could not migrate the old config folder: {error}");
    }

    // WebKit keeps cookies, local storage, and per-service profiles here.
    let old_webkit = library.join("WebKit").join(LEGACY_ID);
    let new_webkit = library.join("WebKit").join(KESTREL_ID);
    if old_webkit.exists() {
        let _ = fs::remove_dir_all(&new_webkit);
        if let Err(error) = copy_dir(&old_webkit, &new_webkit) {
            eprintln!("kestrel: could not migrate the old WebKit data: {error}");
        }
    }

    // Network/cookie side stores used by WebKit and URLSession.
    copy_dir_if_present(
        &library.join("HTTPStorages").join(LEGACY_ID),
        &library.join("HTTPStorages").join(KESTREL_ID),
    );
    copy_file_if_present(
        &library
            .join("Cookies")
            .join(format!("{LEGACY_ID}.binarycookies")),
        &library
            .join("Cookies")
            .join(format!("{KESTREL_ID}.binarycookies")),
    );
    copy_dir_if_present(
        &library
            .join("Saved Application State")
            .join(format!("{LEGACY_ID}.savedState")),
        &library
            .join("Saved Application State")
            .join(format!("{KESTREL_ID}.savedState")),
    );
}

fn copy_dir_if_present(from: &Path, to: &Path) {
    if !from.exists() {
        return;
    }
    let _ = fs::remove_dir_all(to);
    if let Err(error) = copy_dir(from, to) {
        eprintln!("kestrel: could not migrate {}: {error}", from.display());
    }
}

fn copy_file_if_present(from: &Path, to: &Path) {
    if !from.exists() {
        return;
    }
    if let Some(parent) = to.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::copy(from, to) {
        eprintln!("kestrel: could not migrate {}: {error}", from.display());
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let destination = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir(&source, &destination)?;
        } else {
            fs::copy(&source, &destination)?;
        }
    }
    Ok(())
}
