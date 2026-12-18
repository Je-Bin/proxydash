//! Fetch and cache the icon of an application.
//!
//! Dashy needs an image URL for every tile. Proxydash discovers it instead:
//! the server reads the page of the application, collects the icons it
//! advertises and serves them locally, so the browser never hits the target
//! site directly and no CORS rule applies.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::CONTENT_TYPE;
use reqwest::StatusCode;

const MAX_ICON_BYTES: usize = 256 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(12 * 3600);
const MAX_CACHE_ENTRIES: usize = 512;

#[derive(Clone)]
pub struct Icon {
    pub data: Arc<Vec<u8>>,
    pub content_type: String,
}

struct Entry {
    icon: Icon,
    stored_at: Instant,
}

#[derive(Clone, Default)]
pub struct IconCache {
    entries: Arc<Mutex<HashMap<String, Entry>>>,
}

impl IconCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<Icon> {
        let mut guard = self.entries.lock().ok()?;
        let entry = guard.get(key)?;
        if entry.stored_at.elapsed() > CACHE_TTL {
            guard.remove(key);
            return None;
        }
        Some(entry.icon.clone())
    }

    pub fn put(&self, key: &str, icon: Icon) {
        let Ok(mut guard) = self.entries.lock() else {
            return;
        };
        if guard.len() >= MAX_CACHE_ENTRIES {
            let oldest = guard
                .iter()
                .min_by_key(|(_, entry)| entry.stored_at)
                .map(|(name, _)| name.clone());
            if let Some(name) = oldest {
                guard.remove(&name);
            }
        }
        guard.insert(
            key.to_string(),
            Entry {
                icon,
                stored_at: Instant::now(),
            },
        );
    }
}

/// Normalise a service link into its base url.
pub fn base_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    match trimmed.find("://") {
        Some(index) => {
            let rest = &trimmed[index + 3..];
            match rest.find('/') {
                Some(slash) => trimmed[..index + 3 + slash].to_string(),
                None => trimmed.to_string(),
            }
        }
        None => trimmed.to_string(),
    }
}

fn is_image(content_type: &str) -> bool {
    content_type.starts_with("image/")
}

/// Recognise an image from its first bytes, for servers that answer with a
/// generic content type.
fn sniff_image(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some("image/png");
    }
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if data.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if data.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if data.starts_with(b"<svg") {
        return Some("image/svg+xml");
    }
    None
}

/// Collect every icon link advertised by an HTML page, best first.
///
/// Several candidates are returned because an application may advertise a
/// broken apple-touch-icon while its regular icon works.
fn icon_links(html: &str) -> Vec<String> {
    let lowered = html.to_lowercase();
    let mut found: Vec<(i64, String)> = Vec::new();

    let markers = [
        ("rel=\"icon\"", 1i64),
        ("rel='icon'", 1),
        ("rel=\"shortcut icon\"", 2),
        ("rel=\"apple-touch-icon\"", 3),
        ("rel=\"apple-touch-icon-precomposed\"", 3),
        ("rel=\"mask-icon\"", 1),
    ];

    for (marker, priority) in markers {
        let mut search_from = 0usize;
        while let Some(position) = lowered[search_from..].find(marker) {
            let absolute = search_from + position;
            let tag_start = lowered[..absolute].rfind('<').unwrap_or(absolute);
            let tag_end = lowered[absolute..]
                .find('>')
                .map(|end| absolute + end + 1)
                .unwrap_or(lowered.len());
            let tag = &html[tag_start..tag_end];
            if let Some(href_start) = tag.to_lowercase().find("href=") {
                let after = &tag[href_start + 5..];
                let quote = after.chars().next();
                let value_start = match quote {
                    Some('"') => 1,
                    Some('\'') => 1,
                    _ => 0,
                };
                let value_end = after[value_start..]
                    .find(|c| c == '"' || c == '\'')
                    .map(|end| value_start + end)
                    .unwrap_or(after.len());
                let href = after[value_start..value_end].trim().to_string();
                if !href.is_empty()
                    && !href.starts_with("data:")
                    && !found.iter().any(|(_, value)| *value == href)
                {
                    found.push((priority, href));
                }
            }
            search_from = absolute + marker.len();
        }
    }

    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, href)| href).collect()
}

fn origin_of(url: &str) -> &str {
    match url.find("://") {
        Some(index) => {
            let rest = &url[index + 3..];
            let end = rest.find('/').map(|pos| index + 3 + pos).unwrap_or(url.len());
            &url[..end]
        }
        None => url,
    }
}

fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = if base.starts_with("https://") { "https" } else { "http" };
        return format!("{}://{}", scheme, rest);
    }
    if href.starts_with('/') {
        return format!("{}{}", origin_of(base), href);
    }
    format!("{}/{}", base.trim_end_matches('/'), href.trim_start_matches('/'))
}

fn content_type_of(response: &reqwest::Response) -> String {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/x-icon")
        .to_string()
}

async fn download(client: &reqwest::Client, url: &str) -> Option<Icon> {
    let response = match client.get(url).send().await {
        Ok(response) => response,
        Err(e) => {
            tracing::debug!("icon {url}: echec ({e})");
            return None;
        }
    };
    if !response.status().is_success() {
        return None;
    }
    let content_type = content_type_of(&response);
    if response.content_length().unwrap_or(0) as usize > MAX_ICON_BYTES {
        return None;
    }
    let data = response.bytes().await.ok()?;
    if data.is_empty() || data.len() > MAX_ICON_BYTES {
        return None;
    }
    let content_type = if is_image(&content_type) {
        content_type
    } else {
        match sniff_image(&data) {
            Some(kind) => kind.to_string(),
            None => return None,
        }
    };
    Some(Icon {
        data: Arc::new(data.to_vec()),
        content_type,
    })
}

/// Download the icon of a service.
///
/// The HTML is inspected first: most applications advertise a high resolution
/// apple-touch-icon, which looks far better on a tile than the tiny 16x16
/// favicon.ico. The conventional paths are only used as a fallback.
pub async fn fetch(client: &reqwest::Client, service_url: &str) -> Result<Icon, String> {
    let base = base_url(service_url);
    if base.is_empty() {
        return Err("adresse invalide".to_string());
    }

    if let Ok(page) = client.get(&base).send().await {
        let status = page.status();
        let final_url = page.url().to_string();
        if status == StatusCode::OK {
            if let Ok(html) = page.text().await {
                let candidates = icon_links(&html);
                if candidates.is_empty() {
                    tracing::debug!("icon {base}: aucune balise icon dans la page");
                }
                for href in candidates {
                    let icon_url = resolve(&final_url, &href);
                    tracing::debug!("icon {base}: {final_url} -> {icon_url}");
                    if let Some(icon) = download(client, &icon_url).await {
                        return Ok(icon);
                    }
                }
            }
        } else {
            tracing::debug!("icon {base}: page HTTP {status}");
        }
    } else {
        tracing::debug!("icon {base}: page injoignable");
    }

    for path in [
        "/favicon.ico",
        "/apple-touch-icon.png",
        "/apple-touch-icon-precomposed.png",
        "/icon.png",
        "/favicon.png",
        "/static/favicon.ico",
    ] {
        if let Some(icon) = download(client, &format!("{}{}", base, path)).await {
            return Ok(icon);
        }
    }

    Err("aucune icone trouvee".to_string())
}
