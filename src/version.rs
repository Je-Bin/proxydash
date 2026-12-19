//! Detection de la version des applications.
//!
//! Trois sources sont combinees, dans cet ordre :
//!   1. l'URL de version explicite indiquee dans la configuration ;
//!   2. des sondes JSON connues pour chaque famille d'application ;
//!   3. une analyse de la page HTML quand l'API est protegee par une cle.
//!
//! La derniere version publiee par le projet amont est ensuite comparee a la
//! version locale, ce qui permet d'afficher le badge de mise a jour.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;

use crate::config::ServiceConfig;

/// Duree de vie d'une version detectee avant d'etre recalculee.
pub const VERSION_TTL: Duration = Duration::from_secs(3600);

/// Version d'une application et informations annexes.
#[derive(Debug, Clone, Default, Serialize)]
pub struct VersionInfo {
    /// Version locale de l'application.
    pub version: Option<String>,
    /// Derniere version publiee par le projet amont.
    pub latest: Option<String>,
    /// Vrai quand une version plus recente existe.
    pub update_available: Option<bool>,
    /// Comment la version a ete obtenue.
    pub source: Option<String>,
}

/// Une sonde JSON sur une application.
pub struct Probe {
    /// Chemin relatif a la racine de l'application.
    pub path: &'static str,
    /// Chemin du champ version dans la reponse JSON.
    pub json_path: Option<&'static str>,
}

/// Une famille d'applications connus.
pub struct Family {
    /// Fragment du nom du service qui identifie la famille.
    pub match_name: &'static str,
    /// Sondes testees dans l'ordre.
    pub probes: &'static [Probe],
    /// Depot GitHub qui publie les versions.
    pub repo: Option<&'static str>,
    /// Extraire la version de la page HTML quand aucune sonde ne repond.
    pub html: bool,
}

