//! Download tracking for the shell's Downloads panel.
//!
//! WKWebView's Tauri hook reports request/finish but not progress. We choose
//! the destination ourselves and poll its file size while the transfer runs,
//! then emit the full recent-download list to the trusted shell.

use crate::{AppState, MAIN_WEBVIEW};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Downloading,
    Completed,
    Failed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub id: String,
    pub filename: String,
    pub url: String,
    pub host: String,
    #[serde(skip_serializing)]
    pub path: String,
    pub bytes: u64,
    pub status: DownloadStatus,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsPayload {
    pub downloads: Vec<DownloadEntry>,
}

#[derive(Default)]
pub struct DownloadManager {
    entries: Mutex<Vec<DownloadEntry>>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn emit(app: &AppHandle, downloads: Vec<DownloadEntry>) {
    let _ = app.emit_to(
        MAIN_WEBVIEW,
        "downloads-changed",
        DownloadsPayload { downloads },
    );
}

fn notify_download(app: &AppHandle, filename: &str, success: bool) {
    let allowed = app
        .try_state::<AppState>()
        .map(|state| {
            let store = state.store.lock().unwrap();
            !crate::notifications::dnd_active(&store.config().settings)
        })
        .unwrap_or(true);
    if !allowed {
        return;
    }

    use tauri_plugin_notification::NotificationExt;
    let title = if success {
        "Download complete"
    } else {
        "Download failed"
    };
    if let Err(error) = app
        .notification()
        .builder()
        .title(title)
        .body(filename)
        .show()
    {
        eprintln!("kestrel: could not show download notification: {error}");
    }
}

impl DownloadManager {
    pub fn snapshot(&self) -> Vec<DownloadEntry> {
        self.entries.lock().unwrap().clone()
    }

    pub fn start(&self, app: &AppHandle, url: &Url, path: &Path) {
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
            .to_string();
        let entry = DownloadEntry {
            id: Uuid::new_v4().to_string(),
            filename,
            url: url.to_string(),
            host: url.host_str().unwrap_or_default().to_string(),
            path: path.display().to_string(),
            bytes: 0,
            status: DownloadStatus::Downloading,
            started_at: now_ms(),
            finished_at: None,
        };
        let snapshot = {
            let mut entries = self.entries.lock().unwrap();
            entries.insert(0, entry.clone());
            entries.truncate(30);
            entries.clone()
        };
        emit(app, snapshot);

        let monitor_app = app.clone();
        let id = entry.id;
        let monitor_path = path.to_path_buf();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(300));
            let Some(state) = monitor_app.try_state::<AppState>() else {
                break;
            };
            let (active, previous_bytes) = {
                let entries = state.downloads.entries.lock().unwrap();
                match entries.iter().find(|item| item.id == id) {
                    Some(item) if item.status == DownloadStatus::Downloading => (true, item.bytes),
                    _ => (false, 0),
                }
            };
            if !active {
                break;
            }
            let bytes = fs::metadata(&monitor_path)
                .map(|meta| meta.len())
                .unwrap_or(previous_bytes);
            if bytes != previous_bytes {
                let snapshot = {
                    let mut entries = state.downloads.entries.lock().unwrap();
                    if let Some(item) = entries.iter_mut().find(|item| item.id == id) {
                        item.bytes = bytes;
                    }
                    entries.clone()
                };
                emit(&monitor_app, snapshot);
            }
        });
    }

    pub fn finish(&self, app: &AppHandle, url: &Url, success: bool) {
        let url_str = url.as_str();
        let result = {
            let mut entries = self.entries.lock().unwrap();
            let Some(index) = entries
                .iter()
                .position(|item| item.url == url_str && item.status == DownloadStatus::Downloading)
            else {
                return;
            };
            {
                let entry = &mut entries[index];
                entry.status = if success {
                    DownloadStatus::Completed
                } else {
                    DownloadStatus::Failed
                };
                if success {
                    entry.bytes = fs::metadata(&entry.path)
                        .map(|meta| meta.len())
                        .unwrap_or(entry.bytes);
                }
                entry.finished_at = Some(now_ms());
            }
            (entries.clone(), entries[index].filename.clone())
        };
        let (snapshot, filename) = result;
        emit(app, snapshot);
        notify_download(app, &filename, success);
    }

    pub fn reveal(&self, id: &str) -> Result<(), String> {
        let path = {
            let entries = self.entries.lock().unwrap();
            entries
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| PathBuf::from(&entry.path))
                .ok_or_else(|| "That download is no longer listed.".to_string())?
        };
        if !path.exists() {
            return Err("That file is no longer in Downloads.".into());
        }
        Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not reveal the file in Finder: {error}"))
    }
}
