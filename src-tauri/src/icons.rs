#[cfg(not(target_os = "windows"))]
use crate::config::UA_CHROME;
#[cfg(target_os = "windows")]
use crate::config::UA_CHROME_WINDOWS as UA_CHROME;
use crate::config::{IconMode, Service};
use crate::{commands, AppState, MAIN_WEBVIEW};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

const MAX_ICON_BYTES: usize = 4 * 1024 * 1024;

/// Icons live under `<app data>/icons/<service-id>.<ext>`. The shell receives
/// them as data URLs in snapshots, so no asset protocol/CSP changes are needed.
pub struct IconManager {
    dir: PathBuf,
    in_flight: Mutex<HashSet<String>>,
}

impl IconManager {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("Could not locate the app data directory: {error}"))?
            .join("icons");
        fs::create_dir_all(&dir)
            .map_err(|error| format!("Could not create the icon cache: {error}"))?;
        Ok(Self {
            dir,
            in_flight: Mutex::new(HashSet::new()),
        })
    }

    pub fn snapshot(&self, services: &[Service]) -> HashMap<String, String> {
        services
            .iter()
            .filter_map(|service| {
                self.data_url(&service.id)
                    .map(|url| (service.id.clone(), url))
            })
            .collect()
    }

    pub fn data_url(&self, id: &str) -> Option<String> {
        let path = find_icon_file(&self.dir, id)?;
        let mime = mime_for_path(&path)?;
        let bytes = fs::read(&path).ok()?;
        if bytes.is_empty() {
            return None;
        }
        Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    }

    pub fn cached(&self, id: &str) -> bool {
        find_icon_file(&self.dir, id).is_some()
    }

    pub fn remove_cache(&self, id: &str) {
        remove_existing(&self.dir, id);
    }

    /// Fetch/copy an icon in the background. `notify_errors` is true for
    /// explicit user actions, false for silent startup favicon discovery.
    pub fn schedule(&self, app: &AppHandle, service: Service, notify_errors: bool) {
        if service.icon_mode == IconMode::File {
            return;
        }

        let id = service.id.clone();
        if !self.in_flight.lock().unwrap().insert(id.clone()) {
            return;
        }

        let app = app.clone();
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            let result = fetch_for(&dir, &service);
            let state = app.state::<AppState>();
            state.icons.finish(&id);

            match result {
                Ok(()) => {
                    let snapshot = commands::snapshot(&state, None);
                    let _ = app.emit_to(MAIN_WEBVIEW, "state-changed", snapshot);
                }
                Err(error) => {
                    eprintln!("kestrel: icon fetch failed for {}: {error}", service.name);
                    if notify_errors {
                        let _ = app.emit_to(MAIN_WEBVIEW, "icon-error", error);
                    }
                }
            }
        });
    }

    pub fn apply_local_bytes(&self, id: &str, bytes: &[u8], filename: &str) -> Result<(), String> {
        if bytes.len() > MAX_ICON_BYTES {
            return Err("That icon is larger than 4 MB.".into());
        }

        let ext = Path::new(filename)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_lowercase();

        let allowed = matches!(ext.as_str(), "png" | "svg" | "icns" | "ico");
        if !allowed {
            #[cfg(target_os = "windows")]
            return Err("Choose a PNG, SVG, or ICO file.".into());
            #[cfg(not(target_os = "windows"))]
            return Err("Choose a PNG, SVG, ICNS, or ICO file.".into());
        }

        let format = detect_format(bytes, "")
            .ok_or_else(|| "That file does not look like a supported image.".to_string())?;

        match (ext.as_str(), format) {
            ("png", ImageFormat::Png)
            | ("svg", ImageFormat::Svg)
            | ("icns", ImageFormat::Icns)
            | ("ico", ImageFormat::Ico) => {}
            _ => return Err("The file contents do not match its extension.".into()),
        }

        write_icon(&self.dir, id, bytes, format)
    }

    fn finish(&self, id: &str) {
        self.in_flight.lock().unwrap().remove(id);
    }
}

