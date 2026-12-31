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
            Probe {
                path: "/api/v3/system/status",
                json_path: Some("version"),
            },
            Probe {
                path: "/api/v2/system/status",
                json_path: Some("version"),
            },
        ],
        repo: Some("Sonarr/Sonarr"),
        html: true,
    },
    Family {
        match_name: "radarr",
        probes: &[
            Probe {
                path: "/api/v3/system/status",
                json_path: Some("version"),
            },
            Probe {
                path: "/api/v2/system/status",
                json_path: Some("version"),
            },
        ],
        repo: Some("Radarr/Radarr"),
        html: true,
    },
    Family {
        match_name: "prowlarr",
        probes: &[
            Probe {
                path: "/api/v1/system/status",
                json_path: Some("version"),
            },
            Probe {
                path: "/api/v3/system/status",
                json_path: Some("version"),
            },
        ],
        repo: Some("Prowlarr/Prowlarr"),
        html: true,
    },
    Family {
        match_name: "lidarr",
        probes: &[
            Probe {
                path: "/api/v1/system/status",
                json_path: Some("version"),
            },
            Probe {
                path: "/api/v3/system/status",
                json_path: Some("version"),
            },
        ],
        repo: Some("Lidarr/Lidarr"),
        html: true,
    },
    Family {
        match_name: "shelfarr",
        probes: &[Probe {
            path: "/api/v1/system/status",
            json_path: Some("version"),
        }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "seerr",
        probes: &[Probe {
            path: "/api/v1/status",
            json_path: Some("version"),
        }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "overseerr",
        probes: &[Probe {
            path: "/api/v1/status",
            json_path: Some("version"),
        }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "jellyfin",
        probes: &[Probe {
            path: "/System/Info/Public",
            json_path: Some("Version"),
        }],
        repo: Some("jellyfin/jellyfin"),
        html: true,
    },
    Family {
        match_name: "nextcloud",
        probes: &[Probe {
            path: "/status.php",
            json_path: Some("versionstring"),
        }],
        repo: Some("nextcloud/server"),
        html: true,
    },
    Family {
        match_name: "plex",
        probes: &[Probe {
            path: "/identity",
            json_path: None,
        }],
        repo: None,
        html: true,
    },
    Family {
        match_name: "gitea",
        probes: &[Probe {
            path: "/api/v1/version",
            json_path: Some("version"),
        }],
        repo: Some("go-gitea/gitea"),
        html: true,
    },
    Family {
        match_name: "headscale",
        probes: &[Probe {
            path: "/version",
            json_path: Some("version"),
        }],
        repo: Some("juanfont/headscale"),
        html: true,
    },
    Family {
        match_name: "ntfy",
        probes: &[Probe {
            path: "/v1/version",
            json_path: Some("version"),
        }],
        repo: Some("binwiederhier/ntfy"),
        html: true,
    },
    Family {
        match_name: "adguard",
        probes: &[Probe {
            path: "/control/status",
            json_path: Some("version"),
        }],
        repo: Some("AdguardTeam/AdGuardHome"),
        html: true,
    },
    Family {
        match_name: "home assistant",
        probes: &[Probe {
            path: "/manifest.json",
            json_path: Some("version"),
        }],
        repo: Some("home-assistant/core"),
        html: true,
    },
    Family {
        match_name: "homeassistant",
        probes: &[Probe {
            path: "/manifest.json",
            json_path: Some("version"),
        }],
        repo: Some("home-assistant/core"),
        html: true,
    },
    Family {
        match_name: "tautulli",
        probes: &[Probe {
            path: "/api/v2/server",
            json_path: Some("response.data.version"),
        }],
        repo: Some("Tautulli/Tautulli"),
        html: true,
    },
    Family {
        match_name: "filebrowser",
        probes: &[Probe {
            path: "/api/health",
            json_path: None,
        }],
        repo: Some("filebrowser/filebrowser"),
        html: true,
    },
    Family {
        match_name: "vaultwarden",
        // /api/config est public et annonce la version du serveur.
        probes: &[Probe {
            path: "/api/config",
            json_path: Some("version"),
        }],
        repo: Some("dani-garcia/vaultwarden"),
        html: true,
    },
    Family {
        match_name: "authentik",
        probes: &[Probe {
            path: "/api/v3/root/config/",
            json_path: None,
        }],
        repo: Some("goauthentik/authentik"),
        html: true,
    },
    Family {
        match_name: "transmission",
        probes: &[Probe {
            path: "/transmission/rpc",
            json_path: None,
        }],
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
    FAMILIES
        .iter()
        .find(|family| lowered.contains(family.match_name))
}

/// Depot GitHub publieant les versions d'une application.
pub fn repo_for(name: &str) -> Option<&'static str> {
    family_for(name).and_then(|family| family.repo)
}

/// Cache des versions detectees, pour ne pas interroger les applications
/// a chaque cycle de supervision.
fn detection_cache() -> &'static Mutex<HashMap<String, (VersionInfo, std::time::Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (VersionInfo, std::time::Instant)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Oublie la version mise en cache d'une application.
///
/// Sa configuration vient de changer : la version doit etre relue au lieu
/// de rester affichee jusqu'a une heure de plus.
pub fn forget(name: &str) {
    if let Ok(mut cache) = detection_cache().lock() {
        cache.remove(name);
    }
}

/// Duree de vie d'une version publiee recoverye depuis GitHub.
const UPSTREAM_TTL: Duration = Duration::from_secs(6 * 3600);

/// Duree d'attente apres un echec, pour ne pas relancer dans la seconde.
const UPSTREAM_RETRY: Duration = Duration::from_secs(300);

/// Derniere version publiee connue, avec le moment de la lecture.
type UpstreamEntry = (Option<String>, std::time::Instant);
/// Cache des dernieres versions publiees, pour rester sous la limite de
/// l'API GitHub (60 requetes par heure et par adresse sans jeton).
fn upstream_cache() -> &'static Mutex<HashMap<String, UpstreamEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, UpstreamEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Derniere version publiee par un depot GitHub.
///
/// L API GitHub refuse les requetes sans jeton au bout de quelques
/// dizaines d appels par heure : la redirection web de /releases/latest est
/// donc utilisee en priorite, elle ne depend pas de cette limite. Le flux
/// Atom sert de secours pour les depots qui ne marquent pas de release
/// "latest", et l API reste le dernier recours.
pub async fn latest_release(client: &reqwest::Client, repo: &str) -> Option<String> {
    {
        let cache = upstream_cache().lock().ok()?;
        if let Some((cached, stamp)) = cache.get(repo) {
            let lifetime = if cached.is_some() {
                UPSTREAM_TTL
            } else {
                UPSTREAM_RETRY
            };
            if stamp.elapsed() < lifetime {
                return cached.clone();
            }
        }
    }

    let latest = match fetch_latest_redirect(repo).await {
        Some(version) => Some(version),
        None => match fetch_latest_atom(client, repo).await {
            Some(version) => Some(version),
            None => fetch_latest_api(client, repo).await,
        },
    };

    if let Ok(mut cache) = upstream_cache().lock() {
        cache.insert(
            repo.to_string(),
            (latest.clone(), std::time::Instant::now()),
        );
    }
    latest
}

/// Client utilise pour lire la redirection des releases.
///
/// Les redirections ne sont pas suivies : seule l adresse de la release
/// interesse, et la page complete n a pas besoin d etre telechargee.
fn upstream_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default()
    })
}