/// Catalogues des applications reconnues.
pub const FAMILIES: &[Family] = &[
    Family {
        match_name: "sonarr",
        probes: &[
            Probe { path: "/api/v3/system/status", json_path: Some("version") },
            Probe { path: "/api/v2/system/status", json_path: Some("version") },
        ],
        repo: Some("Sonarr/Sonarr"),
        html: true,
    },
    Family {
        match_name: "radarr",
        probes: &[
            Probe { path: "/api/v3/system/status", json_path: Some("version") },
            Probe { path: "/api/v2/system/status", json_path: Some("version") },
        ],
        repo: Some("Radarr/Radarr"),
        html: true,
    },
    Family {
        match_name: "prowlarr",
        probes: &[
            Probe { path: "/api/v1/system/status", json_path: Some("version") },
            Probe { path: "/api/v3/system/status", json_path: Some("version") },
        ],
        repo: Some("Prowlarr/Prowlarr"),
        html: true,
    },
    Family {
        match_name: "lidarr",
        probes: &[
            Probe { path: "/api/v1/system/status", json_path: Some("version") },
            Probe { path: "/api/v3/system/status", json_path: Some("version") },
        ],
        repo: Some("Lidarr/Lidarr"),
        html: true,
    },
    Family {
        match_name: "shelfarr",
        probes: &[Probe { path: "/api/v1/system/status", json_path: Some("version") }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "seerr",
        probes: &[Probe { path: "/api/v1/status", json_path: Some("version") }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "overseerr",
        probes: &[Probe { path: "/api/v1/status", json_path: Some("version") }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "jellyfin",
        probes: &[Probe { path: "/System/Info/Public", json_path: Some("Version") }],
        repo: Some("jellyfin/jellyfin"),
        html: true,
    },
    Family {
        match_name: "nextcloud",
        probes: &[Probe { path: "/status.php", json_path: Some("versionstring") }],
        repo: Some("nextcloud/server"),
        html: true,
    },
    Family {
        match_name: "plex",
        probes: &[Probe { path: "/identity", json_path: None }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "gitea",
        probes: &[Probe { path: "/api/v1/version", json_path: Some("version") }],
        repo: Some("go-gitea/gitea"),
        html: true,
    },
    Family {
        match_name: "headscale",
        probes: &[Probe { path: "/version", json_path: Some("version") }],
        repo: Some("juanfont/headscale"),
        html: true,
    },
    Family {
        match_name: "ntfy",
        probes: &[Probe { path: "/v1/version", json_path: Some("version") }],
        repo: Some("binwiederhier/ntfy"),
        html: true,
    },
    Family {
        match_name: "adguard",
        probes: &[Probe { path: "/control/status", json_path: Some("version") }],
        repo: Some("AdguardTeam/AdGuardHome"),
        html: true,
    },
    Family {
        match_name: "home assistant",
        probes: &[Probe { path: "/manifest.json", json_path: Some("version") }],
        repo: Some("home-assistant/core"),
        html: true,
    },
    Family {
        match_name: "homeassistant",
        probes: &[Probe { path: "/manifest.json", json_path: Some("version") }],
        repo: Some("home-assistant/core"),
        html: true,
    },
    Family {
        match_name: "tautulli",
        probes: &[Probe { path: "/api/v2/server", json_path: Some("response.data.version") }],
        repo: Some("Tautulli/Tautulli"),
        html: true,
    },
    Family {
        match_name: "filebrowser",
        probes: &[Probe { path: "/api/health", json_path: None }],
        repo: Some("filebrowser/filebrowser"),
        html: true,
    },
    Family {
        match_name: "vaultwarden",
        probes: &[Probe { path: "/alive", json_path: None }],
        repo: Some("dani-garcia/vaultwarden"),
        html: true,
    },
    Family {
        match_name: "authentik",
        probes: &[Probe { path: "/api/v3/root/config/", json_path: None }],
        repo: Some("goauthentik/authentik"),
        html: true,
    },
    Family {
        match_name: "transmission",
        probes: &[Probe { path: "/transmission/rpc", json_path: None }],
        repo: Some("transmission/transmission"),
        html: true,
    },
    Family {
        match_name: "termix",
        probes: &[],
        repo: None,
        html: true,
    },
    Family {
        match_name: "qnap",
        probes: &[],
        repo: None,
        html: true,
    },
];

/// Trouve la famille d'un service a partir de son nom.
pub fn family_for(name: &str) -> Option<&'static Family> {
    let lowered = name.to_lowercase();
    FAMILIES.iter().find(|family| lowered.contains(family.match_name))
}

/// Depot GitHub publieant les versions d'une application.
pub fn repo_for(name: &str) -> Option<&'static str> {
    family_for(name).and_then(|family| family.repo)
}

/// Cache des versions detectees, pour ne pas interroger les applications
/// a chaque cycle de supervision.
fn detection_cache() -> &'static Mutex<HashMap<String, (VersionInfo, std::time::Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (VersionInfo, std::time::Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Duree de vie d'une version publiee recoverye depuis GitHub.
const UPSTREAM_TTL: Duration = Duration::from_secs(6 * 3600);

/// Duree d'attente apres un echec, pour ne pas relancer dans la seconde.
const UPSTREAM_RETRY: Duration = Duration::from_secs(300);

/// Cache des dernieres versions publiees, pour rester sous la limite de
/// l'API GitHub (60 requetes par heure et par adresse sans jeton).
fn upstream_cache() -> &'static Mutex<HashMap<String, (Option<String>, std::time::Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Option<String>, std::time::Instant)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Derniere version publiee par un depot GitHub.
pub async fn latest_release(client: &reqwest::Client, repo: &str) -> Option<String> {
    {
        let cache = upstream_cache().lock().ok()?;
        if let Some((cached, stamp)) = cache.get(repo) {
            let lifetime = if cached.is_some() { UPSTREAM_TTL } else { UPSTREAM_RETRY };
            if stamp.elapsed() < lifetime {
                return cached.clone();
            }
        }
    }

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let latest = match client.get(&url).send().await {
        Ok(response) if response.status().is_success() => {
            let payload = response.json::<serde_json::Value>().await.ok();
            payload
                .and_then(|payload| {
                    payload
                        .get("tag_name")
                        .and_then(|tag| tag.as_str())
                        .map(|tag| clean_version(tag))
                })
        }
        Ok(response) => {
            // L'API GitHub limite les requetes : on retente plus tard.
            tracing::debug!("GitHub a refuse la requete pour {repo}: {}", response.status());
            None
        }
        Err(failure) => {
            tracing::debug!("GitHub injoignable pour {repo}: {failure}");
            None
        }
    };

    if let Ok(mut cache) = upstream_cache().lock() {
        cache.insert(repo.to_string(), (latest.clone(), std::time::Instant::now()));
    }
    latest
}

/// Nettoie une version brute pour la comparer et l'afficher.
///
/// Les depots publient leurs versions de facons diferentes : "v1.2.3",
/// "1.2.3" ou encore "version/2026.11.1". Les prefixes parasites sont
/// retires pour ne garder que le numero de version.
pub fn clean_version(value: &str) -> String {
    let trimmed = value.trim();
    let without_prefix = trimmed
        .strip_prefix("version/")
        .or_else(|| trimmed.strip_prefix("Version/"))
        .unwrap_or(trimmed);
    let without_v = without_prefix
        .strip_prefix('v')
        .or_else(|| without_prefix.strip_prefix('V'))
        .unwrap_or(without_prefix);
    without_v.to_string()
}

/// Compare deux versions et indique si la seconde est plus recente.
///
/// La comparaison porte sur les suites de nombres, les chaines et les
/// separateurs etant ignores : "v35.0.4" et "35.0.4" sont egaux, et
/// "35.0.4" est anterieur a "35.0.5".
pub fn is_newer(candidate: &str, reference: &str) -> Option<bool> {
    let left = numeric_parts(candidate);
    let right = numeric_parts(reference);
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let length = left.len().max(right.len());
    for index in 0..length {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return Some(a > b);
        }
    }
    Some(false)
}

/// Suite de nombres d'une version.
fn numeric_parts(value: &str) -> Vec<u64> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for character in value.chars() {
        if character.is_ascii_digit() {
            current.push(character);
        } else if !current.is_empty() {
            parts.push(current.parse().unwrap_or(0));
            current.clear();
        }
    }
    if !current.is_empty() {
        parts.push(current.parse().unwrap_or(0));
    }
    parts
}