/// Called once at startup for services whose icon cache is missing.
pub fn spawn_startup_fetch(app: AppHandle) {
    let services = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        store.config().services.clone()
    };

    for service in services {
        if service.icon_mode == IconMode::File {
            continue;
        }
        let state = app.state::<AppState>();
        if !state.icons.cached(&service.id) {
            state.icons.schedule(&app, service, false);
        }
    }
}

/// Keeps auto icons in sync when a service URL changes and fills a missing
/// custom-URL icon.
pub fn refresh_after_save(app: &AppHandle, service: &Service, url_changed: bool) {
    if service.icon_mode == IconMode::File {
        return;
    }

    let state = app.state::<AppState>();
    if url_changed && service.icon_mode == IconMode::Auto {
        state.icons.remove_cache(&service.id);
    }

    let needs_fetch =
        !state.icons.cached(&service.id) || (url_changed && service.icon_mode == IconMode::Auto);
    if needs_fetch {
        state.icons.schedule(app, service.clone(), false);
    }
}

fn fetch_for(dir: &Path, service: &Service) -> Result<(), String> {
    match service.icon_mode {
        IconMode::File => Err("Local icons are applied from a selected file.".into()),
        IconMode::Url => {
            if service.icon_value.trim().is_empty() {
                return Err("The custom icon URL is empty.".into());
            }
            let (bytes, content_type) = download(service.icon_value.trim())?;
            let format = detect_format(&bytes, &content_type)
                .ok_or_else(|| "The custom icon URL did not return an image.".to_string())?;
            if !is_usable_icon(format, &bytes) {
                return Err("That icon is too small to display.".into());
            }
            write_icon(dir, &service.id, &bytes, format)
        }
        IconMode::Auto => {
            let candidates = auto_candidates(service)?;
            let mut last_error = "No favicon was found.".to_string();
            for url in candidates {
                match download(&url) {
                    Ok((bytes, content_type)) => {
                        if let Some(format) = detect_format(&bytes, &content_type) {
                            if is_usable_icon(format, &bytes) {
                                return write_icon(dir, &service.id, &bytes, format);
                            }
                            last_error = format!("{url} returned an icon that is too small.");
                        } else {
                            last_error = format!("{url} did not return an image.");
                        }
                    }
                    Err(error) => last_error = error,
                }
            }
            Err(last_error)
        }
    }
}

fn auto_candidates(service: &Service) -> Result<Vec<String>, String> {
    let mut base = Url::parse(&service.url).map_err(|_| {
        "The service URL is not valid, so its favicon cannot be fetched.".to_string()
    })?;
    base.set_path("/");
    base.set_query(None);
    base.set_fragment(None);

    let host = base.host_str().unwrap_or("").to_ascii_lowercase();
    let google_host = is_google_host(&host);
    let product_icon = Url::parse(&service.url)
        .ok()
        .and_then(|url| known_service_icon(&url));

    let mut candidates = Vec::new();
    // Google product pages redirect to a shared sign-in page when there is no
    // session, so their own HTML rarely exposes the product icon. Prefer the
    // known product artwork, then the generic favicon service.
    if let Some(icon) = product_icon {
        candidates.push(icon);
    } else if google_host {
        candidates.push(google_favicon_url(&host));
    }

    candidates.extend(html_icon_candidates(service));
    for path in [
        "favicon.ico",
        "assets/favicon.ico",
        "apple-touch-icon.png",
        "apple-touch-icon-precomposed.png",
        "favicon.png",
        "favicon.svg",
        "favicon-32x32.png",
        "favicon-16x16.png",
    ] {
        if let Ok(url) = base.join(path) {
            candidates.push(url.to_string());
        }
    }

    if is_public_host(&host) {
        // Public favicon resolvers are a useful last resort for sites whose
        // icon is behind auth, a CDN, or a redirect to a sign-in page.
        if !google_host {
            candidates.push(duckduckgo_favicon_url(&host));
            candidates.push(google_favicon_url(&host));
        } else {
            candidates.push(duckduckgo_favicon_url(&host));
        }
        // Yandex returns a transparent 1x1 for hosts it cannot resolve; the
        // dimension guard below rejects those instead of caching a blank tile.
        candidates.push(yandex_favicon_url(&host));
    }

    let mut seen = HashSet::new();
    candidates.retain(|url| seen.insert(url.clone()));
    Ok(candidates)
}