/// Version publiee, lue dans la redirection de /releases/latest.
async fn fetch_latest_redirect(repo: &str) -> Option<String> {
    let url = format!("https://github.com/{repo}/releases/latest");
    let response = upstream_client().get(&url).send().await.ok()?;
    if !response.status().is_redirection() {
        return None;
    }
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|value| value.to_str().ok())?;
    tag_from_url(location)
}

/// Version publiee, lue dans le flux Atom des releases.
async fn fetch_latest_atom(client: &reqwest::Client, repo: &str) -> Option<String> {
    let url = format!("https://github.com/{repo}/releases.atom");
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = crate::services::read_body_limited(
        response,
        Duration::from_secs(10),
        crate::services::MAX_BODY_BYTES,
    )
    .await
    .ok()?;
    let debut = body.find("<entry>")?;
    let titre = body[debut..].find("<title>")? + debut + "<title>".len();
    let fin = body[titre..].find("</title>")? + titre;
    let tag = body[titre..fin].trim();
    if tag.is_empty() {
        return None;
    }
    Some(clean_version(tag))
}

/// Version publiee, lue dans l API GitHub.
async fn fetch_latest_api(client: &reqwest::Client, repo: &str) -> Option<String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let response = match client.get(&url).send().await {
        Ok(response) => response,
        Err(failure) => {
            tracing::debug!("GitHub injoignable pour {repo}: {failure}");
            return None;
        }
    };
    if !response.status().is_success() {
        // L API GitHub limite les requetes : on retente plus tard.
        tracing::debug!(
            "GitHub a refuse la requete pour {repo}: {}",
            response.status()
        );
        return None;
    }
    let payload = response.json::<serde_json::Value>().await.ok()?;
    payload
        .get("tag_name")
        .and_then(|tag| tag.as_str())
        .map(clean_version)
}

