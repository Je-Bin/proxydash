use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    8080
}

fn default_endpoint() -> String {
    String::new()
}

fn default_false() -> bool {
    false
}

fn default_true() -> bool {
    true
}

fn default_refresh() -> u64 {
    10
}

fn default_history_limit() -> usize {
    180
}

fn default_check_kind() -> String {
    "http".to_string()
}

fn default_check_interval() -> u64 {
    60
}

fn default_check_timeout() -> u64 {
    5000
}

fn default_widget_interval() -> u64 {
    120
}

fn default_group() -> String {
    "Applications".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub proxmox: ProxmoxConfig,
    #[serde(default)]
    pub dashboard: DashboardConfig,
    /// Applications shown as tiles, the Dashy replacement model.
    #[serde(default)]
    pub services: Vec<ServiceConfig>,
    /// Simple monitored endpoints without a tile, kept for compatibility.
    #[serde(default)]
    pub checks: Vec<CheckConfig>,
    /// Webhook used to send the notifications.
    #[serde(default)]
    pub notify: crate::notify::NotifyConfig,
    /// Proxmox Backup Server, read to know the last backup of each machine.
    #[serde(default)]
    pub pbs: PbsConfig,
    /// Presentation of the categories: icon and color.
    #[serde(default)]
    pub categories: Vec<CategoryConfig>,
    /// File the configuration was read from, when there is one.
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// Optional bearer token protecting the write endpoints (start/stop/reboot).
    #[serde(default)]
    pub api_token: Option<String>,
    /// Additional bearer tokens protecting the write endpoints.
    ///
    /// Each user gets its own key, so one key can be revoked without
    /// touching the others. The historical api_token stays valid.
    #[serde(default)]
    pub api_tokens: Vec<String>,
    /// Optional HTTP basic authentication for the whole dashboard.
    #[serde(default)]
    pub basic_auth: Option<BasicAuth>,
}

/// Server de sauvegardes Proxmox Backup Server.
///
/// Le serveur est la seule source qui dise, pour chaque machine, quand sa
/// derniere sauvegarde a ete faite. Un jeton d'API suffit : il ne faut
/// aucun droit d'ecriture.
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct PbsConfig {
    /// Adresse du serveur, par exemple "https://192.168.1.17:8007".
    #[serde(default)]
    pub endpoint: String,
    /// Identifiant du jeton, par exemple "proxydash@pbs!dashboard".
    #[serde(default)]
    pub token_id: String,
    /// Secret du jeton.
    #[serde(default)]
    pub secret: String,
    /// Datastore a lire, "pbs" par defaut.
    #[serde(default)]
    pub datastore: String,
    /// Verifier le certificat TLS. Faux pour un certificat auto-signe.
    #[serde(default)]
    pub verify_tls: Option<bool>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            api_token: None,
            api_tokens: Vec::new(),
            basic_auth: None,
        }
    }
}