fn is_google_host(host: &str) -> bool {
    host == "google.com" || host.ends_with(".google.com")
}

/// Known artwork for services whose web app is behind a login redirect or
/// whose own favicon probing fails (or points at a placeholder). These are
/// real icons hosted by the service (or its official brand asset).
fn known_service_icon(url: &Url) -> Option<String> {
    if let Some(icon) = google_product_icon(url) {
        return Some(icon);
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let icon = match host.as_str() {
        "web.postman.co" | "www.postman.com" | "postman.com" => {
            "https://www.postman.com/_mk-www-next/icons/favicon-32x32.png"
        }
        "app.superlist.com" | "www.superlist.com" | "superlist.com" => {
            "https://app.superlist.com/favicon.png"
        }
        "my.shad.ir" | "www.shad.ir" | "shad.ir" => {
            "https://upload.wikimedia.org/wikipedia/commons/e/e1/%D9%86%D8%B4%D8%A7%D9%86%E2%80%8C%D9%88%D8%A7%D8%B1%D9%87%D9%94_%D8%B4%D8%A7%D8%AF.svg"
        }
        "plan.toggl.com" | "www.toggl.com" | "toggl.com" => {
            "https://plan.toggl.com/images/meta/icons/favicon-32x32.png"
        }
        _ => return None,
    };
    Some(icon.to_string())
}

/// Google product pages use a shared sign-in origin, and the generic favicon
/// service often returns the Google "G" rather than the product mark. These
/// stable gstatic assets give Keep, Gmail, Drive, and friends their real icons.
fn google_product_icon(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let name = match host.as_str() {
        "mail.google.com" => "gmail",
        "drive.google.com" => "drive",
        "calendar.google.com" => "calendar",
        "meet.google.com" => "meet",
        "chat.google.com" => "chat",
        "keep.google.com" => "keep",
        "voice.google.com" => "voice",
        "sites.google.com" => "sites",
        "docs.google.com" => {
            let path = url.path();
            if path.starts_with("/spreadsheets") {
                "sheets"
            } else if path.starts_with("/presentation") {
                "slides"
            } else if path.starts_with("/forms") {
                "forms"
            } else {
                "docs"
            }
        }
        _ => return None,
    };
    Some(format!(
        "https://www.gstatic.com/images/branding/product/1x/{name}_2020q4_48dp.png"
    ))
}

fn is_public_host(host: &str) -> bool {
    if host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".local")
        || !host.contains('.')
        || host.parse::<std::net::IpAddr>().is_ok()
    {
        return false;
    }
    true
}

fn google_favicon_url(host: &str) -> String {
    format!("https://www.google.com/s2/favicons?domain={host}&sz=64")
}

fn duckduckgo_favicon_url(host: &str) -> String {
    format!("https://icons.duckduckgo.com/ip3/{host}.ico")
}

fn yandex_favicon_url(host: &str) -> String {
    format!("https://favicon.yandex.net/favicon/v2/{host}?size=32")
}

