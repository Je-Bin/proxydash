//! Fetch and cache the favicon of an application.
//!
//! Dashy needs an image URL for every icon. Proxydash discovers it instead:
//! the server fetches the favicon and serves it locally, so the browser never
//! hits the target site directly and no CORS rule applies.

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

fn content_type_of(response: &reqwest::Response) -> String {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/x-icon")
        .to_string()
}

/// Look for an icon link inside an HTML page.
fn icon_link(html: &str) -> Option<String> {
    let lowered = html.to_lowercase();
    let mut best: Option<(i64, String)> = None;
    let markers = [
        r#"rel="icon""#,
        r#"rel='icon'"#,
        r#"rel="shortcut icon""#,
        r#"rel="apple-touch-icon""#,
        r#"rel="apple-touch-icon-precomposed""#,
        r#"rel="mask-icon""#,
    ];
    for marker in markers {
        let mut search_from = 0usize;
        while let Some(position) = lowered[search_from..].find(marker) {
            let absolute = search_from + position;
            let tag_start = lowered[..absolute].rfind('<').unwrap_or(absolute);
            let tag_end = lowered[absolute..].find('>').map(|end| absolute + end + 1).unwrap_or(lowered.len());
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
                if !href.is_empty() && !href.starts_with("data:") {
                    let priority = if marker.contains("apple") { 2 } else { 1 };
                    let score = priority as i64 * 10_000_000 - absolute as i64;
                    if best.as_ref().map(|(value, _)| score > *value).unwrap_or(true) {
                        best = Some((score, href));
                    }
                }
            }
            search_from = absolute + marker.len();
        }
    }
    best.map(|(_, href)| href)
}

fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = if base.starts_with("https://") { "https" } else { "http" };
        return format!("{}://{}", scheme, rest);
    }
    format!("{}/{}", base.trim_end_matches('/'), href.trim_start_matches('/'))
}

/// Download the favicon of a service.
pub async fn fetch(client: &reqwest::Client, service_url: &str) -> Result<Icon, String> {
    let base = base_url(service_url);
    if base.is_empty() {
        return Err("adresse invalide".to_string());
    }

    let direct = client
        .get(format!("{}/favicon.ico", base))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if direct.status().is_success() {
        let content_type = content_type_of(&direct);
        let length = direct.content_length().unwrap_or(0) as usize;
        if is_image(&content_type) && length <= MAX_ICON_BYTES {
            let data = direct.bytes().await.map_err(|e| e.to_string())?;
            if data.len() <= MAX_ICON_BYTES {
                return Ok(Icon {
                    data: Arc::new(data.to_vec()),
                    content_type,
                });
            }
        }
    }

    // Fallback: read the HTML and look for an icon link.
    let page = client
        .get(&base)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if page.status() != StatusCode::OK {
        return Err(format!("HTTP {}", page.status()));
    }
    let html = page.text().await.map_err(|e| e.to_string())?;
    let href = icon_link(&html).ok_or_else(|| "aucune icone trouvee".to_string())?;
    let icon_url = resolve(&base, &href);

    let response = client
        .get(&icon_url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let content_type = content_type_of(&response);
    if !is_image(&content_type) {
        return Err(format!("type non image: {}", content_type));
    }
    let data = response.bytes().await.map_err(|e| e.to_string())?;
    if data.len() > MAX_ICON_BYTES {
        return Err("icone trop volumineuse".to_string());
    }
    Ok(Icon {
        data: Arc::new(data.to_vec()),
        content_type,
    })
}