/// Tag de release dans une adresse de redirection.
fn tag_from_url(location: &str) -> Option<String> {
    let tag = location.rsplit('/').next()?.trim();
    if tag.is_empty() {
        return None;
    }
    let cleaned = clean_version(tag);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Nettoie une version brute pour la comparer et l'afficher.
///
/// Les depots publient leurs versions de facons diferentes : "v1.2.3",
/// "1.2.3" ou encore "version/2026.11.1". Les prefixes parasites sont
/// retires pour ne garder que le numero de version.
pub fn clean_version(value: &str) -> String {
    let trimmed = value.trim();
    let without_prefix = strip_prefix_ignore_case(trimmed, "version/").unwrap_or(trimmed);
    // Le "v" n'est retire que s'il precede un chiffre : un nom comme
    // "vaultwarden" ne doit pas etre mutile.
    let without_v = match without_prefix
        .strip_prefix('v')
        .or_else(|| without_prefix.strip_prefix('V'))
    {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest,
        _ => without_prefix,
    };
    without_v.to_string()
}

/// Compare deux versions et indique si la premiere est plus recente que
/// la seconde.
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
            push_number(&mut parts, &current);
            current.clear();
        }
    }
    if !current.is_empty() {
        push_number(&mut parts, &current);
    }
    parts
}

/// Ajoute un nombre a une suite de versions.
///
/// Un nombre trop grand pour la machine est ignore plutot que lu comme
/// zero : une version absurde rend la comparaison sans reponse, elle ne
/// doit pas faire passer une version recente pour une ancienne.
fn push_number(parts: &mut Vec<u64>, text: &str) {
    if let Ok(number) = text.parse::<u64>() {
        parts.push(number);
    }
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

/// Cherche un motif sans tenir compte de la casse, en conservant la
/// position dans le texte d'origine.
///
/// La mise en minuscules peut changer la taille d'un texte : les
/// positions trouvees ne correspondraient plus au texte initial et le
/// decoupage paniquerait sur une frontiere de caractere.
pub(crate) fn find_ignore_case(text: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let haystack = text.as_bytes();
    let pattern = needle.as_bytes();
    if pattern.len() > haystack.len() {
        return None;
    }
    for start in 0..=(haystack.len() - pattern.len()) {
        if !text.is_char_boundary(start) {
            continue;
        }
        if !haystack[start].eq_ignore_ascii_case(&pattern[0]) {
            continue;
        }
        let window = &haystack[start..start + pattern.len()];
        if window
            .iter()
            .zip(pattern)
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
        {
            return Some(start);
        }
    }
    None
}

/// Retire un prefixe en ignorant la casse.
fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&text[prefix.len()..])
    } else {
        None
    }
}