/// Reads `<link rel="...icon...">` declarations from the service page before
/// guessing conventional paths. Sites such as Discord put the icon under an
/// asset path that root-path probing cannot find.
fn html_icon_candidates(service: &Service) -> Vec<String> {
    let Ok(url) = Url::parse(&service.url) else {
        return Vec::new();
    };
    let user_agent = service
        .resolved_user_agent()
        .unwrap_or_else(|| UA_CHROME.to_string());
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent(user_agent)
        .build()
    {
        Ok(client) => client,
        Err(_) => return Vec::new(),
    };
    let response = match client
        .get(url.as_str())
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .send()
    {
        Ok(response) if response.status().is_success() => response,
        _ => return Vec::new(),
    };
    let final_url = response.url().clone();
    let bytes = match response.bytes() {
        Ok(bytes) if bytes.len() <= 2 * 1024 * 1024 => bytes,
        _ => return Vec::new(),
    };
    extract_icon_hrefs(&String::from_utf8_lossy(&bytes), &final_url)
}

fn extract_icon_hrefs(html: &str, base: &Url) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut candidates = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = lower[cursor..].find("<link") {
        let start = cursor + relative;
        let Some(close) = lower[start..].find('>') else {
            break;
        };
        let end = start + close + 1;
        let tag = &html[start..end];
        let tag_lower = &lower[start..end];
        if tag_lower.contains("icon") {
            let rel = attr_value(tag, "rel").unwrap_or_default();
            if rel.to_ascii_lowercase().contains("icon") {
                if let Some(href) = attr_value(tag, "href") {
                    let href = href.trim();
                    if !href.is_empty() && !href.starts_with("data:") {
                        if let Ok(absolute) = base.join(href) {
                            if matches!(absolute.scheme(), "http" | "https") {
                                candidates.push(absolute.to_string());
                            }
                        }
                    }
                }
            }
        }
        cursor = end;
    }
    candidates
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    let bytes = tag.as_bytes();
    let mut index = 0;
    while index + name.len() <= lower.len() {
        if lower[index..].starts_with(&name) {
            let boundary = index == 0
                || lower.as_bytes()[index - 1].is_ascii_whitespace()
                || lower.as_bytes()[index - 1] == b'<';
            if boundary {
                let mut cursor = index + name.len();
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < bytes.len() && bytes[cursor] == b'=' {
                    cursor += 1;
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor >= bytes.len() {
                        return None;
                    }
                    let quote = bytes[cursor];
                    if quote == b'"' || quote == b'\'' {
                        let start = cursor + 1;
                        let end = tag[start..].find(quote as char)? + start;
                        return Some(tag[start..end].to_string());
                    }
                    let end = tag[cursor..]
                        .find(|c: char| c.is_ascii_whitespace() || c == '>')
                        .map(|offset| cursor + offset)
                        .unwrap_or(bytes.len());
                    return Some(tag[cursor..end].to_string());
                }
            }
        }
        index += 1;
    }
    None
}

fn download(url: &str) -> Result<(Vec<u8>, String), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(UA_CHROME)
        .build()
        .map_err(|error| format!("Could not start the icon downloader: {error}"))?;

    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("Could not download {url}: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("{url} returned HTTP {}.", response.status()));
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let bytes = response
        .bytes()
        .map_err(|error| format!("Could not read {url}: {error}"))?
        .to_vec();

    if bytes.is_empty() {
        return Err(format!("{url} returned an empty file."));
    }
    if bytes.len() > MAX_ICON_BYTES {
        return Err(format!("{url} returned an icon larger than 4 MB."));
    }

    Ok((bytes, content_type))
}

#[derive(Clone, Copy)]
enum ImageFormat {
    Png,
    Svg,
    Jpeg,
    Gif,
    Webp,
    Ico,
    Icns,
}

impl ImageFormat {
    fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Ico => "ico",
            Self::Icns => "icns",
        }
    }
}