/// Caracteres acceptes dans une version.
fn is_version_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+')
}

/// Verifie qu'un texte ressemble a une version.
///
/// Le prefixe "v" est accepte, comme dans "v0.29.8" ou "v1.2.3-rc1".
pub fn looks_like_version(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 40 {
        return false;
    }
    if !trimmed.chars().all(is_version_char) {
        return false;
    }
    let has_digit = trimmed.chars().any(|character| character.is_ascii_digit());
    let has_dot = trimmed.contains('.');
    if !has_digit || !has_dot {
        return false;
    }
    match trimmed.chars().next() {
        Some(character) if character.is_ascii_digit() => true,
        Some('v') | Some('V') => trimmed[1..].starts_with(|c: char| c.is_ascii_digit()),
        _ => false,
    }
}

/// Extrait un mot apres un separateur, comme ": " ou "=".
fn token_after(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let trimmed = trimmed.strip_prefix('"').or_else(|| trimmed.strip_prefix('\'')).unwrap_or(trimmed);
    let trimmed = trimmed.trim_start();
    let token: String = trimmed
        .chars()
        .take_while(|character| is_version_char(*character))
        .collect();
    if looks_like_version(&token) {
        Some(token)
    } else {
        None
    }
}

/// Cherche une occurrence du mot version precedee d'un separateur.
fn find_after_keyword(text: &str, keyword: &str) -> Option<String> {
    let lowered = text.to_lowercase();
    let mut start = 0usize;
    while let Some(position) = lowered[start..].find(keyword) {
        let absolute = start + position;
        let before = text[..absolute].chars().next_back();
        let boundary = before.map(|c| !c.is_ascii_alphanumeric()).unwrap_or(true);
        start = absolute + keyword.len();
        if !boundary {
            continue;
        }
        let rest = &text[start..];
        let rest = rest.trim_start();
        if rest.starts_with(':') || rest.starts_with('=') {
            let rest = &rest[1..];
            if let Some(token) = token_after(rest) {
                return Some(token);
            }
        } else if rest.starts_with('"') || rest.starts_with('\'') {
            if let Some(token) = token_after(rest) {
                return Some(token);
            }
        }
    }
    None
}

