//! Fetch and cache the icon of an application.
//!
//! Dashy needs an image URL for every tile. Proxydash discovers it instead:
//! the server reads the page of the application, collects the icons it
//! advertises and serves them locally, so the browser never hits the target
//! site directly and no CORS rule applies.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::header::CONTENT_TYPE;
use reqwest::StatusCode;

use crate::version::find_ignore_case;

const MAX_ICON_BYTES: usize = 256 * 1024;
/// Hard limit for the home page of an application.
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
/// Time limit for reading the home page of an application.
const PAGE_TIMEOUT: Duration = Duration::from_secs(4);
/// Time limit for downloading one icon candidate.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3);
/// Hard limit for the whole lookup of one application.
///
/// Without it, an application that never answers kept the request open for
/// the sum of every attempt (page + six fallbacks), which saturated the
/// connections of the browser and blocked the other views of the dashboard.
const FETCH_TIMEOUT: Duration = Duration::from_secs(6);
const CACHE_TTL: Duration = Duration::from_secs(12 * 3600);
/// How long a failed lookup is remembered.
///
/// An application without an icon must not be probed again on every page
/// load: the failure is kept for half an hour, then one more attempt is made.
const FAILURE_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_CACHE_ENTRIES: usize = 512;
/// Plafond en octets du cache d'icones.
///
/// 512 icones de 256 Kio feraient 128 Mio dans un conteneur de 2 Go.
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;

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
    /// Lookups that failed, with the moment of the failure.
    failures: Arc<Mutex<HashMap<String, Instant>>>,
    /// One lock per key: concurrent requests for the same application share
    /// a single lookup instead of starting one each.
    in_flight: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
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

    /// True when a recent lookup already failed for this key.
    pub fn is_missing(&self, key: &str) -> bool {
        let Ok(mut guard) = self.failures.lock() else {
            return false;
        };
        match guard.get(key) {
            Some(stored_at) if stored_at.elapsed() <= FAILURE_TTL => true,
            Some(_) => {
                guard.remove(key);
                false
            }
            None => false,
        }
    }

    /// Remember that this key has no icon, so it is not probed again
    /// immediately.
    pub fn mark_missing(&self, key: &str) {
        let Ok(mut guard) = self.failures.lock() else {
            return;
        };
        if guard.len() >= MAX_CACHE_ENTRIES && !guard.contains_key(key) {
            let oldest = guard
                .iter()
                .min_by_key(|(_, stored_at)| **stored_at)
                .map(|(name, _)| name.clone());
            if let Some(name) = oldest {
                guard.remove(&name);
            }
        }
        guard.insert(key.to_string(), Instant::now());
    }

    /// Wait for the lookup of this key that is already running, if any.
    ///
    /// The caller re-reads the cache once the guard is held: the first
    /// request does the work, the others find its result.
    pub async fn acquire(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let mutex = {
            let mut guard = self
                .in_flight
                .lock()
                .unwrap_or_else(|failure| failure.into_inner());
            guard
                .entry(key.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        mutex.lock_owned().await
    }

    /// Forget the lock of a key once its lookup is over.
    pub fn release(&self, key: &str) {
        if let Ok(mut guard) = self.in_flight.lock() {
            guard.remove(key);
        }
    }

    pub fn put(&self, key: &str, icon: Icon) {
        if let Ok(mut guard) = self.failures.lock() {
            guard.remove(key);
        }
        let Ok(mut guard) = self.entries.lock() else {
            return;
        };
        // Une icone deja connue ne doit pas eviter une autre icone.
        if guard.len() >= MAX_CACHE_ENTRIES && !guard.contains_key(key) {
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
        // Plafond en octets : les icones les plus anciennes sont retirees
        // jusqu'a repasser sous la limite. Le calcul suit l'insertion, sinon
        // la derniere icone entree pouvait depasser le plafond a elle seule.
        let mut total: usize = guard.values().map(|entry| entry.icon.data.len()).sum();
        while total > MAX_CACHE_BYTES {
            let oldest = guard
                .iter()
                .min_by_key(|(_, entry)| entry.stored_at)
                .map(|(name, entry)| (name.clone(), entry.icon.data.len()));
            match oldest {
                Some((name, size)) => {
                    guard.remove(&name);
                    total -= size;
                }
                None => break,
            }
        }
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
    let mut found: Vec<(i64, String)> = Vec::new();

    let markers = [
        ("rel=\"icon\"", 1i64),
        ("rel='icon'", 1),
        ("rel=\"shortcut icon\"", 2),
        ("rel='shortcut icon'", 2),
        ("rel=\"apple-touch-icon\"", 3),
        ("rel='apple-touch-icon'", 3),
        ("rel=\"apple-touch-icon-precomposed\"", 3),
        ("rel='apple-touch-icon-precomposed'", 3),
        ("rel=\"mask-icon\"", 1),
        ("rel='mask-icon'", 1),
    ];

    for (marker, priority) in markers {
        let mut search_from = 0usize;
        while let Some(position) = find_ignore_case(&html[search_from..], marker) {
            let absolute = search_from + position;
            let tag_start = html[..absolute].rfind('<').unwrap_or(absolute);
            let tag_end = html[absolute..]
                .find('>')
                .map(|end| absolute + end + 1)
                .unwrap_or(html.len());
            let tag = &html[tag_start..tag_end];
            if let Some(href) = attribute_value(tag, "href") {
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

    found.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    found.into_iter().map(|(_, href)| href).collect()
}

/// Read the value of an HTML attribute, quoted or not.
fn attribute_value(tag: &str, name: &str) -> Option<String> {
    let mut search = tag;
    while let Some(position) = find_ignore_case(search, name) {
        // The attribute must start here: "data-href" is not "href".
        let before = search[..position].chars().next_back();
        if before
            .map(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            .unwrap_or(false)
        {
            search = &search[position + name.len()..];
            continue;
        }
        let after = search[position + name.len()..].trim_start();
        let Some(after) = after.strip_prefix('=') else {
            search = &search[position + name.len()..];
            continue;
        };
        let after = after.trim_start();
        let (value, consumed) = match after.chars().next() {
            Some(quote @ ('"' | '\'')) => match after[1..].find(quote) {
                Some(end) => (after[1..1 + end].to_string(), 1 + end + 1),
                None => (after[1..].to_string(), after.len()),
            },
            _ => {
                let end = after
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(after.len());
                (after[..end].to_string(), end)
            }
        };
        if !value.is_empty() {
            return Some(value);
        }
        search = &after[consumed..];
    }
    None
}

fn origin_of(url: &str) -> &str {
    match url.find("://") {
        Some(index) => {
            let rest = &url[index + 3..];
            let end = rest
                .find('/')
                .map(|pos| index + 3 + pos)
                .unwrap_or(url.len());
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
        let scheme = if base.starts_with("https://") {
            "https"
        } else {
            "http"
        };
        return format!("{}://{}", scheme, rest);
    }
    if href.starts_with('/') {
        return format!("{}{}", origin_of(base), href);
    }
    // A relative link is resolved from the directory of the page, not
    // from the file itself.
    format!("{}{}", directory_of(base), href)
}

/// Locate the directory of an URL, to resolve a relative link.
fn directory_of(url: &str) -> String {
    let start = url.find("://").map(|index| index + 3).unwrap_or(0);
    match url[start..].rfind('/') {
        Some(index) => url[..start + index + 1].to_string(),
        None => format!("{}/", url.trim_end_matches('/')),
    }
}

/// True for the addresses that can be downloaded.
pub(crate) fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Client used to download the icons.
///
/// An icon carries no secret : the client accepts the self signed
/// certificates so the icon of such an application can still be shown.
fn icon_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default()
    })
}

/// Guess the image type from the extension of the file.
fn content_type_from_extension(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let extension = path.rsplit('.').next()?.to_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "ico" => Some("image/x-icon"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "bmp" => Some("image/bmp"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

/// Detect a page of text disguised as an image.
fn looks_like_text(data: &[u8]) -> bool {
    let head: Vec<u8> = data.iter().take(64).copied().collect();
    let head = String::from_utf8_lossy(&head).to_lowercase();
    let head = head.trim_start();
    head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.starts_with("<?xml")
        || head.starts_with("<script")
}

fn content_type_of(response: &reqwest::Response) -> String {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string()
}

/// Download one icon candidate, under a time limit.
///
/// A candidate that never answers must not hold the whole lookup: the
/// caller has a global deadline, and this keeps one attempt short.
async fn download(url: &str) -> Option<Icon> {
    match tokio::time::timeout(DOWNLOAD_TIMEOUT, download_inner(url)).await {
        Ok(result) => result,
        Err(_) => {
            tracing::debug!("icon {}: delai depasse", origin_of(url));
            None
        }
    }
}

async fn download_inner(url: &str) -> Option<Icon> {
    // Only real web addresses are followed: a file:// or data: link must
    // never be read.
    if !is_http_url(url) {
        return None;
    }
    let mut response = match icon_client().get(url).send().await {
        Ok(response) => response,
        Err(e) => {
            tracing::debug!("icon {}: echec ({e})", origin_of(url));
            return None;
        }
    };
    if !response.status().is_success() {
        return None;
    }
    let declared = content_type_of(&response);
    if response.content_length().unwrap_or(0) as usize > MAX_ICON_BYTES {
        return None;
    }
    // The body is read piece by piece: an oversized icon must be refused
    // before it fills the memory.
    let mut data: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if data.len() + chunk.len() > MAX_ICON_BYTES {
                    return None;
                }
                data.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return None,
        }
    }
    if data.is_empty() {
        return None;
    }
    let content_type = match sniff_image(&data) {
        Some(kind) => kind.to_string(),
        None => {
            // An HTML page is not an icon, whatever the server announces.
            if looks_like_text(&data) {
                return None;
            }
            if is_image(&declared) {
                declared
            } else {
                match content_type_from_extension(url) {
                    Some(kind) => kind.to_string(),
                    None => return None,
                }
            }
        }
    };
    Some(Icon {
        data: Arc::new(data),
        content_type,
    })
}

/// Append a piece to a body, and cut it at the limit.
///
/// The body is truncated instead of being loaded entirely: a huge or
/// hostile page must not exhaust the memory of the dashboard.
fn append_capped(data: &mut Vec<u8>, chunk: &[u8], limit: usize) -> bool {
    if data.len() + chunk.len() > limit {
        let room = limit.saturating_sub(data.len());
        data.extend_from_slice(&chunk[..room]);
        return false;
    }
    data.extend_from_slice(chunk);
    true
}

/// Read the home page of an application, with a hard limit.
///
/// The body is read piece by piece, under a time limit, and cut at the
/// byte limit.
async fn read_page(url: &str) -> Option<(StatusCode, String, String)> {
    tokio::time::timeout(PAGE_TIMEOUT, async {
        let mut response = icon_client().get(url).send().await.ok()?;
        let status = response.status();
        let final_url = response.url().to_string();
        let mut body: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if !append_capped(&mut body, &chunk, MAX_PAGE_BYTES) {
                        tracing::debug!(
                            "icon {}: page tronquee a {} octets",
                            origin_of(url),
                            MAX_PAGE_BYTES
                        );
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
        Some((
            status,
            final_url,
            String::from_utf8_lossy(&body).to_string(),
        ))
    })
    .await
    .ok()
    .flatten()
}

/// Download the icon of a service.
///
/// The HTML is inspected first: most applications advertise a high resolution
/// apple-touch-icon, which looks far better on a tile than the tiny 16x16
/// favicon.ico. The conventional paths are only used as a fallback.
pub async fn fetch(_client: &reqwest::Client, service_url: &str) -> Result<Icon, String> {
    let base = base_url(service_url);
    if base.is_empty() || !is_http_url(&base) {
        return Err("adresse invalide".to_string());
    }

    // Delai global : la page et les chemins de repli sont essayes dans la
    // limite de FETCH_TIMEOUT, jamais au-dela.
    match tokio::time::timeout(FETCH_TIMEOUT, lookup(&base)).await {
        Ok(result) => result,
        Err(_) => Err("delai depasse".to_string()),
    }
}

async fn lookup(base: &str) -> Result<Icon, String> {
    match read_page(base).await {
        Some((status, final_url, html)) => {
            if status == StatusCode::OK {
                let candidates = icon_links(&html);
                if candidates.is_empty() {
                    tracing::debug!("icon {}: aucune balise icon dans la page", origin_of(base));
                }
                for href in candidates {
                    let icon_url = resolve(&final_url, &href);
                    tracing::debug!(
                        "icon {}: {} -> {}",
                        origin_of(base),
                        origin_of(&final_url),
                        origin_of(&icon_url)
                    );
                    if let Some(icon) = download(&icon_url).await {
                        return Ok(icon);
                    }
                }
            } else {
                tracing::debug!("icon {}: page HTTP {}", origin_of(base), status);
            }
        }
        None => {
            tracing::debug!("icon {}: page injoignable", origin_of(base));
        }
    }

    for path in [
        "/favicon.ico",
        "/apple-touch-icon.png",
        "/apple-touch-icon-precomposed.png",
        "/icon.png",
        "/favicon.png",
        "/static/favicon.ico",
    ] {
        if let Some(icon) = download(&format!("{}{}", base, path)).await {
            return Ok(icon);
        }
    }

    Err("aucune icone trouvee".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon() -> Icon {
        Icon {
            data: Arc::new(vec![0u8; 4]),
            content_type: "image/png".to_string(),
        }
    }

    #[test]
    fn icon_links_finds_the_href() {
        let html = "<html><head><link rel=\"icon\" href=\"/static/logo.png\">\
                    <link rel=\"apple-touch-icon\" href=\"/touch.png\"></head></html>";
        let links = icon_links(html);
        assert!(links.contains(&"/touch.png".to_string()));
        assert!(links.contains(&"/static/logo.png".to_string()));
    }

    #[test]
    fn icon_links_ignores_data_links() {
        let html = "<link rel=\"icon\" href=\"data:image/png;base64,AAA\">";
        assert!(icon_links(html).is_empty());
    }

    #[test]
    fn icon_links_survives_a_size_change() {
        // La mise en minuscules de ces caracteres change la taille du
        // texte : le decoupage doit rester correct.
        let html = "\u{1E9E}\u{20AC}<link REL=\"ICON\" HREF=\"/logo.png\">";
        assert_eq!(icon_links(html), vec!["/logo.png".to_string()]);
    }

    #[test]
    fn resolve_uses_the_directory_of_the_page() {
        assert_eq!(
            resolve("http://host/app/index.html", "assets/logo.png"),
            "http://host/app/assets/logo.png"
        );
        assert_eq!(
            resolve("http://host/app/", "logo.png"),
            "http://host/app/logo.png"
        );
        assert_eq!(
            resolve("http://host/app", "logo.png"),
            "http://host/logo.png"
        );
    }

    #[test]
    fn resolve_keeps_absolute_links() {
        assert_eq!(
            resolve("http://host/app/", "https://cdn/logo.png"),
            "https://cdn/logo.png"
        );
        assert_eq!(
            resolve("https://host/app/", "//cdn/logo.png"),
            "https://cdn/logo.png"
        );
        assert_eq!(
            resolve("http://host/app/", "/logo.png"),
            "http://host/logo.png"
        );
    }

    #[test]
    fn the_type_is_guessed_from_the_extension() {
        assert_eq!(
            content_type_from_extension("http://host/logo.png"),
            Some("image/png")
        );
        assert_eq!(
            content_type_from_extension("http://host/logo.svg?v=2"),
            Some("image/svg+xml")
        );
        assert_eq!(content_type_from_extension("http://host/logo"), None);
    }

    #[test]
    fn only_web_addresses_are_followed() {
        assert!(is_http_url("http://host/logo.png"));
        assert!(is_http_url("https://host/logo.png"));
        assert!(!is_http_url("file:///etc/passwd"));
        assert!(!is_http_url("data:image/png;base64,AAA"));
        assert!(!is_http_url("ftp://host/logo.png"));
    }

    #[test]
    fn sniff_image_detects_common_formats() {
        assert_eq!(
            sniff_image(&[0x89, b'P', b'N', b'G', 0x0D]),
            Some("image/png")
        );
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff_image(b"GIF89a"), Some("image/gif"));
        assert_eq!(sniff_image(b"<svg xmlns=\"x\""), Some("image/svg+xml"));
        assert_eq!(sniff_image(b"<!doctype html>"), None);
    }

    #[test]
    fn text_is_not_an_icon() {
        assert!(looks_like_text(
            b"<!DOCTYPE html><html><body>x</body></html>"
        ));
        assert!(!looks_like_text(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn base_url_keeps_the_origin() {
        assert_eq!(base_url("http://host:8080/app/"), "http://host:8080");
        assert_eq!(base_url("https://host"), "https://host");
    }

    #[test]
    fn cache_evicts_the_oldest_entry() {
        let cache = IconCache::new();
        for index in 0..(MAX_CACHE_ENTRIES + 10) {
            cache.put(&format!("key-{index}"), icon());
        }
        let guard = cache.entries.lock().unwrap();
        assert!(guard.len() <= MAX_CACHE_ENTRIES);
    }

    #[test]
    fn a_body_over_the_limit_is_truncated() {
        let mut data = Vec::new();
        assert!(append_capped(&mut data, b"abc", 8));
        // Le second morceau depasse la limite : il est coupe.
        assert!(!append_capped(&mut data, b"defghij", 8));
        assert_eq!(data.len(), 8);
        assert_eq!(data, b"abcdefgh".to_vec());
    }

    #[test]
    fn a_body_under_the_limit_is_kept() {
        let mut data = Vec::new();
        assert!(append_capped(&mut data, b"abc", 8));
        assert_eq!(data, b"abc".to_vec());
    }

    #[test]
    fn a_failed_lookup_is_remembered() {
        let cache = IconCache::new();
        assert!(!cache.is_missing("http://host"));
        cache.mark_missing("http://host");
        // Une application sans icone ne doit pas etre interrogee de nouveau
        // a chaque affichage du tableau de bord.
        assert!(cache.is_missing("http://host"));
        assert!(cache.get("http://host").is_none());
        // Un succes efface l'echec memorise.
        cache.put("http://host", icon());
        assert!(!cache.is_missing("http://host"));
        assert!(cache.get("http://host").is_some());
    }

    #[test]
    fn the_cache_stays_under_its_byte_limit() {
        let cache = IconCache::new();
        let grosse = Icon {
            data: Arc::new(vec![0u8; MAX_ICON_BYTES]),
            content_type: "image/png".to_string(),
        };
        for index in 0..100 {
            cache.put(&format!("key-{index}"), grosse.clone());
        }
        let guard = cache.entries.lock().unwrap();
        let total: usize = guard.values().map(|entry| entry.icon.data.len()).sum();
        assert!(total <= MAX_CACHE_BYTES, "cache de {total} octets");
    }

    #[test]
    fn cache_keeps_its_size_when_updating_a_key() {
        let cache = IconCache::new();
        for index in 0..MAX_CACHE_ENTRIES {
            cache.put(&format!("key-{index}"), icon());
        }
        cache.put("key-0", icon());
        let guard = cache.entries.lock().unwrap();
        assert_eq!(guard.len(), MAX_CACHE_ENTRIES);
    }
}