fn detect_format(bytes: &[u8], content_type: &str) -> Option<ImageFormat> {
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();

    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some(ImageFormat::Png);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some(ImageFormat::Ico);
    }
    if bytes.starts_with(b"icns") {
        return Some(ImageFormat::Icns);
    }

    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    if head.contains("<svg") {
        return Some(ImageFormat::Svg);
    }

    match content_type.as_str() {
        "image/png" => Some(ImageFormat::Png),
        "image/svg+xml" => Some(ImageFormat::Svg),
        "image/jpeg" => Some(ImageFormat::Jpeg),
        "image/gif" => Some(ImageFormat::Gif),
        "image/webp" => Some(ImageFormat::Webp),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some(ImageFormat::Ico),
        "image/icns" | "image/x-icns" => Some(ImageFormat::Icns),
        _ => None,
    }
}

fn is_usable_icon(format: ImageFormat, bytes: &[u8]) -> bool {
    let dimensions = match format {
        ImageFormat::Png => png_dimensions(bytes),
        ImageFormat::Gif => gif_dimensions(bytes),
        ImageFormat::Ico => ico_dimensions(bytes),
        _ => None,
    };
    match dimensions {
        Some((width, height)) => width >= 16 && height >= 16,
        None => true,
    }
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
        Some((
            u32::from_be_bytes(bytes[16..20].try_into().ok()?),
            u32::from_be_bytes(bytes[20..24].try_into().ok()?),
        ))
    } else {
        None
    }
}

fn gif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 10 {
        Some((
            u16::from_le_bytes(bytes[6..8].try_into().ok()?) as u32,
            u16::from_le_bytes(bytes[8..10].try_into().ok()?) as u32,
        ))
    } else {
        None
    }
}

fn ico_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 8 && bytes[0..4] == [0x00, 0x00, 0x01, 0x00] {
        let width = if bytes[6] == 0 { 256 } else { bytes[6] as u32 };
        let height = if bytes[7] == 0 { 256 } else { bytes[7] as u32 };
        Some((width, height))
    } else {
        None
    }
}

fn write_icon(dir: &Path, id: &str, bytes: &[u8], format: ImageFormat) -> Result<(), String> {
    remove_existing(dir, id);

    match format {
        ImageFormat::Ico => {
            let ico_path = dir.join(format!("{id}.ico"));
            fs::write(&ico_path, bytes)
                .map_err(|error| format!("Could not cache the ICO: {error}"))?;
            #[cfg(target_os = "macos")]
            {
                // Prefer PNG (Safari renders it everywhere); keep the ICO if
                // sips cannot decode it. Chromium/WebView2 can render ICO
                // directly, so Windows keeps the cached ICO.
                let png_path = dir.join(format!("{id}.png"));
                if convert_with_sips(&ico_path, &png_path).is_ok() {
                    let _ = fs::remove_file(&ico_path);
                }
            }
            Ok(())
        }
        ImageFormat::Icns => {
            let icns_path = dir.join(format!("{id}.icns"));
            fs::write(&icns_path, bytes)
                .map_err(|error| format!("Could not cache the ICNS: {error}"))?;
            #[cfg(target_os = "macos")]
            {
                let png_path = dir.join(format!("{id}.png"));
                let converted = convert_with_sips(&icns_path, &png_path);
                let _ = fs::remove_file(&icns_path);
                converted.map_err(|_| "Could not convert that ICNS file.".to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = fs::remove_file(&icns_path);
                Err("ICNS icons are supported on macOS only. Use PNG or SVG.".into())
            }
        }
        other => {
            let path = dir.join(format!("{id}.{}", other.ext()));
            fs::write(path, bytes).map_err(|error| format!("Could not cache the icon: {error}"))
        }
    }
}

#[cfg(target_os = "macos")]
fn convert_with_sips(input: &Path, output: &Path) -> Result<(), String> {
    let status = std::process::Command::new("sips")
        .args(["-s", "format", "png"])
        .arg(input)
        .arg("--out")
        .arg(output)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| format!("Could not run sips: {error}"))?;

    if status.success() && output.is_file() {
        Ok(())
    } else {
        let _ = fs::remove_file(output);
        Err("sips could not convert the image.".into())
    }
}