/// Extrait une version d'une page HTML ou d'un document XML.
///
/// Les applications dont l'API est protegee publient souvent leur version
/// dans la page d'accueil, dans un bloc de scripts ou dans une balise meta.
pub fn extract_version_from_text(body: &str) -> Option<String> {
    // La declaration XML porte version="1.0" : elle ne dit rien du produit.
    let body = match body.find("<?xml") {
        Some(start) => match body[start..].find("?>") {
            Some(end) => format!("{}{}", &body[..start], &body[start + end + 2..]),
            None => body.to_string(),
        },
        None => body.to_string(),
    };
    let body = body.as_str();

    // Balise meta de type <meta name="version" content="1.2.3">.
    let lowered = body.to_lowercase();
    if let Some(position) = lowered.find("name=\"version\"") {
        let rest = &body[position..];
        if let Some(content) = rest.find("content=") {
            if let Some(token) = token_after(&rest[content + 8..]) {
                return Some(token);
            }
        }
    }

    // Balise meta dans l'autre ordre : <meta content="1.2.3" name="version">.
    if let Some(position) = lowered.find("content=") {
        let rest = &body[position + 8..];
        if let Some(name) = rest.find("name=\"version\"") {
            if let Some(value) = rest[..name].find('"') {
                if let Some(token) = token_after(&rest[value + 1..]) {
                    return Some(token);
                }
            }
        }
    }

    // Version d'un projet embarque, comme versionFamily: "2026.8".
    if let Some(token) = find_after_keyword(body, "versionfamily") {
        return Some(clean_version(&token));
    }

    // Version declares apres un mot "version" ou "Version".
    if let Some(token) = find_after_keyword(body, "version") {
        return Some(clean_version(&token));
    }

    // Version portee par les URL des ressources statiques, comme
    // "/css/tautulli.css?v2.19.2" : le suffixe est un indice fiable.
    if let Some(token) = find_asset_version(body) {
        return Some(token);
    }

    None
}

/// Cherche une version dans les URL de ressources statiques.
///
/// Le motif recherche est un parametre de requete suivi de la version,
/// souvent "?v2.19.2" ou "?v=2.19.2".
fn find_asset_version(body: &str) -> Option<String> {
    let mut search = body;
    while let Some(position) = search.find('?') {
        let rest = &search[position + 1..];
        let token: String = rest
            .chars()
            .take_while(|character| is_version_char(*character))
            .collect();
        if looks_like_version(&token) {
            return Some(token.trim_start_matches(['v', 'V']).to_string());
        }
        search = &rest[1..];
    }
    None
}

/// Detecte la version d'un service.
///
/// La detection respecte l'URL configuree par l'utilisateur, puis essaie les
/// sondes connues de la famille, puis analyse la page HTML. La derniere
/// version publiee est comparee a la version locale.
pub async fn detect(
    client: &reqwest::Client,
    cfg: &ServiceConfig,
    html_body: Option<&str>,
) -> VersionInfo {
    let mut info = VersionInfo::default();

    // 1. Source explicite de la configuration.
    if let Some(url) = &cfg.version_url {
        if let Some((version, update)) =
            fetch_json_version(client, url, cfg.version_path.as_deref(), cfg.version_header.as_deref())
                .await
        {
            info.version = version;
            info.source = Some("configuration".to_string());
            if let Some(flag) = update {
                info.update_available = Some(flag);
            }
        }
    }

    // 2. Sondes connues de la famille de l'application.
    if info.version.is_none() {
        if let Some(family) = family_for(&cfg.name).filter(|family| family.probes.len() > 0) {
            let base = cfg
                .url
                .clone()
                .or_else(|| cfg.target.clone())
                .unwrap_or_default();
            for probe in family.probes {
                let url = format!("{}{}", base.trim_end_matches('/'), probe.path);
                let found = match probe.json_path {
                    Some(path) => {
                        fetch_json_version(client, &url, Some(path), cfg.version_header.as_deref())
                            .await
                            .and_then(|(version, _)| version)
                    }
                    None => fetch_text_version(client, &url, cfg.version_header.as_deref()).await,
                };
                if let Some(version) = found {
                    info.version = Some(version);
                    info.source = Some(format!("api{}", probe.path));
                    break;
                }
            }
        }
    }

    // 3. Page HTML de l'application.
    if info.version.is_none() {
        let allowed = family_for(&cfg.name).map(|family| family.html).unwrap_or(true);
        if allowed {
            if let Some(body) = html_body {
                if let Some(version) = extract_version_from_text(body) {
                    info.version = Some(version);
                    info.source = Some("html".to_string());
                }
            }
        }
    }

    // 4. Comparaison avec la derniere version publiee.
    if let Some(repo) = repo_for(&cfg.name) {
        if let Some(latest) = latest_release(client, repo).await {
            info.latest = Some(latest.clone());
            if let Some(version) = &info.version {
                info.update_available = is_newer(&latest, version);
            }
        }
    }

    info
}

