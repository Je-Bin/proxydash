//! Client de l'API Proxmox VE.
//!
//! Deux modes d'authentification sont geres :
//!   - le jeton d'API (PVEAPIToken), le plus simple a configurer ;
//!   - le ticket de session, obtenu avec un identifiant et un mot de passe.
//!
//! Le mode ticket est utile quand l'utilisateur ne peut pas creer de jeton
//! sur le noeud, et il permet aussi de tester une connexion depuis
//! l'interface avant d'enregistrer la configuration.

use std::time::Duration;

use reqwest::header::{HeaderValue, AUTHORIZATION, COOKIE};
use serde::de::DeserializeOwned;

use crate::config::ProxmoxConfig;
use crate::error::AppError;

/// Identifiants de connexion a un cluster Proxmox.
#[derive(Clone, Debug, Default)]
pub struct ProxmoxCredentials {
    pub endpoint: String,
    pub token_id: String,
    pub secret: String,
    pub username: String,
    pub password: String,
    pub verify_tls: bool,
}

impl ProxmoxCredentials {
    /// Vrai quand les identifiants suffisent a interroger le cluster.
    pub fn is_complete(&self) -> bool {
        if self.endpoint.trim().is_empty() {
            return false;
        }
        (!self.token_id.trim().is_empty() && !self.secret.trim().is_empty())
            || (!self.username.trim().is_empty() && !self.password.is_empty())
    }

    /// Vrai quand le mode ticket est utilise.
    pub fn uses_ticket(&self) -> bool {
        self.token_id.trim().is_empty() && !self.username.trim().is_empty()
    }

    /// Description courte, sans aucun secret.
    pub fn describe(&self) -> String {
        if self.endpoint.trim().is_empty() {
            return "aucun cluster".to_string();
        }
        if !self.token_id.trim().is_empty() {
            format!("{} (jeton {})", self.endpoint, self.token_id)
        } else if !self.username.trim().is_empty() {
            format!("{} (ticket {})", self.endpoint, self.username)
        } else {
            self.endpoint.clone()
        }
    }
}

impl From<&ProxmoxConfig> for ProxmoxCredentials {
    fn from(cfg: &ProxmoxConfig) -> Self {
        Self {
            endpoint: cfg.endpoint.clone(),
            token_id: cfg.token_id.clone(),
            secret: cfg.secret.clone(),
            username: cfg.username.clone(),
            password: cfg.password.clone(),
            verify_tls: cfg.verify_tls,
        }
    }
}

#[derive(Clone)]
pub struct ProxmoxClient {
    http: reqwest::Client,
    base: String,
    auth: String,
    credentials: ProxmoxCredentials,
}

impl ProxmoxClient {
    /// Construit un client a partir des identifiants de la configuration.
    pub fn new(cfg: &ProxmoxConfig) -> Result<Self, AppError> {
        Self::with_credentials(&ProxmoxCredentials::from(cfg))
    }

    /// Construit un client a partir d'identifiants libres.
    pub fn with_credentials(credentials: &ProxmoxCredentials) -> Result<Self, AppError> {
        if credentials.endpoint.trim().is_empty() {
            return Err(AppError::Config("proxmox.endpoint is required".to_string()));
        }

        let http = reqwest::Client::builder()
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .danger_accept_invalid_certs(!credentials.verify_tls)
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|e| AppError::Config(format!("cannot build http client: {e}")))?;

        let auth = if !credentials.token_id.trim().is_empty() && !credentials.secret.trim().is_empty() {
            format!("PVEAPIToken={}={}", credentials.token_id, credentials.secret)
        } else {
            String::new()
        };

        Ok(Self {
            http,
            base: credentials.endpoint.trim_end_matches('/').to_string(),
            auth,
            credentials: credentials.clone(),
        })
    }

    /// Identifiants utilises par ce client.
    pub fn credentials(&self) -> &ProxmoxCredentials {
        &self.credentials
    }

    fn auth_value(&self) -> Result<HeaderValue, AppError> {
        HeaderValue::from_str(&self.auth)
            .map_err(|e| AppError::Config(format!("invalid api token header: {e}")))
    }

    /// Demande un ticket de session a Proxmox et le renvoie avec le jeton
    /// de protection contre les requetes forgees.
    pub async fn login(&self) -> Result<(String, String), AppError> {
        if self.credentials.username.trim().is_empty() {
            return Err(AppError::Config(
                "proxmox.username is required for the ticket mode".to_string(),
            ));
        }

        let url = format!("{}/api2/json/access/ticket", self.base);
        let response = self
            .http
            .post(&url)
            .form(&[
                ("username", self.credentials.username.as_str()),
                ("password", self.credentials.password.as_str()),
            ])
            .send()
            .await
            .map_err(|e| AppError::Proxmox(format!("login: {e}")))?;

        let status = response.status();
        let payload: serde_json::Value = response
            .json()
            .await
            .map_err(|e| AppError::Proxmox(format!("login: invalid json: {e}")))?;

        if !status.is_success() {
            let message = payload
                .get("message")
                .and_then(|value| value.as_str())
                .unwrap_or("authentication refused")
                .to_string();
            return Err(AppError::Proxmox(format!("login refused: {message}")));
        }

        let data = payload
            .get("data")
            .ok_or_else(|| AppError::Proxmox("login: missing data field".to_string()))?;
        let ticket = data
            .get("ticket")
            .and_then(|value| value.as_str())
            .ok_or_else(|| AppError::Proxmox("login: missing ticket".to_string()))?
            .to_string();
        let csrf = data
            .get("CSRFPreventionToken")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();

        Ok((ticket, csrf))
    }

    /// Interroge une route de l'API et renvoie le champ data.
    pub async fn get_data<T: DeserializeOwned>(&self, path: &str) -> Result<T, AppError> {
        let url = format!("{}/api2/json{}", self.base, path);
        let mut request = self.http.get(&url);
        if self.auth.is_empty() {
            let (ticket, _) = self.login().await?;
            request = request.header(COOKIE, format!("PVEAuthCookie={ticket}"));
        } else {
            request = request.header(AUTHORIZATION, self.auth_value()?);
        }

        let response = request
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

    /// Envoie une commande a une route de l'API.
    pub async fn post(&self, path: &str) -> Result<(), AppError> {
        let url = format!("{}/api2/json{}", self.base, path);
        let mut request = self.http.post(&url);
        if self.auth.is_empty() {
            let (ticket, csrf) = self.login().await?;
            request = request
                .header(COOKIE, format!("PVEAuthCookie={ticket}"))
                .header("CSRFPreventionToken", csrf);
        } else {
            request = request.header(AUTHORIZATION, self.auth_value()?);
        }

        let response = request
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

    /// Verifie que les identifiants permettent de joindre le cluster.
    pub async fn verify(&self) -> Result<serde_json::Value, AppError> {
        self.get_data::<serde_json::Value>("/cluster/status").await
    }
}
