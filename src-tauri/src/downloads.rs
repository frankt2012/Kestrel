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

/// Picks a collision-safe path in `~/Downloads` for a WebKit-suggested name.
/// The extension is kept on duplicates (`photo (1).jpg`).
pub fn unique_download_path(app: &AppHandle, suggested: &str) -> PathBuf {
    let dir = app
        .path()
        .download_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let raw = Path::new(suggested)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .unwrap_or("download");
    let (stem, extension) = match raw.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            (stem.to_string(), format!(".{extension}"))
        }
        _ => (raw.to_string(), String::new()),
    };
    let mut candidate = dir.join(raw);
    let mut counter = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{stem} ({counter}){extension}"));
        counter += 1;
    }
    candidate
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
        reveal_path(&path).map_err(|error| format!("Could not reveal the file: {error}"))
    }
}

#[cfg(target_os = "macos")]
fn reveal_path(path: &Path) -> std::io::Result<()> {
    Command::new("open").arg("-R").arg(path).spawn().map(|_| ())
}

#[cfg(windows)]
fn reveal_path(path: &Path) -> std::io::Result<()> {
    Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()
        .map(|_| ())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn reveal_path(_path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Revealing files is not supported on this platform yet.",
    ))
}

#[cfg(target_os = "macos")]
mod context_menu {
    use super::*;
    use block2::DynBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, ProtocolObject, Sel};
    use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
    use objc2_foundation::{
        MainThreadMarker, NSData, NSError, NSObject, NSObjectProtocol, NSString, NSURLResponse,
        NSURL,
    };
    use objc2_web_kit::{WKDownload, WKDownloadDelegate};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static APP: OnceLock<AppHandle> = OnceLock::new();

    thread_local! {
        static DOWNLOAD_DELEGATES: RefCell<HashMap<usize, Retained<ContextDownloadDelegate>>> =
            RefCell::new(HashMap::new());
    }

    struct DelegateIvars {
        app: AppHandle,
        finished: Cell<bool>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = DelegateIvars]
        #[name = "KestrelContextDownloadDelegate"]
        struct ContextDownloadDelegate;

        unsafe impl NSObjectProtocol for ContextDownloadDelegate {}

        unsafe impl WKDownloadDelegate for ContextDownloadDelegate {
            #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
            fn decide_destination(
                &self,
                download: &WKDownload,
                response: &NSURLResponse,
                suggested_filename: &NSString,
                completion_handler: &DynBlock<dyn Fn(*mut NSURL)>,
            ) {
                let app = &self.ivars().app;
                let url_string = unsafe { download.originalRequest() }
                    .and_then(|request| request.URL())
                    .or_else(|| response.URL())
                    .and_then(|url| url.absoluteString())
                    .map(|value| value.to_string());
                let Some(url) = url_string
                    .as_deref()
                    .and_then(|value| Url::parse(value).ok())
                else {
                    completion_handler.call((std::ptr::null_mut::<NSURL>(),));
                    return;
                };

                let path = unique_download_path(app, &suggested_filename.to_string());
                if let Some(state) = app.try_state::<AppState>() {
                    state.downloads.start(app, &url, &path);
                }
                let ns_path = NSString::from_str(&path.to_string_lossy());
                let ns_url = NSURL::fileURLWithPath_isDirectory(&ns_path, false);
                completion_handler.call((Retained::as_ptr(&ns_url) as *mut NSURL,));
            }

            #[unsafe(method(downloadDidFinish:))]
            fn download_finished(&self, download: &WKDownload) {
                let app = &self.ivars().app;
                finish_download(app, download, true);
                self.ivars().finished.set(true);
            }

            #[unsafe(method(download:didFailWithError:resumeData:))]
            fn download_failed(
                &self,
                download: &WKDownload,
                _error: &NSError,
                _resume_data: Option<&NSData>,
            ) {
                let app = &self.ivars().app;
                finish_download(app, download, false);
                self.ivars().finished.set(true);
            }
        }
    );

    fn download_url(download: &WKDownload) -> Option<Url> {
        let value = unsafe { download.originalRequest()? }
            .URL()?
            .absoluteString()?
            .to_string();
        Url::parse(&value).ok()
    }

    fn finish_download(app: &AppHandle, download: &WKDownload, success: bool) {
        let Some(url) = download_url(download) else {
            return;
        };
        if let Some(state) = app.try_state::<AppState>() {
            state.downloads.finish(app, &url, success);
        }
    }

    /// WKWebView's context-menu Download Image/Linked File/Media action emits
    /// the private navigation-delegate callback
    /// `_webView:contextMenuDidCreateDownload:`. Wry's navigation delegate does
    /// not implement it, so the WKDownload never gets a delegate and nothing
    /// happens. Add the optional method before service views are created; each
    /// created download gets our delegate and standard destination handling.
    unsafe extern "C-unwind" fn context_menu_did_create_download(
        _this: *mut AnyObject,
        _cmd: Sel,
        _web_view: *mut AnyObject,
        download_ptr: *mut WKDownload,
    ) {
        if download_ptr.is_null() {
            return;
        }
        let Some(app) = APP.get().cloned() else {
            return;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };

        let download = unsafe { &*download_ptr };
        let alloc = ContextDownloadDelegate::alloc(mtm).set_ivars(DelegateIvars {
            app,
            finished: Cell::new(false),
        });
        let delegate: Retained<ContextDownloadDelegate> = unsafe { msg_send![super(alloc), init] };
        let protocol = ProtocolObject::from_ref(&*delegate);
        unsafe {
            download.setDelegate(Some(protocol));
        }

        let key = download_ptr as usize;
        DOWNLOAD_DELEGATES.with(|slot| {
            let mut delegates = slot.borrow_mut();
            delegates.retain(|_, delegate| !delegate.ivars().finished.get());
            delegates.insert(key, delegate);
        });
    }

    pub fn install(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let selector = sel!(_webView:contextMenuDidCreateDownload:);
        let Some(class) = AnyClass::classes().iter().copied().find(|class| {
            class
                .name()
                .to_string_lossy()
                .contains("WryNavigationDelegate")
        }) else {
            eprintln!("kestrel: could not locate WryNavigationDelegate for context-menu downloads");
            return;
        };
        if class.instance_method(selector).is_some() {
            return;
        }
        let implementation: Imp =
            unsafe { std::mem::transmute(context_menu_did_create_download as *const ()) };
        let added = unsafe {
            objc2::ffi::class_addMethod(
                class as *const AnyClass as *mut AnyClass,
                selector,
                implementation,
                c"v@:@@".as_ptr(),
            )
        };
        if !added.as_bool() {
            eprintln!("kestrel: could not attach context-menu download handler");
        }
    }
}

#[cfg(target_os = "macos")]
pub fn install_context_menu_downloads(app: &AppHandle) {
    context_menu::install(app);
}