impl ServerConfig {
    /// All the tokens accepted for the write endpoints.
    ///
    /// The historical single token comes first, then the additional keys.
    /// Empty tokens are ignored and duplicates are dropped. An empty list
    /// means the open mode, signalled at startup.
    pub fn accepted_tokens(&self) -> Vec<String> {
        let mut tokens: Vec<String> = Vec::new();
        for token in self.api_token.iter().chain(self.api_tokens.iter()) {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            if !tokens.iter().any(|existant| existant == token) {
                tokens.push(token.to_string());
            }
        }
        tokens
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BasicAuth {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProxmoxConfig {
    #[serde(default = "default_endpoint")]
    pub endpoint: String,
    #[serde(default)]
    pub token_id: String,
    #[serde(default)]
    pub secret: String,
    /// Identifiant du compte Proxmox, utilise quand aucun jeton n'est fourni.
    #[serde(default)]
    pub username: String,
    /// Mot de passe du compte Proxmox, utilise quand aucun jeton n'est fourni.
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_false")]
    pub verify_tls: bool,
    #[serde(default = "default_false")]
    pub demo: bool,
}

impl Default for ProxmoxConfig {
    fn default() -> Self {
        Self {
            endpoint: default_endpoint(),
            token_id: String::new(),
            secret: String::new(),
            username: String::new(),
            password: String::new(),
            verify_tls: false,
            demo: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DashboardConfig {
    #[serde(default = "default_refresh")]
    pub refresh_seconds: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    /// Fetch the favicon of each application and serve it locally.
    #[serde(default = "default_true")]
    pub favicons: bool,
}

impl Default for DashboardConfig {
    fn default() -> Self {
        Self {
            refresh_seconds: default_refresh(),
            title: "Proxydash".to_string(),
            history_limit: default_history_limit(),
            favicons: default_true(),
        }
    }
}

/// How a category is displayed in the sidebar and on the tiles.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CategoryConfig {
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

/// One tile of the dashboard: an application, its status probe and its widgets.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServiceConfig {
    pub name: String,
    /// Link opened when the tile is clicked.
    #[serde(default)]
    pub url: Option<String>,
    /// Emoji or short text shown as the tile icon.
    #[serde(default)]
    pub icon: Option<String>,
    /// Category used to group tiles in the sidebar.
    #[serde(default = "default_group")]
    pub group: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Probe kind: http, tcp, dns or none.
    #[serde(default)]
    pub check: Option<String>,
    /// Send a webhook when this service changes state. Enabled by default,
    /// can be turned off per application.
    #[serde(default = "default_true")]
    pub notify: bool,
    /// Credentials for HTTP basic authentication, "user:password".
    #[serde(default)]
    pub auth: Option<String>,
    /// URL exposing the version of the application, for example
    /// "http://sonarr.lan/api/v3/system/status".
    #[serde(default)]
    pub version_url: Option<String>,
    /// Path of the version inside the JSON answer, detected automatically when
    /// omitted.
    #[serde(default)]
    pub version_path: Option<String>,
    /// Extra HTTP header used to read the version, for example "X-Api-Key: ...".
    #[serde(default)]
    pub version_header: Option<String>,
    /// Path of the update flag inside the JSON answer, "updateAvailable" by
    /// default.
    #[serde(default)]
    pub update_path: Option<String>,
    /// Name of the virtual machine or container hosting this application, for
    /// example "maison-lxc". The tile then offers to reboot it.
    #[serde(default)]
    pub proxmox_guest: Option<String>,
    /// Base URL of a Home Assistant instance, for example
    /// "http://homeassistant.lan:8123". The dashboard then counts the objects
    /// in trouble and shows it on the tile.
    #[serde(default)]
    pub ha_url: Option<String>,
    /// Long lived access token of the Home Assistant instance.
    #[serde(default)]
    pub ha_token: Option<String>,
    /// Probe target: url for http, host:port for tcp, host for dns.
    #[serde(default)]
    pub target: Option<String>,
    /// Accept an invalid certificate for this application. Off by default:
    /// the dashboard carries API keys, they must not travel in clear.
    #[serde(default)]
    pub verify_tls: Option<bool>,
    #[serde(default = "default_check_interval")]
    pub interval_seconds: u64,
    #[serde(default)]
    pub expect_status: Option<u16>,
    #[serde(default = "default_check_timeout")]
    pub timeout_ms: u64,
    /// Number of consecutive failures before the service is declared down.
    ///
    /// One by default. With three, a single failed probe opens no incident:
    /// a service that answers slowly is not a service that is down.
    #[serde(default)]
    pub failure_threshold: Option<u32>,
    /// Moment until which the alerts are muted, for example
    /// "2026-12-31T18:00:00". The state still changes, the alerts do not.
    #[serde(default)]
    pub mute_until: Option<String>,
    #[serde(default)]
    pub widgets: Vec<WidgetConfig>,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            url: None,
            icon: None,
            group: default_group(),
            description: None,
            tags: Vec::new(),
            check: None,
            notify: default_true(),
            auth: None,
            version_url: None,
            version_path: None,
            version_header: None,
            update_path: None,
            proxmox_guest: None,
            ha_url: None,
            ha_token: None,
            target: None,
            verify_tls: None,
            interval_seconds: default_check_interval(),
            expect_status: None,
            timeout_ms: default_check_timeout(),
            failure_threshold: None,
            mute_until: None,
            widgets: Vec::new(),
        }
    }
}

impl ServiceConfig {
    /// Moment until which the alerts of this application are muted.
    ///
    /// The date is read in the local time, "2026-12-31T18:00:00". A date
    /// in the past mutes nothing.
    pub fn mute_until_epoch(&self) -> Option<i64> {
        let text = self.mute_until.as_deref()?.trim();
        if text.is_empty() {
            return None;
        }
        let naive = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S").ok()?;
        let moment = naive.and_local_timezone(chrono::Local).single()?;
        Some(moment.timestamp())
    }
}

/// A live value pulled from an application API and shown on the tile.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WidgetConfig {
    pub label: String,
    pub url: String,
    /// Dot separated path inside the JSON answer, for example data.count.
    #[serde(default)]
    pub json_path: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    /// Extra HTTP header, for example "X-Api-Key: abcdef".
    #[serde(default)]
    pub header: Option<String>,
    /// Credentials for HTTP basic authentication, "user:password".
    #[serde(default)]
    pub auth: Option<String>,
    #[serde(default = "default_widget_interval")]
    pub interval_seconds: u64,
    #[serde(default = "default_check_timeout")]
    pub timeout_ms: u64,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            label: String::new(),
            url: String::new(),
            json_path: None,
            unit: None,
            header: None,
            auth: None,
            interval_seconds: default_widget_interval(),
            timeout_ms: default_check_timeout(),
        }
    }
}