/// Extrait un mot apres un separateur, comme ": " ou "=".
fn token_after(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let trimmed = trimmed
        .strip_prefix('"')
        .or_else(|| trimmed.strip_prefix('\''))
        .unwrap_or(trimmed);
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
    let mut start = 0usize;
    while let Some(position) = find_ignore_case(&text[start..], keyword) {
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
    if let Some(position) = find_ignore_case(body, "name=\"version\"") {
        let rest = &body[position..];
        if let Some(content) = find_ignore_case(rest, "content=") {
            if let Some(token) = token_after(&rest[content + 8..]) {
                return Some(clean_version(&token));
            }
        }
    }

    // Balise meta dans l'autre ordre : <meta content="1.2.3" name="version">.
    if let Some(position) = find_ignore_case(body, "content=") {
        let rest = &body[position + 8..];
        if let Some(name) = find_ignore_case(rest, "name=\"version\"") {
            if let Some(value) = rest[..name].find('"') {
                if let Some(token) = token_after(&rest[value + 1..]) {
                    return Some(clean_version(&token));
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
        // La version suit le parametre directement, "?v2.19.2", ou son
        // nom, "?v=2.19.2".
        let candidate = rest
            .strip_prefix('v')
            .and_then(|rest| rest.strip_prefix('='))
            .unwrap_or(rest);
        let token: String = candidate
            .chars()
            .take_while(|character| is_version_char(*character))
            .collect();
        if looks_like_version(&token) {
            return Some(clean_version(&token));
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
    // Les sondes doivent respecter le delai configure par l'utilisateur.
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));

    // 1. Source explicite de la configuration.
    if let Some(url) = &cfg.version_url {
        let found = tokio::time::timeout(
            timeout,
            fetch_json_version(
                client,
                url,
                cfg.version_path.as_deref(),
                cfg.update_path.as_deref(),
                cfg.version_header.as_deref(),
            ),
        )
        .await
        .ok()
        .flatten();
        if let Some((version, update)) = found {
            if let Some(version) = version {
                info.version = Some(version);
                info.source = Some("configuration".to_string());
            }
            if let Some(flag) = update {
                info.update_available = Some(flag);
            }
        }
    }

    // 2. Sondes connues de la famille de l'application.
    if info.version.is_none() {
        // Home Assistant expose sa version exacte dans sa configuration.
        if let (Some(base), Some(token)) = (&cfg.ha_url, &cfg.ha_token) {
            if !base.trim().is_empty() && !token.trim().is_empty() {
                if let Some(version) =
                    fetch_home_assistant_version(client, base, token, timeout).await
                {
                    info.version = Some(version);
                    info.source = Some("/api/config".to_string());
                }
            }
        }
    }

    if info.version.is_none() {
        if let Some(family) = family_for(&cfg.name).filter(|family| !family.probes.is_empty()) {
            // L'URL de l'API prime : Home Assistant ecoute sur un port
            // propre, different de celui de l'interface web.
            let base = cfg
                .ha_url
                .clone()
                .filter(|url| !url.trim().is_empty())
                .or_else(|| cfg.url.clone())
                .or_else(|| cfg.target.clone())
                .unwrap_or_default();
            if !base.is_empty() {
                for probe in family.probes {
                    let url = format!("{}{}", base.trim_end_matches('/'), probe.path);
                    let found = match probe.json_path {
                        Some(path) => tokio::time::timeout(
                            timeout,
                            fetch_json_version(
                                client,
                                &url,
                                Some(path),
                                cfg.update_path.as_deref(),
                                cfg.version_header.as_deref(),
                            ),
                        )
                        .await
                        .ok()
                        .flatten(),
                        None => match tokio::time::timeout(
                            timeout,
                            fetch_text_version(client, &url, cfg.version_header.as_deref()),
                        )
                        .await
                        {
                            Ok(value) => value.map(|version| (Some(version), None)),
                            Err(_) => None,
                        },
                    };
                    if let Some((Some(version), update)) = found {
                        info.version = Some(version);
                        info.source = Some(format!("api{}", probe.path));
                        if let Some(flag) = update {
                            info.update_available = Some(flag);
                        }
                        break;
                    }
                }
            }
        }
    }

    // 3. Page HTML de l'application.
    if info.version.is_none() {
        let allowed = family_for(&cfg.name)
            .map(|family| family.html)
            .unwrap_or(true);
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
        // La version publiee est toujours lue avec le client strict :
        // elle ne doit pas dependre du certificat d'une application.
        if let Some(latest) = latest_release(crate::services::strict_client(), repo).await {
            info.latest = Some(latest.clone());
            info.update_available =
                resolve_update(info.update_available, &latest, info.version.as_deref());
        }
    }

    info
}

/// Combine le flag annonce par l'application et la comparaison avec
/// l'amont.
///
/// La comparaison n'ecrase le flag de l'application que lorsqu'elle est
/// concluante : sinon elle ferait disparaitre une information utile.
fn resolve_update(reported: Option<bool>, latest: &str, local: Option<&str>) -> Option<bool> {
    match local {
        Some(local) => is_newer(latest, local).or(reported),
        None => reported,
    }
}

/// URL de la configuration de Home Assistant.
fn home_assistant_config_url(base: &str) -> String {
    format!("{}/api/config", base.trim_end_matches('/'))
}

/// Version exacte de l'instance Home Assistant.
///
/// L'API demande un jeton d'acces long terme, et la reponse de /api/config
/// contient la version de l'instance.
async fn fetch_home_assistant_version(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    timeout: Duration,
) -> Option<String> {
    let request = client
        .get(home_assistant_config_url(base))
        .bearer_auth(token.trim());
    let response = tokio::time::timeout(timeout, request.send())
        .await
        .ok()?
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let payload = response.json::<serde_json::Value>().await.ok()?;
    let version = crate::services::extract_json_path(&payload, "version")?;
    let version = clean_version(&version);
    if looks_like_version(&version) {
        Some(version)
    } else {
        None
    }
}

/// Lit la version dans une reponse JSON.
///
/// L'en-tete de la requete permet d'ajouter une cle d'API, par exemple
/// "X-Api-Key: abcdef" pour les applications de la famille Arr.
async fn fetch_json_version(
    client: &reqwest::Client,
    url: &str,
    path: Option<&str>,
    update_path: Option<&str>,
    header: Option<&str>,
) -> Option<(Option<String>, Option<bool>)> {
    let mut request = client.get(url);
    if let Some((name, value)) = header.and_then(|header| header.split_once(':')) {
        request = request.header(name.trim(), value.trim());
    }
    let response = request.send().await.ok()?;
    // Une page d'erreur ne contient pas la version de l'application.
    if !response.status().is_success() {
        return None;
    }
    let payload = response.json::<serde_json::Value>().await.ok()?;
    let version = match path {
        Some(path) => crate::services::extract_json_path(&payload, path),
        None => crate::services::extract_version(&payload, None),
    };
    let version = version
        .map(|value| clean_version(&value))
        .filter(|value| looks_like_version(value));
    let update = crate::services::extract_update(&payload, update_path);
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
    let body = crate::services::read_body_limited(
        response,
        Duration::from_secs(10),
        crate::services::MAX_BODY_BYTES,
    )
    .await
    .ok()?;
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

    let base = cfg
        .url
        .clone()
        .or_else(|| cfg.target.clone())
        .unwrap_or_default();
    let html = if base.is_empty() {
        None
    } else {
        match tokio::time::timeout(timeout, client.get(&base).send()).await {
            // Une page d'erreur ne doit pas fournir une fausse version.
            Ok(Ok(response)) if response.status().is_success() => {
                crate::services::read_body_limited(
                    response,
                    timeout,
                    crate::services::MAX_BODY_BYTES,
                )
                .await
                .ok()
            }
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
    fn un_tag_est_lu_dans_une_adresse_de_redirection() {
        assert_eq!(
            tag_from_url("https://github.com/Sonarr/Sonarr/releases/tag/v4.0.20.3014").as_deref(),
            Some("4.0.20.3014")
        );
        assert_eq!(
            tag_from_url("https://github.com/goauthentik/authentik/releases/tag/version/2026.11.1")
                .as_deref(),
            Some("2026.11.1")
        );
        assert_eq!(
            tag_from_url("https://github.com/owner/repo/releases/tag/"),
            None
        );
    }

    #[test]
    fn compare_versions_with_a_prefix() {
        // Le prefixe "v" ne change pas la comparaison.
        assert_eq!(is_newer("v0.29.8", "0.29.8"), Some(false));
        assert_eq!(is_newer("0.29.8", "v0.29.8"), Some(false));
        assert_eq!(is_newer("v0.29.9", "0.29.8"), Some(true));
        assert_eq!(is_newer("v1.2.3", "v1.2.4"), Some(false));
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
        let body =
            "<MediaContainer apiVersion=\"1.2.5\" version=\"1.43.6.11212\"></MediaContainer>";
        assert_eq!(
            extract_version_from_text(body).as_deref(),
            Some("1.43.6.11212")
        );
    }

    #[test]
    fn ignore_xml_declaration() {
        let body =
            "<?xml version=\"1.0\"?><MediaContainer version=\"1.43.6.11212\"></MediaContainer>";
        assert_eq!(
            extract_version_from_text(body).as_deref(),
            Some("1.43.6.11212")
        );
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
        assert_eq!(
            family_for("Jellyfin").and_then(|f| f.repo),
            Some("jellyfin/jellyfin")
        );
        assert!(family_for("App inconnue").is_none());
    }

    #[test]
    fn url_de_configuration_home_assistant() {
        assert_eq!(
            home_assistant_config_url("http://homeassistant.lan:8123"),
            "http://homeassistant.lan:8123/api/config"
        );
        assert_eq!(
            home_assistant_config_url("http://homeassistant.lan:8123/"),
            "http://homeassistant.lan:8123/api/config"
        );
    }

    #[test]
    fn clean_version_keeps_words() {
        assert_eq!(clean_version("vaultwarden"), "vaultwarden");
        assert_eq!(clean_version("VERSION/1.2.3"), "1.2.3");
        assert_eq!(clean_version("v1.2.3"), "1.2.3");
    }

    #[test]
    fn extract_meta_tag_with_prefix() {
        let body = "<meta name=\"version\" content=\"v3.2.1\">";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("3.2.1"));
    }

    #[test]
    fn extract_version_survives_a_size_change() {
        // La mise en minuscules de ces caracteres change la taille du
        // texte : les positions doivent rester celles du texte d'origine.
        let body = "\u{1E9E}\u{20AC}version: 1.2.3";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("1.2.3"));
    }

    #[test]
    fn find_ignore_case_keeps_the_original_position() {
        let text = "Abc\u{1E9E}\u{20AC}Version";
        let position = find_ignore_case(text, "version").unwrap();
        assert_eq!(&text[position..], "Version");
    }

    #[test]
    fn extract_from_asset_parameter() {
        let body = "<link href=\"/app.css?v=2.19.2\" rel=\"stylesheet\">";
        assert_eq!(extract_version_from_text(body).as_deref(), Some("2.19.2"));
    }

    #[test]
    fn huge_numbers_are_not_read_as_zero() {
        assert_eq!(is_newer("99999999999999999999", "1"), None);
    }

    #[test]
    fn update_flag_survives_an_inconclusive_comparison() {
        assert_eq!(resolve_update(Some(true), "2.0", Some("1.0")), Some(true));
        assert_eq!(
            resolve_update(Some(true), "inconnu", Some("1.0")),
            Some(true)
        );
        assert_eq!(resolve_update(None, "2.0", Some("1.0")), Some(true));
        assert_eq!(resolve_update(None, "1.0", Some("1.0")), Some(false));
        assert_eq!(resolve_update(None, "2.0", None), None);
    }
}