fn remove_existing(dir: &Path, id: &str) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.file_stem().and_then(|stem| stem.to_str()) == Some(id) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn find_icon_file(dir: &Path, id: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_stem().and_then(|stem| stem.to_str()) == Some(id) && path.is_file() {
            return Some(path);
        }
    }
    None
}

fn mime_for_path(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "png" => Some("image/png"),
        "svg" => Some("image/svg+xml"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_declared_icon_links() {
        let base = Url::parse("https://discord.com/app").unwrap();
        let html = r#"<html><head><link href="/assets/favicon.ico" rel="icon"></head></html>"#;
        assert_eq!(
            extract_icon_hrefs(html, &base),
            vec!["https://discord.com/assets/favicon.ico".to_string()]
        );
    }

    #[test]
    fn reads_quoted_and_uppercase_links() {
        let base = Url::parse("https://example.com/").unwrap();
        let html = r#"<LINK REL='apple-touch-icon' HREF='/icon.png'><link rel="stylesheet" href="/x.css">"#;
        assert_eq!(
            extract_icon_hrefs(html, &base),
            vec!["https://example.com/icon.png".to_string()]
        );
    }

    #[test]
    fn ignores_data_icons() {
        let base = Url::parse("https://example.com/").unwrap();
        let html = r#"<link rel="icon" href="data:image/svg+xml,<svg></svg>">"#;
        assert!(extract_icon_hrefs(html, &base).is_empty());
    }
    #[test]
    fn rejects_tiny_favicon_pngs() {
        let mut bytes = vec![0u8; 24];
        bytes[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        bytes[12..16].copy_from_slice(b"IHDR");
        bytes[16..20].copy_from_slice(&1u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&1u32.to_be_bytes());
        assert!(!is_usable_icon(ImageFormat::Png, &bytes));
    }

    #[test]
    fn accepts_normal_favicon_pngs() {
        let mut bytes = vec![0u8; 24];
        bytes[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        bytes[12..16].copy_from_slice(b"IHDR");
        bytes[16..20].copy_from_slice(&32u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&32u32.to_be_bytes());
        assert!(is_usable_icon(ImageFormat::Png, &bytes));
    }

    #[test]
    fn favicon_fallbacks_skip_local_hosts() {
        assert!(is_google_host("keep.google.com"));
        assert!(!is_google_host("notgoogle.com"));
        assert!(is_public_host("keep.google.com"));
        assert!(!is_public_host("localhost"));
        assert!(!is_public_host("printer.local"));
        assert!(!is_public_host("127.0.0.1"));
        assert!(!is_public_host("intranet"));
    }
    #[test]
    fn known_hosts_get_specific_artwork() {
        for (host, expected) in [
            ("https://web.postman.co/home", "postman.com"),
            ("https://app.superlist.com/", "superlist.com/favicon.png"),
            ("https://my.shad.ir/", "wikimedia.org"),
            ("https://plan.toggl.com/", "favicon-32x32.png"),
        ] {
            let url = Url::parse(host).unwrap();
            let icon = known_service_icon(&url).expect("known host icon");
            assert!(icon.contains(expected), "{host} -> {icon}");
        }
        let unknown = Url::parse("https://example.com/").unwrap();
        assert!(known_service_icon(&unknown).is_none());
    }

    #[test]
    fn google_products_get_specific_artwork() {
        let keep = Url::parse("https://keep.google.com/u/0/").unwrap();
        assert!(google_product_icon(&keep)
            .unwrap()
            .contains("keep_2020q4_48dp.png"));
        let sheets = Url::parse("https://docs.google.com/spreadsheets/d/abc").unwrap();
        assert!(google_product_icon(&sheets)
            .unwrap()
            .contains("sheets_2020q4_48dp.png"));
    }
}
