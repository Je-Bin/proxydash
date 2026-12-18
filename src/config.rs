use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    8080
}

fn default_endpoint() -> String {
    "https://127.0.0.1:8006".to_string()
}

fn default_false() -> bool {
    false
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

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub proxmox: ProxmoxConfig,
    #[serde(default)]
    pub dashboard: DashboardConfig,
    #[serde(default)]
    pub checks: Vec<CheckConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            proxmox: ProxmoxConfig::default(),
            dashboard: DashboardConfig::default(),
            checks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// Optional bearer token protecting the mutating endpoints (start/stop/reboot).
    #[serde(default)]
    pub api_token: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            api_token: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProxmoxConfig {
    /// Base URL of the Proxmox VE API, for example https://pve.lan:8006
    #[serde(default = "default_endpoint")]
    pub endpoint: String,
    /// Token id in the form user@realm!tokenname
    #[serde(default)]
    pub token_id: String,
    /// Secret uuid of the API token
    #[serde(default)]
    pub secret: String,
    /// Verify the TLS certificate of the Proxmox endpoint.
    /// Proxmox ships a self-signed CA, so this is disabled by default.
    #[serde(default = "default_false")]
    pub verify_tls: bool,
    /// Serve simulated data instead of querying a real cluster.
    #[serde(default = "default_false")]
    pub demo: bool,
}

impl Default for ProxmoxConfig {
    fn default() -> Self {
        Self {
            endpoint: default_endpoint(),
            token_id: String::new(),
            secret: String::new(),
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
}

impl Default for DashboardConfig {
    fn default() -> Self {
        Self {
            refresh_seconds: default_refresh(),
            title: "Proxydash".to_string(),
            history_limit: default_history_limit(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CheckConfig {
    pub name: String,
    /// http, tcp or dns
    #[serde(default = "default_check_kind")]
    pub kind: String,
    /// Target URL for http checks
    #[serde(default)]
    pub url: Option<String>,
    /// Target host for tcp and dns checks
    #[serde(default)]
    pub host: Option<String>,
    /// Target port for tcp checks
    #[serde(default)]
    pub port: Option<u16>,
    /// HTTP verb, defaults to GET
    #[serde(default)]
    pub method: Option<String>,
    /// Expected HTTP status code, defaults to 200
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

impl Config {
    /// Load the configuration from a file, then apply environment overrides.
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
        cfg.validate()?;
        Ok(cfg)
    }

    fn discover() -> Option<(PathBuf, Config)> {
        let candidates = ["proxydash.toml", "config.toml", "/etc/proxydash/proxydash.toml"];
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
        let cfg: Config = toml::from_str(&raw)
            .map_err(|e| crate::error::AppError::Config(format!("{}: {e}", path.display())))?;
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
        if let Ok(v) = std::env::var("PROXYDASH_DEMO") {
            self.proxmox.demo = matches!(v.to_lowercase().as_str(), "1" | "true" | "yes");
        }
        if let Ok(v) = std::env::var("PROXYDASH_VERIFY_TLS") {
            self.proxmox.verify_tls = matches!(v.to_lowercase().as_str(), "1" | "true" | "yes");
        }
    }

    fn validate(&self) -> Result<(), crate::error::AppError> {
        if self.proxmox.demo {
            return Ok(());
        }
        if self.proxmox.endpoint.is_empty() {
            return Err(crate::error::AppError::Config(
                "proxmox.endpoint is required (or enable demo mode)".to_string(),
            ));
        }
        if self.proxmox.token_id.is_empty() || self.proxmox.secret.is_empty() {
            return Err(crate::error::AppError::Config(
                "proxmox.token_id and proxmox.secret are required (or enable demo mode)".to_string(),
            ));
        }
        Ok(())
    }
}