/// Lit la version dans une reponse JSON.
///
/// L'en-tete de la requete permet d'ajouter une cle d'API, par exemple
/// "X-Api-Key: abcdef" pour les applications de la famille Arr.
async fn fetch_json_version(
    client: &reqwest::Client,
    url: &str,
    path: Option<&str>,
    header: Option<&str>,
) -> Option<(Option<String>, Option<bool>)> {
    let mut request = client.get(url);
    if let Some((name, value)) = header.and_then(|header| header.split_once(':')) {
        request = request.header(name.trim(), value.trim());
    }
    let payload = request.send().await.ok()?.json::<serde_json::Value>().await.ok()?;
    let version = match path {
        Some(path) => crate::services::extract_json_path(&payload, path),
        None => crate::services::extract_version(&payload, None),
    };
    let version = version
        .map(|value| clean_version(&value))
        .filter(|value| looks_like_version(&value));
    let update = crate::services::extract_update(&payload, None);
    Some((version, update))
}

/// Lit la version dans une reponse texte ou XML.
async fn fetch_text_version(
    client: &reqwest::Client,
    url: &str,
    header: Option<&str>,
) -> Option<String> {
    let mut request = client.get(url);
    if let Some((name, value)) = header.and_then(|header| header.split_once(':')) {
        request = request.header(name.trim(), value.trim());
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    extract_version_from_text(&body)
}

/// Detecte la version et le texte HTML de la page d'accueil.
pub async fn detect_with_html(
    client: &reqwest::Client,
    cfg: &ServiceConfig,
    timeout: Duration,
) -> VersionInfo {
    // La detection est mise en cache : une version change rarement et
    // interroger chaque application a chaque cycle serait wasteful.
    {
        let cache = detection_cache().lock().ok();
        if let Some((info, stamp)) = cache.as_ref().and_then(|c| c.get(&cfg.name)) {
            if stamp.elapsed() < VERSION_TTL {
                return info.clone();
            }
        }
    }

    let base = cfg.url.clone().or_else(|| cfg.target.clone()).unwrap_or_default();
    let html = if base.is_empty() {
        None
    } else {
        match tokio::time::timeout(timeout, client.get(&base).send()).await {
            Ok(Ok(response)) => response.text().await.ok(),
            _ => None,
        }
    };
    let info = detect(client, cfg, html.as_deref()).await;

    if let Ok(mut cache) = detection_cache().lock() {
        cache.insert(cfg.name.clone(), (info.clone(), std::time::Instant::now()));
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_versions() {
        assert_eq!(is_newer("v35.0.5", "35.0.4"), Some(true));
        assert_eq!(is_newer("35.0.4", "v35.0.4"), Some(false));
        assert_eq!(is_newer("35.0.4", "35.0.5"), Some(false));
        assert_eq!(is_newer("2026.11.1", "2026.8"), Some(true));
        assert_eq!(is_newer("abc", "1.0"), None);
    }

    #[test]
    fn extract_gitea_footer() {
        let body = "Powered by Gitea</a> <span> Version: 28.4.0 </span>";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("28.4.0"));
    }

    #[test]
    fn extract_meta_tag() {
        let body = "<meta name=\"version\" content=\"3.2.1\">";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("3.2.1"));
    }

    #[test]
    fn extract_version_family() {
        let body = "{ versionFamily: \"2026.8\", other: 1 }";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("2026.8"));
    }

    #[test]
    fn ignore_api_version() {
        let body = "<MediaContainer apiVersion=\"1.2.5\" version=\"1.43.6.11212\"></MediaContainer>";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("1.43.6.11212"));
    }

    #[test]
    fn ignore_xml_declaration() {
        let body = "<?xml version=\"1.0\"?><MediaContainer version=\"1.43.6.11212\"></MediaContainer>";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("1.43.6.11212"));
    }

    #[test]
    fn extract_from_asset_url() {
        let body = "<link href=\"/css/tautulli.css?v2.19.2\" rel=\"stylesheet\">";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("2.19.2"));
    }

    #[test]
    fn clean_version_prefixes() {
        assert_eq!(clean_version("v1.2.3"), "1.2.3");
        assert_eq!(clean_version("version/2026.11.1"), "2026.11.1");
        assert_eq!(clean_version("35.0.4"), "35.0.4");
    }

    #[test]
    fn accept_v_prefix() {
        assert!(looks_like_version("v0.29.8"));
        assert!(looks_like_version("v1.2.3-rc1"));
        assert!(!looks_like_version("version"));
    }

    #[test]
    fn reject_non_versions() {
        assert!(!looks_like_version("hello"));
        assert!(!looks_like_version("2026"));
        assert!(looks_like_version("2026.8"));
    }

    #[test]
    fn find_family() {
        assert_eq!(family_for("Jellyfin").and_then(|f| f.repo), Some("jellyfin/jellyfin"));
        assert!(family_for("App inconnue").is_none());
    }
}