/// A simple monitored endpoint, without a tile.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CheckConfig {
    pub name: String,
    #[serde(default = "default_check_kind")]
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub expect_status: Option<u16>,
    #[serde(default = "default_check_interval")]
    pub interval_seconds: u64,
    #[serde(default = "default_check_timeout")]
    pub timeout_ms: u64,
}

impl Default for CheckConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: default_check_kind(),
            url: None,
            host: None,
            port: None,
            method: None,
            expect_status: None,
            interval_seconds: default_check_interval(),
            timeout_ms: default_check_timeout(),
        }
    }
}

impl CheckConfig {
    /// Turn a plain endpoint check into a tile so both live in the same place.
    pub fn into_service(self) -> ServiceConfig {
        let (kind, target) = match self.kind.to_lowercase().as_str() {
            "tcp" => (
                "tcp".to_string(),
                format!(
                    "{}:{}",
                    self.host.clone().unwrap_or_default(),
                    self.port.unwrap_or(0)
                ),
            ),
            "dns" => ("dns".to_string(), self.host.clone().unwrap_or_default()),
            _ => ("http".to_string(), self.url.clone().unwrap_or_default()),
        };
        ServiceConfig {
            name: self.name,
            url: self.url,
            icon: Some("📡".to_string()),
            group: "Surveillance".to_string(),
            description: None,
            tags: Vec::new(),
            check: Some(kind),
            notify: default_true(),
            auth: None,
            version_url: None,
            version_path: None,
            version_header: None,
            update_path: None,
            proxmox_guest: None,
            ha_url: None,
            ha_token: None,
            target: Some(target),
            verify_tls: None,
            interval_seconds: self.interval_seconds,
            expect_status: self.expect_status,
            timeout_ms: self.timeout_ms,
            failure_threshold: None,
            mute_until: None,
            widgets: Vec::new(),
        }
    }
}

impl Config {
    pub fn load(explicit: Option<&Path>) -> Result<Config, crate::error::AppError> {
        let mut cfg = match explicit {
            Some(path) => Config::from_file(path)?,
            None => match Config::discover() {
                Some((path, cfg)) => {
                    tracing::info!("configuration loaded from {}", path.display());
                    cfg
                }
                None => {
                    tracing::warn!("no configuration file found, starting in demo mode");
                    let mut cfg = Config::default();
                    cfg.proxmox.demo = true;
                    cfg
                }
            },
        };

        cfg.apply_env();
        Ok(cfg)
    }

