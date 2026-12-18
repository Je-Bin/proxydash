use std::time::Duration;

use reqwest::header::{HeaderValue, AUTHORIZATION};
use serde::de::DeserializeOwned;

use crate::config::ProxmoxConfig;
use crate::error::AppError;

#[derive(Clone)]
pub struct ProxmoxClient {
    http: reqwest::Client,
    base: String,
    auth: String,
}

impl ProxmoxClient {
    pub fn new(cfg: &ProxmoxConfig) -> Result<Self, AppError> {
        if cfg.endpoint.is_empty() {
            return Err(AppError::Config("proxmox.endpoint is required".to_string()));
        }
        if cfg.token_id.is_empty() || cfg.secret.is_empty() {
            return Err(AppError::Config(
                "proxmox.token_id and proxmox.secret are required".to_string(),
            ));
        }

        let http = reqwest::Client::builder()
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .danger_accept_invalid_certs(!cfg.verify_tls)
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|e| AppError::Config(format!("cannot build http client: {e}")))?;

        let auth = format!("PVEAPIToken={}={}", cfg.token_id, cfg.secret);

        Ok(Self {
            http,
            base: cfg.endpoint.trim_end_matches('/').to_string(),
            auth,
        })
    }

    fn auth_value(&self) -> Result<HeaderValue, AppError> {
        HeaderValue::from_str(&self.auth)
            .map_err(|e| AppError::Config(format!("invalid api token header: {e}")))
    }

    pub async fn get_data<T: DeserializeOwned>(&self, path: &str) -> Result<T, AppError> {
        let url = format!("{}/api2/json{}", self.base, path);
        let response = self
            .http
            .get(&url)
            .header(AUTHORIZATION, self.auth_value()?)
            .send()
            .await
            .map_err(|e| AppError::Proxmox(format!("{path}: {e}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(300).collect();
            return Err(AppError::Proxmox(format!("{path} returned {status}: {body}")));
        }

        let payload: serde_json::Value = response
            .json()
            .await
            .map_err(|e| AppError::Proxmox(format!("{path}: invalid json: {e}")))?;

        let data = payload
            .get("data")
            .cloned()
            .ok_or_else(|| AppError::Proxmox(format!("{path}: missing data field")))?;

        serde_json::from_value(data).map_err(|e| AppError::Proxmox(format!("{path}: {e}")))
    }

    pub async fn post(&self, path: &str) -> Result<(), AppError> {
        let url = format!("{}/api2/json{}", self.base, path);
        let response = self
            .http
            .post(&url)
            .header(AUTHORIZATION, self.auth_value()?)
            .send()
            .await
            .map_err(|e| AppError::Proxmox(format!("{path}: {e}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(300).collect();
            return Err(AppError::Proxmox(format!("{path} returned {status}: {body}")));
        }
        Ok(())
    }
}