    fn discover() -> Option<(PathBuf, Config)> {
        let candidates = [
            "proxydash.toml",
            "config.toml",
            "/etc/proxydash/proxydash.toml",
        ];
        for candidate in candidates {
            let path = Path::new(candidate);
            if path.is_file() {
                match Config::from_file(path) {
                    Ok(cfg) => return Some((path.to_path_buf(), cfg)),
                    Err(e) => {
                        tracing::error!("failed to read {}: {e}", path.display());
                        return None;
                    }
                }
            }
        }
        None
    }

    pub fn from_file(path: &Path) -> Result<Config, crate::error::AppError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| crate::error::AppError::Config(format!("{}: {e}", path.display())))?;
        let mut cfg: Config = toml::from_str(&raw)
            .map_err(|e| crate::error::AppError::Config(format!("{}: {e}", path.display())))?;

        // L'environnement prime sur le fichier, y compris apres un
        // rechargement a chaud : sans cela, un jeton fourni par
        // l'environnement serait perdu et les ecritures redevenues
        // ouvertes.
        cfg.apply_env();

        let legacy = std::mem::take(&mut cfg.checks);
        for check in legacy {
            cfg.services.push(check.into_service());
        }
        cfg.source_path = Some(path.to_path_buf());
        Ok(cfg)
    }

    fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("PROXYDASH_HOST") {
            self.server.host = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_PORT") {
            if let Ok(port) = v.parse() {
                self.server.port = port;
            }
        }
        if let Ok(v) = std::env::var("PROXYDASH_API_TOKEN") {
            self.server.api_token = Some(v);
        }
        if let Ok(v) = std::env::var("PROXYDASH_ENDPOINT") {
            self.proxmox.endpoint = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_TOKEN_ID") {
            self.proxmox.token_id = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_SECRET") {
            self.proxmox.secret = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_USERNAME") {
            self.proxmox.username = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_PASSWORD") {
            self.proxmox.password = v;
        }
        if let Ok(v) = std::env::var("PROXYDASH_DEMO") {
            self.proxmox.demo = matches!(v.to_lowercase().as_str(), "1" | "true" | "yes");
        }
        if let Ok(v) = std::env::var("PROXYDASH_VERIFY_TLS") {
            self.proxmox.verify_tls = matches!(v.to_lowercase().as_str(), "1" | "true" | "yes");
        }
    }

    pub fn validate(&self) -> Result<(), crate::error::AppError> {
        if self.proxmox.demo {
            return Ok(());
        }
        // The Proxmox integration is optional: without it the dashboard only
        // serves the applications and their widgets.
        if self.proxmox.endpoint.is_empty() {
            return Ok(());
        }
        let has_token =
            !self.proxmox.token_id.trim().is_empty() && !self.proxmox.secret.trim().is_empty();
        let has_login =
            !self.proxmox.username.trim().is_empty() && !self.proxmox.password.is_empty();
        if !has_token && !has_login {
            return Err(crate::error::AppError::Config(
                "proxmox.token_id and proxmox.secret, or proxmox.username and proxmox.password, are required when an endpoint is set".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_date_d_exclusion_est_lue() {
        let moment = ServiceConfig {
            mute_until: Some("2030-12-31T18:00:00".to_string()),
            ..ServiceConfig::default()
        }
        .mute_until_epoch()
        .expect("date lue");
        assert!(moment > chrono::Local::now().timestamp());
        // Une date passee ne mute plus rien.
        let passe = ServiceConfig {
            mute_until: Some("2000-01-01T00:00:00".to_string()),
            ..ServiceConfig::default()
        }
        .mute_until_epoch()
        .expect("date lue");
        assert!(passe < chrono::Local::now().timestamp());
        // Une date illisible non plus.
        let illisible = ServiceConfig {
            mute_until: Some("demain".to_string()),
            ..ServiceConfig::default()
        };
        assert!(illisible.mute_until_epoch().is_none());
    }
}
